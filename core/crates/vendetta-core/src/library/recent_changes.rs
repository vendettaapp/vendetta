//! Lists the user's recent actions, which can be undone one by one.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use crate::library::organization::RestrictedSeries;
use crate::library::undo::{EntryChange, describe_changes};
use crate::model::SeriesItem;
use crate::series::custom_covers::{ApplyDetails, DisplayDetails};
use crate::store::RowChange;
use crate::t;
use crate::{Result, SeriesOptions, Tracking, TrackingChange, Vendetta};

/// One action of the user with everything that it changed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecentChange {
    pub id: i64,
    /// Seconds since 1970.
    pub changed_at: i64,
    /// A description such as "Progress changed".
    pub label: String,
    /// The series or category, with the old and the new value.
    pub detail: String,
    /// Whether undoing has an effect, because at least one of the values wasn't changed again since.
    pub can_undo: bool,
}

/// The number of listed actions.
const MAX_ACTIONS: u32 = 200;

#[uniffi::export]
impl Vendetta {
    /// Newest first.
    pub fn recent_changes(&self) -> Result<Vec<RecentChange>> {
        let (mut recent, series_numbers) = (vec![], self.store.series_numbers()?);
        // Trackers that were removed since are included, so that the titles of their series are found.
        let known_trackers: BTreeSet<_> = series_numbers.keys().map(|(tracker, _)| tracker.clone()).collect();
        let trackers = self.library_tracker_ids()?.into_iter().chain(known_trackers).collect();
        let describer = ActionDescriber { core: self, restricted: self.restricted_series()?, trackers, looks: RefCell::default() };
        for (id, changed_at) in self.store.actions(MAX_ACTIONS)? {
            let changes = self.store.action_changes(id)?;
            let entries: Vec<_> = changes.iter().filter_map(EntryChange::from_row).collect();
            let description = if entries.is_empty() { describer.describe_other_changes(&changes)? } else { describer.describe_library_changes(&entries, &series_numbers)? };
            let Some((label, detail)) = description else { continue };
            recent.push(RecentChange { id, changed_at, label, detail, can_undo: self.can_undo(changes)? });
        }
        Ok(recent)
    }
    /// Undoes an action. Values that were changed again since stay as they are. Call `sync` afterwards.
    pub fn undo_change(&self, id: i64) -> Result<()> {
        self.undo_action(id)
    }
}

fn describe_difference(old: &Tracking, new: &Tracking) -> String {
    let none = || t::library::NONE.get().to_owned();
    let mut parts = vec![];
    if old.status != new.status {
        parts.push((old.status.label(), new.status.label()));
    }
    if !old.has_same_position(new) {
        // From one volume to the next, the number can be lower.
        let has_moved_on = old.volume != new.volume;
        let name = |t: &Tracking| match (&t.chapter, &t.volume) {
            (Some(chapter), Some(volume)) if has_moved_on => t::chapters::volume_chapter(chapter, volume),
            (Some(chapter), _) => t::library::chapter_short(chapter),
            (None, _) => none(),
        };
        parts.extend(Some((name(old), name(new))).filter(|(old, new)| old != new));
    }
    if old.score != new.score {
        let name = |t: &Tracking| t.score.map_or_else(none, |s| s.to_string());
        parts.push((name(old), name(new)));
    }
    parts.into_iter().map(|(old, new)| format!("{old} → {new}")).collect::<Vec<_>>().join(", ")
}

/// Joins the first three titles.
fn join_titles(titles: &[String]) -> String {
    let more_count = titles.len().saturating_sub(3);
    titles[..titles.len() - more_count].join(", ") + &if more_count > 0 { format!(" +{more_count}") } else { String::new() }
}

/// Describes actions. Actions with a locked series aren't described, which leaves them out of the list.
struct ActionDescriber<'a> {
    core: &'a Vendetta,
    restricted: RestrictedSeries,
    trackers: Vec<String>,
    looks: RefCell<HashMap<String, DisplayDetails>>,
}

