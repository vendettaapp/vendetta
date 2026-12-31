//! Series that are missing in the tracker's library, but have user data on this device. The user may have removed them on the tracker's site, or the
//! tracker lost them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::all_sources::listed_id;
use crate::series::form::SeriesAnswer;
use crate::{LibraryEntry, Result, TrackingChange, Undo, Vendetta};

#[uniffi::export]
impl Vendetta {
    /// The last library entries of removed series, until the user decides about them. Locked series are left out.
    pub fn removed_series(&self, tracker: String) -> Result<Vec<LibraryEntry>> {
        let (mut entries, restricted) = (vec![], self.restricted_series()?);
        for owner in self.trackers_in(tracker.clone())? {
            for mut entry in self.with_display_details(&owner, self.store.removed_series(&owner)?)? {
                if self.is_locked(&restricted, &owner, &entry.item.id) {
                    continue;
                }
                if owner != tracker {
                    entry.item.id = listed_id(&owner, &entry.item.id);
                }
                entries.push(entry);
            }
        }
        Ok(entries)
    }
    /// Saves the user's decision about removed series. `brings_back` adds them to the library and the tracker again. Call `sync` afterwards.
    pub fn resolve_removed_series(&self, tracker: String, series: Vec<String>, brings_back: bool) -> Result<Option<Arc<Undo>>> {
        let entries: Vec<_> = self.removed_series(tracker.clone())?.into_iter().filter(|e| series.contains(&e.item.id)).collect();
        let mut ids_by_tracker: HashMap<String, Vec<String>> = HashMap::new();
        for (owner, id) in entries.iter().map(|e| self.resolve_series(tracker.clone(), e.item.id.clone())) {
            ids_by_tracker.entry(owner).or_default().push(id);
        }
        ids_by_tracker.iter().try_for_each(|(owner, ids)| self.store.dismiss_removed_series(owner, ids))?;
        if !brings_back {
            for (owner, ids) in &ids_by_tracker {
                ids.iter().try_for_each(|id| self.set_removed(owner, id, true))?;
            }
            return Ok(None);
        }
        let changes = entries.into_iter().map(|e| {
            let (owner, id) = self.resolve_series(tracker.clone(), e.item.id.clone());
            Ok(TrackingChange { tracking: Some(self.caught_up(&owner, &id, e.tracking)?), item: e.item })
        }).collect::<Result<_>>()?;
        self.change_tracking(tracker, changes)
    }
}

/// More than these weren't joined with others: the list was emptied.
const MAX_LOOKUPS: usize = 10;

impl Vendetta {
    /// Trackers join double entries, also under another title. Looks up where the series went that are missing since the last sync.
    pub(super) async fn follow_replaced_series(&self, tracker: &str, known_removed: &HashSet<String>) -> Result<()> {
        let removed: Vec<_> = self.store.removed_series(tracker)?.into_iter().map(|e| e.item.id).filter(|id| !known_removed.contains(id)).collect();
        if removed.len() > MAX_LOOKUPS {
            return Ok(());
        }
        for id in removed {
            // Most were removed by the user or are gone for good.
            let Ok(answer) = self.fetch::<SeriesAnswer>(tracker, "series", (&id,)).await else { continue };
            let item = answer.page(&self.site_name(tracker)).info.item(None);
            if item.id != id {
                self.move_download_folders(self.store.replace_removed(tracker, &id, &item)?);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::Fixture;
    use crate::{ChapterProgress, SeriesItem, Tracking, TrackingStatus};

    #[test]
    fn series_removed_by_tracker_are_reported() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        for id in ["a", "b", "c"] {
            let item = SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
            core.set_tracking(t(), item.clone(), Some(Tracking { status: TrackingStatus::Reading, chapter: Some("3".into()), ..Default::default() })).unwrap();
            let reading = ChapterProgress { chapter: "c1".into(), name: "1".into(), page: 0, page_offset: 0.0, page_count: 9, is_finished: false, read_at: 0 };
            if id != "c" {
                core.record_reading(t(), item, reading, 5).unwrap();
            }
        }
        core.store.pending_edits("test").unwrap().iter().for_each(|e| core.store.complete_edit("test", e, e.desired.as_ref()).unwrap());
        core.store.replace_library("test", &[]).unwrap();
        let removed = || {
            let mut ids: Vec<_> = core.removed_series(t()).unwrap().into_iter().map(|e| e.item.id).collect();
            ids.sort();
            ids
        };
        assert_eq!(removed(), ["a", "b"], "c has no user data");
        core.add_category(t(), "Secret".into()).unwrap();
        core.set_category_membership(t(), "Secret".into(), vec!["a".into()], true).unwrap();
        core.set_category_rule(t(), "Secret".into(), crate::CategoryRule::Locked).unwrap();
        assert_eq!(removed(), ["b"]);
        core.remove_category(t(), "Secret".into()).unwrap();
        core.resolve_removed_series(t(), vec!["a".into()], true).unwrap();
        assert_eq!((removed(), core.library(t()).unwrap()[0].tracking.chapter.as_deref()), (vec!["b".to_owned()], Some("3")));
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        core.set_tracking(t(), item("b"), Some(Tracking::default())).unwrap();
        assert!(removed().is_empty(), "the user added it again");
        core.set_tracking(t(), item("b"), None).unwrap();
        core.resolve_removed_series(t(), vec!["b".into()], false).unwrap();
        assert!(removed().is_empty() && core.library(t()).unwrap().len() == 1);
    }

    #[test]
    fn a_series_that_the_tracker_joined_with_another_keeps_its_history() {
        let fixture = Fixture::with("export default { series: (id) => ({ id: { a: 'x', b: 'y' }[id] ?? id, title: 'New ' + id }) }");
        let (core, t) = (fixture.open(), || "test".to_owned());
        futures_executor::block_on(core.install_tracker(t(), None)).unwrap();
        for id in ["a", "b", "c", "x"] {
            let item = SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
            core.set_tracking(t(), item.clone(), Some(Tracking { status: TrackingStatus::Reading, ..Default::default() })).unwrap();
            let reading = ChapterProgress { chapter: format!("c-{id}"), name: "1".into(), page: 0, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
            core.record_reading(t(), item, reading, 5).unwrap();
        }
        core.store.pending_edits("test").unwrap().iter().for_each(|e| core.store.complete_edit("test", e, e.desired.as_ref()).unwrap());
        let kept: Vec<_> = core.store.library("test").unwrap().into_iter().filter(|e| e.item.id == "x").collect();
        core.store.replace_library("test", &kept).unwrap();
        futures_executor::block_on(core.follow_replaced_series("test", &["c".to_owned()].into())).unwrap();
        let mut chapters: Vec<_> = core.series_history(t(), "x".into()).unwrap().into_iter().map(|r| r.chapter).collect();
        chapters.sort();
        assert_eq!(chapters, ["c-a", "c-x"], "the library has the other entry");
        let mut gone: Vec<_> = core.removed_series(t()).unwrap().into_iter().map(|e| (e.item.id, e.item.title)).collect();
        gone.sort();
        assert_eq!(gone, [("c".into(), "c".into()), ("y".into(), "New b".to_owned())], "the other entry can be added");
        assert_eq!(core.series_history(t(), "y".into()).unwrap().len(), 1);
    }
}
