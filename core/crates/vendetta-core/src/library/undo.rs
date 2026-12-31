//! Undoes changes to the library, to series and to the history.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};

use crate::all_sources::BUILT_IN;
use crate::library::changed_value;
use crate::model::SeriesItem;
use crate::reader::hidden_pages::HiddenPage;
use crate::sources::progress::RemoteProgress;
use crate::store::{ActionScope, RowChange, ReadingRow, begin_action};
use crate::t;
use crate::{LibraryEntry, Result, Tracking, Vendetta};

/// A change of a series in the library. A tracking of `None` removes the series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackingChange {
    pub item: SeriesItem,
    pub tracking: Option<Tracking>,
}

/// An action of the user that can be undone.
#[derive(uniffi::Object)]
pub struct Undo {
    label: String,
    action: UndoAction,
}

enum UndoAction {
    /// The id of an action in the change log.
    Logged(i64),
    /// Rows that were removed from the history. The change log doesn't have them.
    RemovedHistory(Vec<ReadingRow>),
    /// Pages that were shown again, with the times when they were hidden.
    UnhiddenPages(Vec<(HiddenPage, i64)>),
}

#[uniffi::export]
impl Undo {
    /// A description such as "Removed from your library".
    pub fn label(&self) -> String {
        self.label.clone()
    }
}

impl Undo {
    pub(crate) fn for_action(action: &ActionScope, label: impl Into<String>) -> Arc<Self> {
        Arc::new(Self { label: label.into(), action: UndoAction::Logged(action.id) })
    }
    pub(crate) fn for_removed_history(rows: Vec<ReadingRow>) -> Arc<Self> {
        Arc::new(Self { label: t::undo::HISTORY_REMOVED.get().into(), action: UndoAction::RemovedHistory(rows) })
    }
    pub(crate) fn for_unhidden_pages(pages: Vec<(HiddenPage, i64)>) -> Arc<Self> {
        Arc::new(Self { label: t::undo::HIDDEN_PARTS_SHOWN.get().into(), action: UndoAction::UnhiddenPages(pages) })
    }
}

#[uniffi::export]
impl Vendetta {
    /// Saves edits in the local library. Call `sync` afterwards to send them. Returns `None` if nothing changed.
    pub fn change_tracking(&self, tracker: String, changes: Vec<TrackingChange>) -> Result<Option<Arc<Undo>>> {
        let current: HashMap<_, _> = self.library(tracker.clone())?.into_iter().map(|e| (e.item.id, e.tracking)).collect();
        let changes: Vec<_> = changes.into_iter().filter(|c| current.get(&c.item.id) != c.tracking.as_ref()).collect();
        if changes.is_empty() {
            return Ok(None);
        }
        // Edits of linked trackers belong to the same action.
        let action = begin_action()?;
        let label = describe_changes(&changes, &current);
        for TrackingChange { item, tracking } in changes {
            let starts_reread = tracking.as_ref().zip(current.get(&item.id)).is_some_and(|(new, old)| new.starts_reread(old));
            let (owner, resolved) = self.resolve_item(tracker.clone(), item.clone());
            let id = item.id.clone();
            let is_new = tracking.is_some() && !current.contains_key(&id);
            self.set_tracking(tracker.clone(), item, tracking)?;
            if is_new {
                self.apply_new_series_placement(&tracker, &id)?;
                let language = self.chapter_language(owner.clone(), resolved.id.clone(), vec![])?;
                let chapters = self.cached_chapters(tracker.clone(), id, language).map(|c| c.value).unwrap_or_default();
                self.count_read_chapters(&owner, &resolved.id, &chapters)?;
            }
            if starts_reread {
                self.store.start_reread(&owner, &resolved.id, None)?;
            }
        }
        Ok(Some(Undo::for_action(&action, label)))
    }

