//! Taking back what was just changed or removed.

use std::sync::Arc;

use crate::all_sources::BUILT_IN;
use crate::backup::{BookmarkRow, CategoryRow, Tables};
use crate::library::shelf::Bookmark;
use crate::model::SeriesItem;
use crate::t;
use crate::{LibraryEntry, Result, Tracking, Vendetta};

/// A series and what to say about it. No tracking takes it out of the library.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackingChange {
    pub item: SeriesItem,
    pub tracking: Option<Tracking>,
}

/// One change, with what was there before.
#[derive(uniffi::Object)]
pub struct Undo {
    label: String,
    /// Entries of libraries, or that there was none: tracker, series and entry.
    entries: Vec<(String, SeriesItem, Option<LibraryEntry>)>,
    /// Rows that were removed.
    tables: Tables,
    /// A tracker's categories, in their order.
    order: Option<(String, Vec<String>)>,
    /// A series that was hidden, or shown again.
    unwanted: Option<(String, SeriesItem, bool)>,
}

#[uniffi::export]
impl Undo {
    /// What was done, such as "Removed from your library".
    pub fn label(&self) -> String {
        self.label.clone()
    }
}

impl Undo {
    fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), entries: vec![], tables: Tables::default(), order: None, unwanted: None }
    }
}

#[uniffi::export]
impl Vendetta {
    /// Changes the device's copy. Call `sync` afterwards to send it. Returns nothing when nothing changed.
    pub fn change_tracking(&self, tracker: String, changes: Vec<TrackingChange>) -> Result<Option<Arc<Undo>>> {
        let known: std::collections::HashMap<_, _> = self.library(tracker.clone())?.into_iter().map(|e| (e.item.id.clone(), e.tracking)).collect();
        let changes: Vec<_> = changes.into_iter().filter(|c| known.get(&c.item.id) != c.tracking.as_ref()).collect();
        if changes.is_empty() {
            return Ok(None);
        }
        let mut undo = Undo::new(label(&changes, &known));
        for TrackingChange { item, tracking } in changes {
            // Other trackers that have the series hear of it, so they are part of what can be taken back.
            let (owner, real) = self.real_item(tracker.clone(), item.clone());
            let twins = self.store.twins(&owner, &real.id)?.into_iter().map(|t| (t.tracker, t.item));
            for (place, item) in std::iter::once((owner, real)).chain(twins) {
                let before = self.store.library(&place)?.into_iter().find(|e| e.item.id == item.id);
                undo.entries.push((place, item, before));
            }
            self.set_tracking(tracker.clone(), item, tracking)?;
        }
        Ok(Some(Arc::new(undo)))
    }

    /// Puts back what was there. Call `sync` afterwards when it was about the library.
    pub fn undo(&self, step: Arc<Undo>) -> Result<()> {
        for (tracker, item, before) in &step.entries {
            let now = self.tracking_of(tracker, &item.id)?;
            let tracking = before.as_ref().map(|e| e.tracking.clone());
            if now != tracking {
                let item = self.undressed(tracker, item.clone())?;
                if tracker == BUILT_IN { self.set_own_tracking(item, tracking)? } else { self.store.edit(tracker, item, tracking)? }
            }
            if let Some(entry) = before {
                self.store.restore_entry(tracker, entry)?;
            }
        }
        self.store.merge(&step.tables, |_| false)?;
        if let Some((tracker, names)) = &step.order {
            self.store.arrange_categories(tracker, names)?;
        }
        if let Some((tracker, item, was)) = &step.unwanted {
            if *was { self.store.add_unwanted(tracker, &self.undressed(tracker, item.clone())?)? } else { self.store.remove_unwanted(tracker, &item.id)? }
        }
        Ok(())
    }
}

/// Says what all of them have in common.
fn label(changes: &[TrackingChange], known: &std::collections::HashMap<String, Tracking>) -> String {
    let count = changes.len();
    if changes.iter().all(|c| c.tracking.is_none()) {
        return if count == 1 { t::undo::REMOVED.get().to_owned() } else { t::undo::removed_series(count as u64) };
    }
    if count > 1 {
        return t::undo::changed_series(count as u64);
    }
    let (now, before) = (changes[0].tracking.as_ref(), known.get(&changes[0].item.id));
    let Some((now, before)) = now.zip(before) else { return t::undo::ADDED.get().to_owned() };
    if now.status != before.status {
        t::undo::STATUS_CHANGED
    } else if now.score != before.score {
        t::undo::SCORE_CHANGED
    } else {
        t::undo::PROGRESS_CHANGED
    }
    .get()
    .to_owned()
}

