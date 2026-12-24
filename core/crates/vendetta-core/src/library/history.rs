//! What was read on this device, whether or not a tracker knows.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::undo::Undo;
use crate::model::SeriesItem;
use crate::series::chapters::Chapter;
use crate::settings::options::choices;
use crate::store::now;
use crate::t;
use crate::{CoreError, Result, Vendetta};

choices! {
    /// How much of the history to clear.
    HistoryPeriod { Hour = t::history_period::HOUR, Day = t::history_period::DAY, Week = t::history_period::WEEK, #[default] All = t::history_period::ALL }
}

/// How far one chapter was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Reading {
    /// The tracker's chapter.
    pub chapter: String,
    pub name: String,
    /// From 0.
    pub page: u32,
    /// How far down that page, from 0 to 1.
    pub offset: f64,
    /// 0 when it was marked as read without opening it.
    pub pages: u32,
    /// Stays set when the chapter is opened again.
    pub finished: bool,
    /// Seconds since 1970. Set when recorded.
    pub read_at: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryEntry {
    pub item: SeriesItem,
    pub reading: Reading,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingTotals {
    pub chapters: u32,
    pub series: u32,
    pub seconds: i64,
}

#[uniffi::export]
impl Vendetta {
    /// `seconds` is the time spent since the last call for this chapter.
    pub fn record_reading(&self, tracker: String, item: SeriesItem, reading: Reading, seconds: u32) -> Result<()> {
        let (tracker, item) = self.real_item(tracker, item);
        self.store.record(&tracker, &self.undressed(&tracker, item)?, &Reading { read_at: now(), ..reading }, seconds)
    }
    /// For chapters that were read elsewhere.
    pub fn mark_read(&self, tracker: String, item: SeriesItem, chapters: Vec<Reading>) -> Result<()> {
        let (tracker, item) = self.real_item(tracker, item);
        let chapters: Vec<_> = chapters.into_iter().map(|r| Reading { read_at: now(), ..r }).collect();
        self.store.mark_read(&tracker, &self.undressed(&tracker, item)?, &chapters)
    }
    /// To read them again. Only on this device: trackers keep one number, which stays as it is.
    pub fn mark_unread(&self, tracker: String, series: String, chapters: Vec<String>) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        self.store.mark_unread(&tracker, &series, &chapters)
    }
    /// Says how far the reader is, so chapters marked as unread before that no longer count.
    pub fn read_up_to(&self, tracker: String, item: SeriesItem, chapter: Chapter) -> Result<()> {
        let (tracker, item) = self.real_item(tracker, item);
        let tracking = self.store.library(&tracker)?.into_iter().find(|e| e.item.id == item.id).map(|e| e.tracking);
        self.store.forget_unread(&tracker, Some(&item.id))?;
        self.set_tracking(tracker, item, Some(chapter.progress(tracking)))
    }
    /// The reader got to the end of a chapter. Says so on the trackers that want to know, and returns whether anything changed there.
    pub fn finish_chapter(&self, tracker: String, item: SeriesItem, chapter: Chapter) -> Result<bool> {
        let (tracker, item) = self.real_item(tracker, item);
        let options = self.app_options()?;
        if !options.updates(&tracker) || chapter.number.as_deref().is_none_or(|n| n.parse::<f64>().is_err()) {
            return Ok(false);
        }
        // Where it isn't in the library, another tracker that has the series may have it in its own.
        let twins = self.store.twins(&tracker, &item.id)?.into_iter().map(|t| (t.tracker, t.item)).filter(|(t, _)| options.updates(t));
        let mut known = None;
        for (place, item) in std::iter::once((tracker.clone(), item.clone())).chain(twins) {
            known = self.tracking_of(&place, &item.id)?.map(|now| (place, item, now));
            if known.is_some() {
                break;
            }
        }
        // Whoever isn't signed in has no library that this could go to.
        let has_library = || Ok::<_, CoreError>(tracker == BUILT_IN || self.store.account(&tracker)?.is_some());
        let (place, item, now) = match known {
            Some((place, item, now)) => (place, item, Some(now)),
            None if options.adds(&tracker) && has_library()? => (tracker, item, None),
            None => return Ok(false),
        };
        if chapter.is_before(now.as_ref()) {
            return Ok(false);
        }
        self.track(place, item, Some(chapter.progress(now)), |t| options.updates(t))?;
        Ok(true)
    }
    /// Newest first, without what was read before a chapter was marked as unread.
    pub fn series_history(&self, tracker: String, series: String) -> Result<Vec<Reading>> {
        let (tracker, series) = self.real(tracker, series);
        let unread = self.store.unread(&tracker, &series)?;
        let all = self.store.history(&tracker, Some(&series), "", false, 0, u32::MAX)?.into_iter().map(|e| e.reading);
        Ok(all.filter_map(|r| match unread.get(&r.chapter) {
            Some(since) if r.read_at <= *since => None,
            _ => Some(r),
        }).collect())
    }
    /// Chapters to read again, whatever the tracker's number says.
    pub fn marked_unread(&self, tracker: String, series: String) -> Result<Vec<String>> {
        let (tracker, series) = self.real(tracker, series);
        Ok(self.store.unread(&tracker, &series)?.into_keys().collect())
    }
    /// Newest first, and with only the last one of each series if the reader wants that. `title` can be part of one, or empty for everything.
    pub fn history(&self, tracker: String, title: String, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        let (latest, apart) = (self.app_options()?.groups_history, self.apart()?);
        if apart.has_locked() {
            // Pages count what is shown.
            let all = self.whole_history(&tracker, title.trim(), latest, 0, u32::MAX)?;
            return Ok(all.into_iter().filter(|e| !self.is_locked(&apart, &tracker, &e.item.id)).skip(skip as usize).take(limit as usize).collect());
        }
        self.whole_history(&tracker, title.trim(), latest, skip, limit)
    }
    /// Without a chapter the whole series, and without a series everything.
    pub fn forget_history(&self, tracker: String, series: Option<String>, chapter: Option<String>) -> Result<Arc<Undo>> {
        let undo = self.undo_history(&tracker, series.as_deref(), chapter.as_deref())?;
        // Clearing a list that goes across trackers clears all of it.
        if let (BUILT_IN, None) = (tracker.as_str(), &series) {
            for tracker in self.all_trackers()? {
                self.store.forget_unread(&tracker, None)?;
                self.store.forget_history(&tracker, None, None)?;
            }
            return Ok(undo);
        }
        let (tracker, series) = self.maybe_real(tracker, series);
        if chapter.is_none() {
            self.store.forget_unread(&tracker, series.as_deref())?;
        }
        self.store.forget_history(&tracker, series.as_deref(), chapter.as_deref())?;
        Ok(undo)
    }
    /// What was read lately. Those chapters then count as not read, unless the tracker's number says otherwise.
    pub fn forget_recent_history(&self, tracker: String, period: HistoryPeriod) -> Result<()> {
        let seconds = match period {
            HistoryPeriod::Hour => 3600,
            HistoryPeriod::Day => 24 * 3600,
            HistoryPeriod::Week => 7 * 24 * 3600,
            HistoryPeriod::All => return self.forget_history(tracker, None, None).map(drop),
        };
        for tracker in if tracker == BUILT_IN { self.all_trackers()? } else { vec![tracker] } {
            self.store.forget_history_since(&tracker, now() - seconds)?;
        }
        Ok(())
    }
    pub fn reading_totals(&self, tracker: String) -> Result<ReadingTotals> {
        let trackers = if tracker == BUILT_IN { self.all_trackers()? } else { vec![tracker] };
        let mut sum = ReadingTotals { chapters: 0, series: 0, seconds: 0 };
        for tracker in trackers {
            let t = self.store.reading_totals(&tracker)?;
            sum = ReadingTotals { chapters: sum.chapters + t.chapters, series: sum.series + t.series, seconds: sum.seconds + t.seconds };
        }
        Ok(sum)
    }
}

impl Vendetta {
    /// Also what is locked away.
    fn whole_history(&self, tracker: &str, title: &str, latest: bool, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        if tracker != BUILT_IN {
            return self.dressed(tracker, self.store.history(tracker, None, title, latest, skip, limit)?);
        }
        let mut all = vec![];
        for tracker in self.all_trackers()? {
            // Any of them could have the whole page.
            let some = self.dressed(&tracker, self.store.history(&tracker, None, title, latest, 0, skip.saturating_add(limit))?)?;
            all.extend(some.into_iter().map(|e| HistoryEntry { item: listed_item(&tracker, e.item), ..e }));
        }
        all.sort_by_key(|e| std::cmp::Reverse(e.reading.read_at));
        Ok(all.into_iter().skip(skip as usize).take(limit as usize).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn reading(chapter: &str, page: u32, pages: u32, read_at: i64) -> Reading {
        Reading { chapter: chapter.into(), name: format!("Chapter {chapter}"), page, offset: 0.25, pages, finished: false, read_at }
    }
    fn item(id: &str) -> SeriesItem {
        serde_json::from_str(&format!(r#"{{"id":"{id}","title":"Series {id}"}}"#)).unwrap()
    }

    #[test]
    fn reading_again_keeps_a_chapter_finished() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        store.record("t", &item("a"), &Reading { finished: true, ..reading("c1", 9, 10, 100) }, 60).unwrap();
        store.record("t", &item("a"), &reading("c1", 2, 10, 200), 30).unwrap();
        let all = store.history("t", Some("a"), "", false, 0, 10).unwrap();
        assert_eq!(all[0].reading, Reading { finished: true, ..reading("c1", 2, 10, 200) });
        assert_eq!(store.reading_totals("t").unwrap(), ReadingTotals { chapters: 1, series: 1, seconds: 90 });
    }

    #[test]
    fn marked_chapters_stay_out_of_the_list_of_all() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        store.record("t", &item("a"), &reading("c1", 4, 10, 100), 5).unwrap();
        store.record("t", &item("b"), &reading("c1", 0, 10, 300), 5).unwrap();
        store.mark_read("t", &item("a"), &[reading("c1", 0, 0, 400), reading("c2", 0, 0, 400)]).unwrap();
        let names = |title, skip| store.history("t", None, title, false, skip, 10).unwrap().iter().map(|e| e.item.id.clone()).collect::<Vec<_>>();
        assert_eq!(names("", 0), ["b", "a"]);
        assert_eq!(names("", 1), ["a"]);
        assert_eq!(names("RIES A", 0), ["a"]);
        store.record("t", &item("a"), &reading("c3", 0, 10, 500), 5).unwrap();
        let last = store.history("t", None, "", true, 0, 10).unwrap();
        assert_eq!(last.iter().map(|e| (e.item.id.as_str(), e.reading.chapter.as_str())).collect::<Vec<_>>(), [("a", "c3"), ("b", "c1")]);
        store.forget_history_since("t", 500).unwrap();
        assert_eq!(names("", 0), ["b", "a"]);
        let one = store.history("t", Some("a"), "", false, 0, 10).unwrap();
        assert!(one.len() == 2 && one.iter().all(|e| e.reading.finished));
        assert_eq!(one.iter().find(|e| e.reading.chapter == "c1").unwrap().reading.page, 4);

        store.forget_history("t", Some("a"), Some("c1")).unwrap();
        assert_eq!(store.history("t", Some("a"), "", false, 0, 10).unwrap().len(), 1);
        store.forget_history("t", None, None).unwrap();
        assert_eq!(store.reading_totals("t").unwrap().series, 0);
    }

    #[test]
    fn review_reading_immediately_after_mark_unread_hides_progress() {
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        let t = || "test".to_owned();
        let s = || "a".to_owned();
        core.record_reading(t(), item("a"), Reading { finished: true, ..reading("c3", 9, 10, 0) }, 60).unwrap();
        core.mark_unread(t(), s(), vec!["c3".into()]).unwrap();
        // Reader immediately opens chapter 3 and reads to page 5 within the same second.
        core.record_reading(t(), item("a"), Reading { finished: false, ..reading("c3", 4, 10, 0) }, 10).unwrap();
        let history = core.series_history(t(), s()).unwrap();
        assert_eq!(history.len(), 1, "new in-progress reading after mark_unread was hidden");
        assert_eq!(history[0].page, 4);
    }
}