    /// Undoes an action. Call `sync` afterwards if it changed the library.
    pub fn undo(&self, step: Arc<Undo>) -> Result<()> {
        match &step.action {
            UndoAction::Logged(id) => self.undo_action(*id),
            UndoAction::RemovedHistory(rows) => self.store.restore_history(rows),
            UndoAction::UnhiddenPages(pages) => pages.iter().try_for_each(|(page, hidden_at)| self.store.add_hidden_page(page, *hidden_at)),
        }
    }
}

impl Vendetta {
    /// The changes of an action whose values weren't changed again since, in the library and in other tables.
    fn undoable_changes(&self, changes: Vec<RowChange>) -> Result<(Vec<EntryChange>, Vec<RowChange>)> {
        let (library, mut others): (Vec<_>, Vec<_>) = changes.into_iter().partition(|c| c.table == LIBRARY_TABLE);
        let (mut entries, mut unmodified, mut changed) = (vec![], vec![], vec![]);
        for entry in library.iter().filter_map(EntryChange::from_row) {
            let is_unmodified = entry.is_unmodified(self.tracking_of(&entry.tracker, &entry.item.id)?.as_ref());
            let series_ids = self.store.series_number(&entry.tracker, &entry.item.id)?.map(|n| json!(n)).into_iter().chain([json!(entry.item.id)]);
            if is_unmodified { unmodified.extend(series_ids) } else { changed.extend(series_ids) }
            entries.extend(is_unmodified.then_some(entry));
        }
        // If the library entry of a series was changed again, other changes of the series aren't undone either. During a reread, chapters would be marked
        // as read otherwise, and a series that stays in the library would lose its category.
        others.retain(|c| !changed.contains(&c.row()["series"]) || unmodified.contains(&c.row()["series"]));
        Ok((entries, self.store.unmodified_since(others)?))
    }
    pub(crate) fn can_undo(&self, changes: Vec<RowChange>) -> Result<bool> {
        let (entries, others) = self.undoable_changes(changes)?;
        Ok(!entries.is_empty() || !others.is_empty())
    }
    pub(crate) fn undo_action(&self, action: i64) -> Result<()> {
        let changes = self.store.action_changes(action)?;
        let series_of = |changes: &mut dyn Iterator<Item = &EntryChange>| changes.map(|e| (e.tracker.clone(), e.item.id.clone())).collect::<HashSet<_>>();
        let changed_series = series_of(&mut changes.iter().filter_map(EntryChange::from_row).collect::<Vec<_>>().iter());
        let (library, others) = self.undoable_changes(changes)?;
        let undone_series = series_of(&mut library.iter());
        match find_category_rename(&others) {
            // Renaming keeps the series that were added since.
            Some((tracker, old_name, new_name)) => self.rename_category_everywhere(&tracker, &new_name, &old_name)?,
            None => self.store.revert(&others)?,
        }
        for row in others.iter().filter(|c| c.table == "counting").filter_map(|c| c.before.as_ref().or(c.after.as_ref())) {
            // The cached latest chapter of the source was converted with the old offset.
            self.store.clear_latest_source_chapter(row["tracker"].as_str().unwrap_or_default(), row["series"].as_str().unwrap_or_default())?;
        }
        for entry in library {
            let current = self.tracking_of(&entry.tracker, &entry.item.id)?;
            let reverted = entry.reverted_tracking(current.as_ref());
            if current != reverted {
                if entry.tracker == BUILT_IN { self.save_local_tracking(entry.item, reverted)? } else { self.store.save_edit(&entry.tracker, entry.item, reverted)? }
            }
            // The old entry also has the dates. It is only restored if nothing else changed.
            if let Some(before) = entry.before.filter(|b| Some(&b.tracking) == self.tracking_of(&entry.tracker, &b.item.id).ok().flatten().as_ref()) {
                self.store.restore_entry(&entry.tracker, &before)?;
            }
        }
        // Last, because an old entry has the latest chapter of its time.
        for change in others.iter().filter(|c| c.table == "series_options") {
            self.update_latest_after_undo(change)?;
        }
        if !undone_series.is_empty() || !others.is_empty() {
            for (tracker, series, chapters) in self.store.logged_server_marks(action)? {
                let key = (tracker, series);
                // If the library entry was changed again, the chapters stay read.
                if undone_series.contains(&key) || !changed_series.contains(&key) {
                    self.unmark_on_server(&key.0, &key.1, chapters)?;
                }
            }
        }
        self.report_undone_marks(&others)?;
        self.store.delete_action(action)
    }
}