impl Vendetta {
    pub(crate) fn undo_category(&self, tracker: &str, name: &str) -> Result<Arc<Undo>> {
        let all = self.store.categories(tracker)?;
        let order = all.iter().map(|c| c.name.clone()).collect();
        let categories = all.into_iter().filter(|c| c.name == name).map(|c| CategoryRow { tracker: tracker.to_owned(), name: c.name, series: c.series, rule: c.rule }).collect();
        Ok(Arc::new(Undo { tables: Tables { categories, ..Default::default() }, order: Some((tracker.to_owned(), order)), ..Undo::new(t::undo::CATEGORY_REMOVED.get()) }))
    }
    pub(crate) fn undo_bookmark(&self, tracker: &str, series: &str, chapter: &str) -> Result<Arc<Undo>> {
        let found = self.store.bookmarks(tracker, Some(series))?.into_iter().filter(|b: &Bookmark| b.chapter == chapter);
        let bookmarks = found.map(|bookmark| BookmarkRow { tracker: tracker.to_owned(), bookmark }).collect();
        Ok(Arc::new(Undo { tables: Tables { bookmarks, ..Default::default() }, ..Undo::new(t::undo::BOOKMARK_REMOVED.get()) }))
    }
    pub(crate) fn undo_unwanted(&self, tracker: &str, item: &SeriesItem, unwanted: bool) -> Arc<Undo> {
        let label = if unwanted { t::undo::SERIES_HIDDEN } else { t::undo::SERIES_SHOWN };
        Arc::new(Undo { unwanted: Some((tracker.to_owned(), item.clone(), !unwanted)), ..Undo::new(label.get()) })
    }
    /// Without a series, everything of that tracker.
    pub(crate) fn undo_history(&self, tracker: &str, series: Option<&str>, chapter: Option<&str>) -> Result<Arc<Undo>> {
        let (place, series) = self.maybe_real(tracker.to_owned(), series.map(str::to_owned));
        let everywhere = place == BUILT_IN && series.is_none();
        let is_one = |t: &str, s: &str| (everywhere || t == place) && series.as_deref().is_none_or(|own| own == s);
        let mut all = self.store.tables()?;
        all.history.retain(|r| is_one(&r.tracker, &r.item.id) && chapter.is_none_or(|c| c == r.reading.chapter));
        // One chapter keeps the time that was spent on it.
        all.times.retain(|r| chapter.is_none() && is_one(&r.tracker, &r.series));
        all.unread.retain(|r| chapter.is_none() && is_one(&r.tracker, &r.series));
        Ok(Arc::new(Undo { tables: Tables { history: all.history, times: all.times, unread: all.unread, ..Default::default() }, ..Undo::new(t::undo::HISTORY_REMOVED.get()) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{Reading, TrackingStatus};

    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn changes_to_the_library_can_be_taken_back() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let reading = Tracking { status: TrackingStatus::Reading, chapter: Some("5".into()), volume: None, score: Some(8.0) };
        for id in ["a", "b"] {
            core.set_tracking(t(), item(id), Some(reading.clone())).unwrap();
        }
        core.store.edits("test").unwrap().iter().for_each(|e| core.store.settle("test", e, e.wanted.as_ref()).unwrap());
        let mut old = core.store.library("test").unwrap().remove(0);
        old.added_at = Some("2020-01-01T00:00:00Z".into());
        core.store.restore_entry("test", &old).unwrap();
        let before = core.library(t()).unwrap();

        let change = |id: &str, tracking| TrackingChange { item: item(id), tracking };
        let removed = core.change_tracking(t(), vec![change("a", None), change("b", None)]).unwrap().unwrap();
        assert_eq!((removed.label(), core.library(t()).unwrap().len()), ("Removed 2 series".to_owned(), 0));
        core.undo(removed).unwrap();
        assert_eq!(core.library(t()).unwrap(), before, "with their dates, and nothing left to send");

        let held = Tracking { status: TrackingStatus::OnHold, ..reading.clone() };
        let changed = core.change_tracking(t(), vec![change("a", Some(held.clone()))]).unwrap().unwrap();
        assert_eq!(changed.label(), "Status changed");
        core.undo(changed).unwrap();
        assert_eq!(core.library(t()).unwrap(), before);
        assert!(core.change_tracking(t(), vec![change("a", Some(reading.clone()))]).unwrap().is_none(), "nothing changed");

        let added = core.change_tracking(t(), vec![change("c", Some(reading))]).unwrap().unwrap();
        core.undo(added).unwrap();
        assert_eq!(core.library(t()).unwrap(), before);
    }

    #[test]
    fn history_bookmarks_and_hidden_series_come_back() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for chapter in ["1", "2"] {
            let read = Reading { chapter: chapter.into(), name: chapter.into(), page: 1, offset: 0.0, pages: 9, finished: true, read_at: 0 };
            core.record_reading(t(), item("a"), read, 60).unwrap();
        }
        let state = || (core.series_history(t(), "a".into()).unwrap(), core.reading_totals(t()).unwrap());
        let before = state();
        for chapter in [Some("1".to_owned()), None] {
            let undo = core.forget_history(t(), Some("a".into()), chapter).unwrap();
            assert!(state().0.len() < 2);
            core.undo(undo).unwrap();
            assert_eq!(state(), before);
        }
        core.undo(core.set_unwanted(t(), item("x"), true).unwrap()).unwrap();
        assert!(core.unwanted_series(t()).unwrap().is_empty());
        let bookmark = Bookmark { item: item("a"), chapter: "1".into(), name: "1".into(), added_at: 0 };
        core.add_bookmark(t(), bookmark).unwrap();
        core.undo(core.remove_bookmark(t(), "a".into(), "1".into()).unwrap()).unwrap();
        assert_eq!(core.bookmarks(t(), None).unwrap().len(), 1);
    }
}
