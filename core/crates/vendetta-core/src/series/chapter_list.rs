//! What a series' list of chapters shows, and which one is next.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::library::searching::*;
use crate::library::shelf::GroupChoice;
use crate::series::chapters::{Chapter, ReleaseGroup, Upload};
use crate::settings::options::{ChapterTitles, choices};
use crate::t;
use crate::{Result, Tracking, TrackingStatus, Vendetta};

choices! {
    /// Which chapters a series' list shows.
    ChapterFilter { #[default] All = t::chapter_filter::ALL, Unread = t::chapter_filter::UNREAD, Bookmarked = t::chapter_filter::BOOKMARKED, Downloaded = t::chapter_filter::DOWNLOADED }
}

#[uniffi::export]
pub fn chapter_filters() -> Vec<ChapterFilter> {
    ChapterFilter::ALL.to_vec()
}

impl Upload {
    /// Whether all who made it are hidden. Uploads that name nobody are never hidden.
    fn is_hidden(&self, rules: &HashMap<String, GroupChoice>) -> bool {
        !self.groups.is_empty() && self.groups.iter().all(|g| rules.get(&g.name) == Some(&GroupChoice::Hide))
    }
}

#[uniffi::export]
impl Chapter {
    /// Trackers keep one number: the last chapter read. Everything up to it counts as read.
    pub fn is_read(&self, tracking: Option<Tracking>) -> bool {
        self.is_before(tracking.as_ref())
    }
    /// What a tracker keeps once this was read.
    pub fn progress(&self, tracking: Option<Tracking>) -> Tracking {
        let old = tracking.unwrap_or(Tracking { status: TrackingStatus::Reading, chapter: None, volume: None, score: None });
        let status = if matches!(old.status, TrackingStatus::Planned | TrackingStatus::OnHold) { TrackingStatus::Reading } else { old.status };
        Tracking { status, chapter: self.number.clone(), volume: self.volume.clone(), score: old.score }
    }
    /// Those of its groups that have a page, each once.
    pub fn groups_with_page(&self) -> Vec<ReleaseGroup> {
        let mut all: Vec<ReleaseGroup> = vec![];
        for group in self.uploads.iter().flat_map(|u| &u.groups).filter(|g| g.page.is_some()) {
            if !all.iter().any(|known| known.name == group.name) {
                all.push(group.clone());
            }
        }
        all
    }
    /// Whole chapters between this one and a later one that neither is.
    pub fn missing(&self, before: &Chapter) -> u32 {
        let place = |c: &Chapter| number(c.number.as_deref()).filter(|n| (0.0..1e6).contains(n)).map(|n| n.floor() as i64);
        match (place(self), place(before)) {
            (Some(a), Some(b)) if self.volume == before.volume => (b - a - 1).max(0) as u32,
            _ => 0,
        }
    }
}

impl Chapter {
    pub(crate) fn is_before(&self, tracking: Option<&Tracking>) -> bool {
        let Some((own, tracking)) = self.number.as_deref().zip(tracking) else { return false };
        let Some(read) = tracking.chapter.as_deref() else { return false };
        // Chapters have a volume only where numbers start again in each. Without one the reader is in the first.
        if let (Some(a), Some(b)) = (number(self.volume.as_deref()), number(tracking.volume.as_deref()).or(Some(1.0)))
            && a != b
        {
            return a < b;
        }
        match (number(Some(own)), number(Some(read))) {
            (Some(a), Some(b)) => a <= b,
            _ => own == read,
        }
    }
}

/// A line of a series' chapter list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ListedChapter {
    pub id: String,
    pub is_read: bool,
    /// The one to go on with.
    pub is_next: bool,
    pub is_bookmarked: bool,
    /// Whether this device remembers something about it.
    pub is_remembered: bool,
    /// "Page 3 of 20", for one that was left halfway.
    pub page: Option<String>,
    /// Who made it, those the reader prefers first.
    pub groups: Option<String>,
    /// Its title, where the reader wants to see it.
    pub subtitle: Option<String>,
    /// Whole chapters that the tracker's list skips between the line above and this one.
    pub missing_above: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterView {
    /// In order, without those that the filter leaves out.
    pub shown: Vec<ListedChapter>,
    /// Newest first: all but those of hidden groups. The reader goes through these.
    pub readable: Vec<String>,
    /// Those of them that aren't read.
    pub unread: Vec<String>,
    pub resume: Option<ResumeChapter>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ResumeChapter {
    pub id: String,
    /// For the button.
    pub label: String,
}

pub(crate) fn groups(chapter: &Chapter, rules: &HashMap<String, GroupChoice>) -> Option<String> {
    let mut all: Vec<&str> = vec![];
    for group in chapter.uploads.iter().filter(|u| !u.is_hidden(rules)).flat_map(|u| &u.groups) {
        if !all.contains(&group.name.as_str()) {
            all.push(&group.name);
        }
    }
    // The preferred one is the one that will open.
    if let Some(first) = all.iter().position(|g| rules.get(*g) == Some(&GroupChoice::Prefer)) {
        all[..=first].rotate_right(1);
    }
    let more = if all.len() > 2 { format!(" +{}", all.len() - 2) } else { String::new() };
    (!all.is_empty()).then(|| all[..all.len().min(2)].join(", ") + &more)
}

#[uniffi::export]
impl Vendetta {
    /// `chapters` are the tracker's, newest first.
    pub fn chapter_view(&self, tracker: String, series: String, chapters: Vec<Chapter>, filter: ChapterFilter) -> Result<ChapterView> {
        let (tracker, series) = self.real(tracker, series);
        let options = self.app_options()?;
        let tracking = self.library(tracker.clone())?.into_iter().find(|e| e.item.id == series || e.also.contains(&series)).map(|e| e.tracking);
        let history = self.series_history(tracker.clone(), series.clone())?;
        let unread = self.store.unread(&tracker, &series)?;
        let bookmarks: HashSet<_> = self.bookmarks(tracker.clone(), Some(series.clone()))?.into_iter().map(|b| b.chapter).collect();
        let here: HashSet<_> = match filter {
            ChapterFilter::Downloaded => self.downloaded_chapters(&tracker, &series)?.into_iter().map(|c| c.id).collect(),
            _ => HashSet::new(),
        };
        let rules: HashMap<_, _> = self.group_rules(tracker, Some(series))?.into_iter().map(|r| (r.group, r.choice)).collect();
        let known: HashMap<_, _> = history.iter().map(|r| (r.chapter.as_str(), r)).collect();

        let is_read = |c: &Chapter| !unread.contains_key(&c.id) && c.is_before(tracking.as_ref()) || known.get(c.id.as_str()).is_some_and(|r| r.finished);
        let is_hidden = |c: &Chapter| c.uploads.iter().all(|u| u.is_hidden(&rules));
        let readable: Vec<&Chapter> = chapters.iter().filter(|c| !is_hidden(c)).collect();
        let next = readable.iter().rfind(|c| c.number.is_some() && !is_read(c)).filter(|_| tracking.is_some() || !history.is_empty()).copied();

        let half = history.first().filter(|r| !r.finished && r.pages > 0).and_then(|r| Some((*readable.iter().find(|c| c.id == r.chapter)?, r.page + 1)));
        let is_new = history.is_empty() && !readable.iter().any(|c| is_read(c));
        let resume = match (half, next) {
            (Some((c, page)), _) => Some((c, t::library::continue_page(&c.name, page))),
            // In the library, but nothing was read yet.
            (None, Some(c)) if is_new => Some((c, t::library::START_READING.get().to_owned())),
            (None, Some(c)) => Some((c, t::library::continue_chapter(&c.name))),
            (None, None) if is_new => readable.last().map(|c| (*c, t::library::START_READING.get().to_owned())),
            _ => None,
        };

        let mut shown: Vec<ListedChapter> = readable.iter().filter(|c| match filter {
            ChapterFilter::All => true,
            ChapterFilter::Unread => !is_read(c),
            ChapterFilter::Bookmarked => bookmarks.contains(&c.id),
            ChapterFilter::Downloaded => here.contains(&c.id),
        }).map(|c| {
            let reading = known.get(c.id.as_str());
            ListedChapter {
                id: c.id.clone(),
                is_read: is_read(c),
                is_next: next.is_some_and(|n| n.id == c.id),
                is_bookmarked: bookmarks.contains(&c.id),
                is_remembered: reading.is_some(),
                page: reading.filter(|r| !r.finished && r.pages > 0).map(|r| t::library::page_of(r.page + 1, r.pages)),
                groups: groups(c, &rules).filter(|_| options.shows_groups),
                subtitle: c.subtitle.clone().filter(|_| match options.chapter_titles {
                    ChapterTitles::Shown => true,
                    ChapterTitles::Unread => is_read(c),
                    ChapterTitles::Hidden => false,
                }),
                missing_above: 0,
            }
        }).collect();
        if options.shows_missing && filter == ChapterFilter::All {
            // Chapters of hidden groups are in the tracker's list, so they aren't missing.
            let (mut place, mut skipped) = (0, 0);
            for (index, chapter) in chapters.iter().enumerate() {
                if index > 0 {
                    skipped += chapter.missing(&chapters[index - 1]);
                }
                if is_hidden(chapter) {
                    continue;
                }
                if place > 0 {
                    // The gap belongs to whichever of the two comes second on screen.
                    shown[if options.oldest_first { place - 1 } else { place }].missing_above = skipped;
                }
                (place, skipped) = (place + 1, 0);
            }
        }
        if options.oldest_first {
            shown.reverse();
        }
        Ok(ChapterView {
            shown,
            unread: readable.iter().filter(|c| !is_read(c)).map(|c| c.id.clone()).collect(),
            readable: readable.into_iter().map(|c| c.id.clone()).collect(),
            resume: resume.map(|(c, label)| ResumeChapter { id: c.id.clone(), label }),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::model::SeriesItem;
    use super::*;
    use crate::series::chapters::group as merged;
    use crate::library::history::Reading;
    use crate::tests::Fixture;
    use serde_json::json;

    fn item(value: serde_json::Value) -> SeriesItem {
        serde_json::from_value(value).unwrap()
    }
    fn tracked(status: TrackingStatus, chapter: Option<&str>, score: Option<f64>) -> Option<Tracking> {
        Some(Tracking { status, chapter: chapter.map(str::to_owned), volume: None, score })
    }

    #[test]
    fn chapters() {
        let (fixture, t, s) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let upload = |n: &str, groups: &[&str]| json!({ "id": n, "number": n, "groups": groups });
        let list = json!({ "uploads": [upload("9", &["X", "Y", "Z"]), upload("6", &["X"]), upload("5", &["Bad"]), upload("4", &["X"]), upload("3.5", &[]), upload("3", &["X"])] });
        let chapters = merged(serde_json::from_value(list).unwrap());
        let view = |filter| core.chapter_view(t(), s(), chapters.clone(), filter).unwrap();
        let ids = |v: &ChapterView| v.shown.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let gaps = |v: &ChapterView| v.shown.iter().filter(|c| c.missing_above > 0).map(|c| (c.id.clone(), c.missing_above)).collect::<Vec<_>>();

        let new = view(ChapterFilter::All);
        assert!(new.shown.iter().all(|c| !c.is_next && !c.is_read));
        assert_eq!(new.resume, Some(ResumeChapter { id: "c3".into(), label: "Start Reading".into() }));
        assert_eq!((new.shown[0].groups.as_deref(), gaps(&new)), (Some("X, Y +1"), vec![("c6".to_owned(), 2)]));

        core.set_group_rule(t(), Some(s()), "Bad".into(), Some(GroupChoice::Hide)).unwrap();
        core.set_group_rule(t(), None, "Z".into(), Some(GroupChoice::Prefer)).unwrap();
        core.set_tracking(t(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Reading, Some("3.5"), None)).unwrap();
        let read = view(ChapterFilter::All);
        assert_eq!(ids(&read), ["c9", "c6", "c4", "c3.5", "c3"]);
        assert_eq!((read.shown[0].groups.as_deref(), gaps(&read)), (Some("Z, X +1"), vec![("c6".to_owned(), 2)]), "hidden ones aren't missing");
        assert!(read.shown[2].is_next && read.shown[3].is_read);
        assert_eq!(read.resume.unwrap().label, "Continue: Chapter 4");
        assert_eq!(ids(&view(ChapterFilter::Unread)), ["c9", "c6", "c4"]);

        let reading = Reading { chapter: "c6".into(), name: String::new(), page: 4, offset: 0.0, pages: 9, finished: false, read_at: 0 };
        core.record_reading(t(), item(json!({ "id": "a", "title": "A" })), reading, 1).unwrap();
        core.set_app_options(crate::AppOptions { oldest_first: true, ..core.app_options().unwrap() }).unwrap();
        let half = view(ChapterFilter::All);
        assert_eq!((ids(&half)[0].as_str(), gaps(&half)), ("c3", vec![("c9".to_owned(), 2)]));
        assert_eq!(half.shown[3].page.as_deref(), Some("Page 5 of 9"));
        assert_eq!(half.resume.unwrap().label, "Continue: Chapter 6, page 5");
        assert_eq!(chapters[0].progress(tracked(TrackingStatus::OnHold, Some("2"), Some(5.0))), tracked(TrackingStatus::Reading, Some("9"), Some(5.0)).unwrap());

        let is_read = |id: &str| view(ChapterFilter::All).shown.into_iter().find(|c| c.id == id).unwrap().is_read;
        let read_now = |finished| {
            let reading = Reading { chapter: "c3".into(), name: String::new(), page: 1, offset: 0.0, pages: 9, finished, read_at: 0 };
            core.record_reading(t(), item(json!({ "id": "a", "title": "A" })), reading, 1).unwrap();
        };
        read_now(true);
        core.mark_unread(t(), s(), vec!["c3".into()]).unwrap();
        assert!(!is_read("c3") && is_read("c3.5"), "both the number and the history say otherwise");
        assert!(core.series_history(t(), s()).unwrap().iter().all(|r| r.chapter != "c3"));
        read_now(false);
        assert!(!is_read("c3"), "opening it isn't enough");
        read_now(true);
        assert!(is_read("c3"));
        core.mark_unread(t(), s(), vec!["c3".into()]).unwrap();
        let six = chapters.iter().find(|c| c.id == "c6").unwrap().clone();
        core.read_up_to(t(), item(json!({ "id": "a", "title": "A" })), six).unwrap();
        assert!(is_read("c3") && is_read("c6") && !is_read("c9"));
    }

    #[test]
    fn review_caught_up_synced_series_does_not_start_at_chapter_one() {
        let (fixture, t, s) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let upload = |n: &str| json!({ "id": n, "number": n });
        let list = json!({ "uploads": [upload("3"), upload("2"), upload("1")] });
        let chapters = merged(serde_json::from_value(list).unwrap());
        // Reader is caught up on the tracker (e.g. synced from Comick), with no local history yet.
        core.set_tracking(t(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Completed, Some("3"), None)).unwrap();
        let view = core.chapter_view(t(), s(), chapters, ChapterFilter::All).unwrap();
        assert!(view.shown.iter().all(|c| c.is_read));
        assert_eq!(view.resume, None, "caught-up series must not offer Start Reading at chapter 1");
    }

    #[test]
    fn review_restarting_volumes_without_tracked_volume_marks_later_volumes_read() {
        let list = json!({ "volumesRestart": true, "uploads": [
            { "id": "v2c2", "volume": "2", "number": "2" },
            { "id": "v2c1", "volume": "2", "number": "1" },
            { "id": "v1c2", "volume": "1", "number": "2" },
            { "id": "v1c1", "volume": "1", "number": "1" },
        ] });
        let chapters = merged(serde_json::from_value(list).unwrap());
        // Tracker (or imported backup) recorded chapter "1" without a volume.
        let t = tracked(TrackingStatus::Reading, Some("1"), None);
        assert!(chapters[3].is_read(t.clone())); // Vol. 1 Ch. 1
        assert!(!chapters[1].is_read(t), "Vol. 2 Ch. 1 must not be marked read when only chapter 1 without volume is tracked");
    }
}