impl Vendetta {
    /// Takes back that chapters were read because of the number in the library, except for those that were read to the end since.
    fn unmark_on_server(&self, tracker: &str, series: &str, chapters: Vec<String>) -> Result<()> {
        let mut here: HashMap<_, _> = self.store.chapter_marks(tracker, series)?.0.into_iter().map(|r| (r.chapter.clone(), r)).collect();
        let marks = chapters.into_iter().filter_map(|chapter| match here.remove(&chapter) {
            Some(progress) if progress.is_finished => None,
            progress => Some((chapter, RemoteProgress::of_mark(false, progress.map_or(0, |r| self.image_position(tracker, series, &r.chapter, r.page, r.page_count).0)))),
        }).collect();
        self.queue_marks(tracker, series, &marks)
    }
    /// The user's server also got the marks of the chapters.
    fn report_undone_marks(&self, undone: &[RowChange]) -> Result<()> {
        let mut by_series: HashMap<i64, HashMap<String, RemoteProgress>> = HashMap::new();
        for change in undone.iter().filter(|c| c.table == "marks") {
            let is_finished = |row: &Option<Value>| row.as_ref().is_some_and(|row| row["finished"] == 1);
            let (Some(series), Some(chapter)) = (change.row()["series"].as_i64(), change.row()["chapter"].as_str()) else { continue };
            let number = |name: &str| change.before.as_ref().and_then(|row| row[name].as_u64()).unwrap_or(0) as u32;
            let progress = RemoteProgress { page_count: number("pages"), ..RemoteProgress::of_mark(is_finished(&change.before), number("page")) };
            by_series.entry(series).or_default().insert(chapter.to_owned(), progress);
        }
        if by_series.is_empty() {
            return Ok(());
        }
        for ((tracker, id), number) in self.store.series_numbers()? {
            // The marks are the same for all trackers of a series.
            if let Some(mut marks) = by_series.remove(&number) {
                for (chapter, progress) in &mut marks {
                    let (page, _) = self.image_position(&tracker, &id, chapter, progress.page, progress.page_count);
                    *progress = RemoteProgress::of_mark(progress.is_finished, page);
                }
                self.queue_marks(&tracker, &id, &marks)?;
            }
        }
        Ok(())
    }
}

const LIBRARY_TABLE: &str = "library";

/// If a category was renamed: the tracker, the old name and the new name.
fn find_category_rename(changes: &[RowChange]) -> Option<(String, String, String)> {
    let is_name = |c: &&RowChange| c.table == "categories" && c.is_insert() != c.is_delete();
    let [first, second] = changes.iter().filter(is_name).collect::<Vec<_>>()[..] else { return None };
    let (old, new) = if first.is_delete() { (first, second) } else { (second, first) };
    let text = |c: &RowChange, name: &str| c.row()[name].as_str().map(str::to_owned);
    (old.is_delete() && new.is_insert()).then_some(())?;
    Some((text(old, "tracker")?, text(old, "name")?, text(new, "name")?))
}

/// The change of one library entry by an action.
pub(crate) struct EntryChange {
    pub(crate) tracker: String,
    pub(crate) item: SeriesItem,
    pub(crate) before: Option<LibraryEntry>,
    pub(crate) after: Option<LibraryEntry>,
}