impl ActionDescriber<'_> {
    /// The displayed title of a series, or `None` if it is locked.
    fn visible_title(&self, tracker: &str, mut item: SeriesItem) -> Result<Option<String>> {
        if self.core.is_locked(&self.restricted, tracker, &item.id) {
            return Ok(None);
        }
        let mut looks = self.looks.borrow_mut();
        if !looks.contains_key(tracker) {
            looks.insert(tracker.to_owned(), self.core.display_details(tracker)?);
        }
        item.apply_details(&looks[tracker]);
        Ok(Some(item.title))
    }

    /// Describes changes in the library. A series on several trackers counts once.
    fn describe_library_changes(&self, entries: &[EntryChange], series_numbers: &HashMap<(String, String), i64>) -> Result<Option<(String, String)>> {
        let Some(titles) = entries.iter().map(|e| self.visible_title(&e.tracker, e.item.clone())).collect::<Result<Option<Vec<_>>>>()? else { return Ok(None) };
        let mut seen_series = HashSet::new();
        let (entries, titles): (Vec<_>, Vec<_>) = entries.iter().zip(titles).filter(|(e, _)| series_numbers.get(&(e.tracker.clone(), e.item.id.clone())).is_none_or(|n| seen_series.insert(*n))).unzip();
        let new_tracking = |e: &EntryChange| e.after.as_ref().map(|a| a.tracking.clone());
        let changes: Vec<_> = entries.iter().map(|e| TrackingChange { item: e.item.clone(), tracking: new_tracking(e) }).collect();
        let previous = entries.iter().filter_map(|e| Some((e.item.id.clone(), e.before.as_ref()?.tracking.clone()))).collect();
        let difference = match entries.as_slice() {
            [entry] => entry.before.as_ref().zip(entry.after.as_ref()).map_or_else(String::new, |(b, a)| describe_difference(&b.tracking, &a.tracking)),
            _ => String::new(),
        };
        let titles_text = join_titles(&titles);
        Ok(Some((describe_changes(&changes, &previous), if difference.is_empty() { titles_text } else { format!("{titles_text}: {difference}") })))
    }

    /// Describes all other changes. Returns `None` for changes that aren't worth listing.
    fn describe_other_changes(&self, changes: &[RowChange]) -> Result<Option<(String, String)>> {
        let rows_of = |table: &str| changes.iter().filter(|c| c.table == table).collect::<Vec<_>>();
        let row = |c: &RowChange| c.after.clone().or_else(|| c.before.clone()).unwrap_or_default();
        let text = |row: &Value, name: &str| row[name].as_str().unwrap_or_default().to_owned();
        // Whether the row was added and whether it was deleted.
        let added_or_deleted = |c: &RowChange| (c.before.is_none(), c.after.is_none());
        let series_title = |c: &RowChange| {
            match row(c)["series"].as_i64().unwrap_or_default() {
                // A rule for all series.
                0 => Ok(Some(String::new())),
                // If the series isn't found, it could be a locked one, so the action isn't listed.
                number => self.core.store.items_by_series(&[number], &self.trackers)?.remove(&number).map_or(Ok(None), |(tracker, item)| self.visible_title(&tracker, item)),
            }
        };
        let join_parts = |a: String, b: String| if a.is_empty() || b.is_empty() { a + &b } else { format!("{a}: {b}") };

        let marks = rows_of("marks");
        if let Some(first) = marks.first() {
            let is_read = first.after.as_ref().is_some_and(|m| m["finished"] == 1);
            let count = marks.len() as u64;
            let label = if is_read { t::undo::marked_read(count) } else { t::undo::marked_unread(count) };
            return Ok(series_title(first)?.map(|name| (label, name)));
        }
        let categories = rows_of("categories");
        if let Some(first) = categories.first() {
            let label = match added_or_deleted(first) {
                _ if categories.len() > 1 => t::undo::CATEGORIES_CHANGED,
                (true, _) => t::undo::CATEGORY_ADDED,
                (_, true) => t::undo::CATEGORY_REMOVED,
                _ => t::undo::CATEGORIES_CHANGED,
            };
            return Ok(Some((label.get().to_owned(), categories.iter().take(3).map(|c| text(&row(c), "name")).collect::<Vec<_>>().join(", "))));
        }
        let members = rows_of("category_series");
        if !members.is_empty() {
            let mut names = vec![];
            let mut seen = HashSet::new();
            for row in members.into_iter().map(row) {
                let (tracker, id) = (text(&row, "tracker"), text(&row, "series"));
                let item = self.core.store.entry(&tracker, &id)?.map_or(SeriesItem { id: id.clone(), ..Default::default() }, |e| e.item);
                let Some(name) = self.visible_title(&tracker, item)? else { return Ok(None) };
                if !name.is_empty() && seen.insert(id) {
                    names.push(name);
                }
            }
            return Ok(Some((t::undo::CATEGORIES_CHANGED.get().to_owned(), join_titles(&names))));
        }
        if let Some(c) = rows_of("bookmarks").first() {
            let label = if c.after.is_none() { t::undo::BOOKMARK_REMOVED } else { t::undo::BOOKMARK_ADDED };
            return Ok(series_title(c)?.map(|name| (label.get().to_owned(), join_parts(name, text(&row(c), "name")))));
        }
        if let Some(c) = rows_of("favorite_pages").first() {
            let label = if c.after.is_none() { t::reader::PAGE_DROPPED } else { t::reader::PAGE_KEPT };
            let page: Value = row(c)["page"].as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
            return Ok(series_title(c)?.map(|name| (label.get().to_owned(), join_parts(name, text(&page, "name")))));
        }
        if let Some(c) = rows_of("unwanted").first() {
            let label = if c.after.is_none() { t::undo::SERIES_SHOWN } else { t::undo::SERIES_HIDDEN };
            let row = row(c);
            let item: SeriesItem = row["item"].as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
            return Ok(self.visible_title(&text(&row, "tracker"), item)?.map(|name| (label.get().to_owned(), name)));
        }
        let links = rows_of("links");
        if let Some(c) = links.iter().find(|c| added_or_deleted(c) != (false, false)).or(links.first()) {
            let label = match added_or_deleted(c) {
                (true, _) => t::undo::SOURCE_LINKED,
                (_, true) => t::undo::SOURCE_UNLINKED,
                _ => t::undo::SOURCES_ORDERED,
            };
            let source = row(c)["link"].as_str().and_then(|text| serde_json::from_str::<Value>(text).ok()).map(|link| text(&link, "source_name"));
            return Ok(series_title(c)?.map(|name| (label.get().to_owned(), join_parts(name, source.unwrap_or_default()))));
        }
        if let Some(c) = rows_of("group_rules").first() {
            return Ok(series_title(c)?.map(|name| (t::undo::GROUP_CHANGED.get().to_owned(), join_parts(name, text(&row(c), "name")))));
        }
        if let Some(c) = rows_of("counting").first() {
            let (tracker, id) = (text(&row(c), "tracker"), text(&row(c), "series"));
            let item = self.core.store.stored_item(&tracker, &id)?.unwrap_or(SeriesItem { id, ..Default::default() });
            return Ok(self.visible_title(&tracker, item)?.map(|name| (t::undo::OPTIONS_CHANGED.get().to_owned(), name)));
        }
        let Some(c) = rows_of("series_options").first().copied() else { return Ok(None) };
        let options = |row: &Option<Value>| row.as_ref().and_then(|row| serde_json::from_str::<SeriesOptions>(row["options"].as_str()?).ok()).unwrap_or_default();
        let (before, after) = (options(&c.before), options(&c.after));
        let label = match (before.is_pinned, after.is_pinned) {
            // Pinning a series is a button of its own, so nothing else changed with it.
            (false, true) => t::undo::PINNED,
            (true, false) => t::undo::UNPINNED,
            _ => t::undo::OPTIONS_CHANGED,
        };
        Ok(series_title(c)?.map(|name| (label.get().to_owned(), name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::favorites::FavoritePage;
    use crate::sources::SourceLink;
    use crate::tests::Fixture;
    use crate::{Bookmark, CategoryRule, ChapterProgress, NamedChapter, TrackingStatus};

    #[test]
    fn recent_changes_can_be_undone_one_by_one() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        let at = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() });
        let change = |chapter| core.change_tracking(t(), vec![TrackingChange { item: item.clone(), tracking: at(chapter) }]).unwrap();
        change("4");
        change("5");
        let mark = ChapterProgress { chapter: "c9".into(), name: "9".into(), page: 0, page_offset: 0.0, page_count: 0, is_finished: true, read_at: 0 };
        core.mark_chapters_read(t(), item.clone(), ["c9", "c8"].map(|id| NamedChapter { id: id.into(), name: id[1..].into() }).to_vec()).unwrap();
        core.record_reading(t(), item.clone(), ChapterProgress { chapter: "c1".into(), page_count: 9, ..mark }, 5).unwrap();
        core.add_bookmark(t(), Bookmark { item: item.clone(), chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 }).unwrap();
        let page = FavoritePage { id: String::new(), item: item.clone(), chapter: "c1".into(), chapter_name: "Chapter 1".into(), page: 3, page_count: 9, center_y: None, image_url: None, added_at: 0 };
        core.add_favorite_page(t(), page, vec![1]).unwrap();
        core.add_category(t(), "Best".into()).unwrap();
        core.set_category_membership(t(), "Best".into(), vec!["a".into()], true).unwrap();
        let link = SourceLink { source: "s".into(), source_name: "S".into(), manga: "m".into(), title: "A".into(), cover: None, detail: None, backend: Default::default() };
        core.save_source_link(t(), "b".into(), &link).unwrap();
        core.link_source(t(), "a".into(), link).unwrap();
        let list = || core.recent_changes().unwrap();
        let descriptions: Vec<_> = list().into_iter().map(|c| (c.label, c.detail)).collect();
        let expected = [
            ("Source linked", "A: S"), ("Categories changed", "A"), ("Category added", "Best"), ("Added to favorite pages", "A: Chapter 1"), ("Bookmark added", "A: Chapter 1"),
            ("Marked 2 chapters as read", "A"), ("Progress changed", "A: Ch. 4 → Ch. 5"), ("Added to your library", "A"),
        ];
        assert_eq!(descriptions, expected.map(|(a, b)| (a.to_owned(), b.to_owned())), "reading and automatic links aren't listed");

        let undo = |label: &str| core.undo_change(list().into_iter().find(|c| c.label == label).unwrap().id).unwrap();
        undo("Source linked");
        assert!(core.source_links(t(), "a".into()).unwrap().is_empty() && !core.source_links(t(), "b".into()).unwrap().is_empty());
        undo("Marked 2 chapters as read");
        assert_eq!(core.series_history(t(), "a".into()).unwrap().len(), 1);
        undo("Progress changed");
        assert_eq!(core.library(t()).unwrap()[0].tracking.chapter.as_deref(), Some("4"));
        assert_eq!(list().len(), 5, "undone actions aren't listed any more");
        // The progress changes twice more.
        change("7");
        change("8");
        let first = list().into_iter().find(|c| c.detail.ends_with("Ch. 4 → Ch. 7")).unwrap();
        assert!(!first.can_undo && list()[0].can_undo);

        core.set_chapter_offset(t(), "a".into(), 3, 100).unwrap();
        assert_eq!((list()[0].label.as_str(), list()[0].detail.as_str()), ("Options of the series changed", "A"));
        undo("Options of the series changed");
        assert_eq!(core.series_options(t(), "a".into()).unwrap(), SeriesOptions::default());

        core.set_series_options(t(), "a".into(), SeriesOptions { title: "My A".into(), ..Default::default() }).unwrap();
        assert_eq!(list()[1].detail, "My A: Ch. 7 → Ch. 8", "the custom title is used");
        for (is_pinned, label) in [(true, "Pinned to the top"), (false, "No longer pinned")] {
            core.set_series_pinned(t(), "a".into(), is_pinned).unwrap();
            assert_eq!((list()[0].label.as_str(), list()[0].detail.as_str()), (label, "My A"));
        }
        core.set_category_rule(t(), "Best".into(), CategoryRule::Locked).unwrap();
        assert!(list().iter().all(|c| !c.detail.contains('A')), "{:?}", list());
    }

    #[test]
    fn changes_follow_merged_series() {
        let core = Fixture::new().open();
        ["one", "two"].iter().for_each(|t| core.store.save_tracker(t, "1.0.0", "", "", "").unwrap());
        let item = |id: &str| SeriesItem { id: id.into(), title: id.to_uppercase(), ..Default::default() };
        // Both series have changes, so the result doesn't depend on which number is kept.
        for (tracker, id) in [("one", "a"), ("two", "x")] {
            let bookmark = Bookmark { item: item(id), chapter: id.into(), name: id.into(), added_at: 5 };
            core.add_bookmark(tracker.into(), bookmark).unwrap();
            core.remove_bookmark(tracker.into(), id.into(), id.into()).unwrap();
        }
        let page = FavoritePage { id: String::new(), item: item("x"), chapter: "c1".into(), chapter_name: "1".into(), page: 3, page_count: 9, center_y: None, image_url: None, added_at: 0 };
        let page = core.add_favorite_page("two".into(), page, vec![1]).unwrap();
        core.remove_favorite_pages(vec![page.id]).unwrap();
        let change_count = core.recent_changes().unwrap().len();
        core.store.link_series(("one", &item("a")), ("two", &item("x"))).unwrap();
        assert_eq!(core.recent_changes().unwrap().len(), change_count);
        core.add_category("one".into(), "Secret".into()).unwrap();
        core.set_category_rule("one".into(), "Secret".into(), CategoryRule::Locked).unwrap();
        core.set_category_membership("one".into(), "Secret".into(), vec!["a".into()], true).unwrap();
        assert!(core.recent_changes().unwrap().iter().all(|c| c.detail == "Secret"), "{:?}", core.recent_changes().unwrap());
        core.remove_category("one".into(), "Secret".into()).unwrap();

        let undo = |label: &str| {
            let changes = core.recent_changes().unwrap();
            changes.into_iter().filter(|c| c.label == label).for_each(|c| core.undo_change(c.id).unwrap());
        };
        undo("Bookmark removed");
        for (tracker, id) in [("one", "a"), ("two", "x")] {
            assert_eq!(core.bookmarks(tracker.into(), Some(id.into())).unwrap().len(), 2);
        }
        // After unlinking, the changes belong to the series of their tracker.
        core.store.unlink_series("one", "a", "two").unwrap();
        undo("Removed from favorite pages");
        let favorite_count = |tracker: &str| core.favorite_pages(tracker.into(), None, String::new()).unwrap().len();
        assert_eq!((favorite_count("one"), favorite_count("two")), (0, 1));
    }
}