impl EntryChange {
    /// Returns `None` for rows of other tables.
    pub(crate) fn from_row(c: &RowChange) -> Option<Self> {
        if c.table != LIBRARY_TABLE {
            return None;
        }
        let entry = |row: &Option<Value>| serde_json::from_str::<LibraryEntry>(row.as_ref()?["entry"].as_str()?).ok();
        let (before, after) = (entry(&c.before), entry(&c.after));
        let tracker = c.before.as_ref().or(c.after.as_ref())?["tracker"].as_str()?.to_owned();
        Some(Self { tracker, item: before.as_ref().or(after.as_ref())?.item.clone(), before, after })
    }
    /// Whether the fields that the action changed still have the same values. Other fields can differ, because trackers round scores or add volumes.
    fn is_unmodified(&self, current: Option<&Tracking>) -> bool {
        match (self.before.as_ref().map(|e| &e.tracking), self.after.as_ref().map(|e| &e.tracking), current) {
            (_, None, None) => true,
            // Undoing removes an added series, so nothing except its dates may have changed since.
            (None, Some(a), Some(current)) => {
                let is_score = |s: f64| a.score.is_some_and(|old_score| (old_score - s).abs() < 1.0);
                (current.status, &current.chapter, &current.note, current.rereads) == (a.status, &a.chapter, &a.note, a.rereads) && current.score.is_none_or(is_score) && current.lists.iter().all(|l| a.lists.contains(l))
            }
            (Some(b), Some(a), Some(current)) => {
                let [before, after, current] = [b, a, current].map(|t| json!(t));
                before.as_object().is_some_and(|fields| fields.iter().all(|(name, value)| *value == after[name] || after[name] == current[name]))
            }
            _ => false,
        }
    }
    /// The current tracking with the changes of the action reverted.
    fn reverted_tracking(&self, current: Option<&Tracking>) -> Option<Tracking> {
        let before = &self.before.as_ref()?.tracking;
        let Some((after, current)) = self.after.as_ref().map(|e| &e.tracking).zip(current) else { return Some(before.clone()) };
        // Only the fields that the action changed are reverted.
        let reverted = Tracking {
            status: changed_value(&after.status, &before.status, &current.status),
            chapter: changed_value(&after.chapter, &before.chapter, &current.chapter),
            volume: changed_value(&after.volume, &before.volume, &current.volume),
            score: changed_value(&after.score, &before.score, &current.score),
            ..Default::default()
        };
        Some(reverted.with_merged_details(after, before, current))
    }
}

/// Describes the changes of an action.
pub(crate) fn describe_changes(changes: &[TrackingChange], previous: &HashMap<String, Tracking>) -> String {
    let count = changes.len();
    if changes.iter().all(|c| c.tracking.is_none()) {
        return if count == 1 { t::undo::REMOVED.get().to_owned() } else { t::undo::removed_series(count as u64) };
    }
    if count > 1 {
        return t::undo::changed_series(count as u64);
    }
    let (new, old) = (changes[0].tracking.as_ref(), previous.get(&changes[0].item.id));
    let Some((new, old)) = new.zip(old) else { return t::undo::ADDED.get().to_owned() };
    if new.status != old.status {
        let chapter = new.chapter.clone().filter(|_| !new.has_same_position(old)).map(t::chapters::chapter);
        return [Some(t::undo::now_status(new.status.label())), chapter].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    }
    if new.score != old.score {
        t::undo::SCORE_CHANGED
    } else if (&new.chapter, &new.volume) == (&old.chapter, &old.volume) {
        t::undo::DETAILS_CHANGED
    } else {
        t::undo::PROGRESS_CHANGED
    }
    .get()
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::organization::Bookmark;
    use crate::tests::Fixture;
    use crate::{ChapterProgress, NamedChapter, TrackingStatus};

    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn library_changes_can_be_undone() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let reading = Tracking { status: TrackingStatus::Reading, chapter: Some("5".into()), score: Some(8.0), ..Default::default() };
        for id in ["a", "b"] {
            core.set_tracking(t(), item(id), Some(reading.clone())).unwrap();
        }
        core.store.pending_edits("test").unwrap().iter().for_each(|e| core.store.complete_edit("test", e, e.desired.as_ref()).unwrap());
        let mut old = core.store.library("test").unwrap().remove(0);
        old.added_at = Some("2020-01-01T00:00:00Z".into());
        core.store.restore_entry("test", &old).unwrap();
        let before = core.library(t()).unwrap();

        let change = |id: &str, tracking| TrackingChange { item: item(id), tracking };
        let removed = core.change_tracking(t(), vec![change("a", None), change("b", None)]).unwrap().unwrap();
        assert_eq!((removed.label(), core.library(t()).unwrap().len()), ("Removed 2 series".to_owned(), 0));
        core.undo(removed).unwrap();
        assert_eq!(core.library(t()).unwrap(), before, "with the dates, and without pending edits");

        let paused = Tracking { status: TrackingStatus::OnHold, ..reading.clone() };
        let changed = core.change_tracking(t(), vec![change("a", Some(paused.clone()))]).unwrap().unwrap();
        assert_eq!(changed.label(), "Status: On Hold");
        core.undo(changed).unwrap();
        assert_eq!(core.library(t()).unwrap(), before);
        let finished = Tracking { finished_at: Some("2026-12-24".into()), ..reading.clone() };
        let detailed = core.change_tracking(t(), vec![change("b", Some(finished))]).unwrap().unwrap();
        assert_eq!(detailed.label(), "Details changed");
        core.undo(detailed).unwrap();
        assert!(core.change_tracking(t(), vec![change("a", Some(reading.clone()))]).unwrap().is_none(), "nothing changed");

        let added = core.change_tracking(t(), vec![change("c", Some(reading))]).unwrap().unwrap();
        core.undo(added).unwrap();
        assert_eq!(core.library(t()).unwrap(), before);
    }

    #[test]
    fn removed_history_bookmarks_and_ignored_series_can_be_restored() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for chapter in ["1", "2"] {
            let read = ChapterProgress { chapter: chapter.into(), name: chapter.into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
            core.record_reading(t(), item("a"), read, 60).unwrap();
        }
        let list = || core.history(t(), String::new(), Default::default(), 0, 10).unwrap();
        let state = || (core.series_history(t(), "a".into()).unwrap(), core.reading_totals(t()).unwrap());
        let before = (list(), state());
        for chapters in [vec!["1".to_owned()], vec![]] {
            let undo = core.clear_history(t(), Some("a".into()), chapters).unwrap();
            assert!(list().len() < 2 && state() == before.1, "chapters stay read");
            core.undo(undo).unwrap();
            assert_eq!((list(), state()), before);
        }
        core.undo(core.set_series_ignored(t(), item("x"), true).unwrap()).unwrap();
        assert!(core.ignored_series(t()).unwrap().is_empty());
        let bookmark = Bookmark { item: item("a"), chapter: "1".into(), name: "1".into(), added_at: 0 };
        core.add_bookmark(t(), bookmark).unwrap();
        core.undo(core.remove_bookmark(t(), "a".into(), "1".into()).unwrap()).unwrap();
        assert_eq!(core.bookmarks(t(), None).unwrap().len(), 1);
    }

    #[test]
    fn undoing_an_addition_keeps_later_changes() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        core.add_category(t(), "Later".into()).unwrap();
        core.change_setting("newSeries".into(), crate::settings::form::FormValue::Text { text: "in:Later".into() }, Some(t())).unwrap();
        let planned = Tracking { status: TrackingStatus::Planned, ..Default::default() };
        let later_changes = [
            Tracking { status: TrackingStatus::Completed, chapter: Some("100".into()), ..planned.clone() },
            Tracking { note: Some("Mine".into()), ..planned.clone() },
            Tracking { score: Some(9.0), ..planned.clone() },
        ];
        for (id, later) in ["a", "b", "c"].into_iter().zip(later_changes) {
            core.change_tracking(t(), vec![TrackingChange { item: item(id), tracking: Some(planned.clone()) }]).unwrap();
            let action = core.recent_changes().unwrap()[0].id;
            let can_undo = || core.recent_changes().unwrap().into_iter().find(|c| c.id == action).unwrap().can_undo;
            // A date that the tracker filled in doesn't prevent undoing.
            core.set_tracking(t(), item(id), Some(Tracking { started_at: Some("2026-12-24".into()), ..planned.clone() })).unwrap();
            assert!(can_undo());
            core.set_tracking(t(), item(id), Some(later.clone())).unwrap();
            assert!(!can_undo());
            core.undo_action(action).unwrap();
            assert_eq!(core.tracking_of("test", id).unwrap(), Some(later));
            assert!(core.categories(t()).unwrap()[0].series.contains(&id.to_owned()), "the series keeps its category");
        }
    }

    #[test]
    fn undo_keeps_unread_marks_during_reread() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        let set = |status, chapter: Option<&str>| {
            let tracking = Tracking { status, chapter: chapter.map(str::to_owned), ..Default::default() };
            core.change_tracking(t(), vec![TrackingChange { item: item("a"), tracking: Some(tracking) }]).unwrap().unwrap()
        };
        let chapter = |id: &str| NamedChapter { id: id.into(), name: id.into() };
        let unread = || core.series_history(t(), "a".into()).unwrap().iter().filter(|r| !r.is_finished).count();
        set(TrackingStatus::Completed, Some("4"));
        core.mark_chapters_read(t(), item("a"), ["1", "2", "3", "4"].map(chapter).to_vec()).unwrap();
        let marked_count = core.series_history(t(), "a".into()).unwrap().len();
        let unread_state = || (marked_count - core.series_history(t(), "a".into()).unwrap().len(), unread());
        let before = unread_state();
        let reread = set(TrackingStatus::Rereading, None);
        let started = unread_state();
        assert_ne!(started, before, "all chapters are unread");
        core.undo(reread).unwrap();
        assert_eq!(unread_state(), before);

        let reread = set(TrackingStatus::Rereading, None);
        set(TrackingStatus::Rereading, Some("1"));
        core.undo(reread).unwrap();
        assert_eq!(unread_state(), started, "no chapter is marked as read");
        assert_eq!(core.library(t()).unwrap()[0].tracking.status, TrackingStatus::Rereading);
    }

    #[test]
    fn undo_restores_categories_completely() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        let categories = || core.categories(t()).unwrap().into_iter().map(|c| (c.name, c.series.join(" "))).collect::<Vec<_>>();
        let expect = |expected: &[(&str, &str)]| assert_eq!(categories(), expected.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
        let set_membership = |name: &str, id: &str, is_in| core.set_category_membership(t(), name.into(), vec![id.into()], is_in).unwrap();
        let last_action = || core.store.actions(1).unwrap()[0].0;
        let can_undo = |action| core.can_undo(core.store.action_changes(action).unwrap()).unwrap();
        core.add_category(t(), "Best".into()).unwrap();
        let added = last_action();
        ["a", "b"].iter().for_each(|id| set_membership("Best", id, true));
        assert!(!can_undo(added), "it would remove series that were added later");

        set_membership("Best", "a", false);
        let taken_out = last_action();
        core.remove_category(t(), "Best".into()).unwrap();
        let removed = last_action();
        assert!(!can_undo(taken_out), "the category doesn't exist any more");
        core.add_category(t(), "Best".into()).unwrap();
        set_membership("Best", "c", true);
        assert!(!can_undo(removed));
        core.undo_action(removed).unwrap();
        expect(&[("Best", "c")]);

        // Undoing a rename also updates filters and settings with the name.
        let filters = HashMap::from([("category".to_owned(), crate::FilterValue::MultiSelect { include: vec!["Best".into()], exclude: vec![] })]);
        core.save_library_filter(t(), "Mine".into(), filters.clone(), crate::LibraryShelf::All).unwrap();
        core.change_setting("newSeries".into(), crate::settings::form::FormValue::Text { text: "in:Best".into() }, Some(t())).unwrap();
        let options = core.app_options().unwrap();
        core.rename_category(t(), "Best".into(), "Top".into()).unwrap();
        let renamed = last_action();
        assert_ne!(core.app_options().unwrap(), options);
        set_membership("Top", "d", true);
        assert!(can_undo(renamed));
        core.undo_action(renamed).unwrap();
        expect(&[("Best", "c d")]);
        assert_eq!(core.app_options().unwrap(), options);
    }
}
