//! What can be done with chapters: with one, with those of a volume, and with the selected ones.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use crate::Tracking;
use crate::series::chapter_list::ChapterListItem;
use crate::series::chapters::Chapter;

/// The actions that would change something.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ChapterActions {
    pub can_mark_read: bool,
    pub can_mark_unread: bool,
    /// Whether all of them have a bookmark, so that it can be removed. Otherwise it can be added.
    pub are_bookmarked: bool,
}

impl ChapterActions {
    fn new<'a>(rows: impl Iterator<Item = &'a ChapterListItem> + Clone) -> Self {
        Self {
            can_mark_read: rows.clone().any(|r| !r.is_read),
            can_mark_unread: rows.clone().any(|r| r.is_read || r.has_history),
            are_bookmarked: rows.clone().next().is_some() && rows.clone().all(|r| r.is_bookmarked),
        }
    }
}

/// The actions for these chapters together.
#[uniffi::export]
pub fn chapter_actions(rows: Vec<ChapterListItem>) -> ChapterActions {
    ChapterActions::new(rows.iter())
}

/// Chapters that are picked to change together. Every change returns the new state.
#[derive(uniffi::Object)]
pub struct ChapterPicks {
    rows: Vec<ChapterListItem>,
    state: Mutex<Picked>,
}

struct Picked {
    ids: HashSet<String>,
    /// Where a range starts.
    anchor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterPicksState {
    /// In the order of the list.
    pub ids: Vec<String>,
    /// The chapter at which a range starts. A range can't end there.
    pub anchor: Option<String>,
    pub are_all_picked: bool,
    pub actions: ChapterActions,
}

#[uniffi::export]
impl ChapterPicks {
    /// `rows` are all chapters of the list, `ids` those that are picked at first.
    #[uniffi::constructor]
    pub fn new(rows: Vec<ChapterListItem>, ids: Vec<String>) -> Self {
        Self { rows, state: Mutex::new(Picked { anchor: ids.last().cloned(), ids: ids.into_iter().collect() }) }
    }
    pub fn state(&self) -> ChapterPicksState {
        self.change(|_| {})
    }
    pub fn toggle(&self, id: String) -> ChapterPicksState {
        self.change(|picked| {
            if !picked.ids.remove(&id) {
                picked.ids.insert(id.clone());
                picked.anchor = Some(id);
            }
        })
    }
    /// Picks all chapters of a volume, or none if all of them already were.
    pub fn toggle_volume(&self, ids: Vec<String>) -> ChapterPicksState {
        self.change(|picked| {
            if ids.iter().all(|id| picked.ids.contains(id)) {
                picked.ids.retain(|id| !ids.contains(id));
            } else {
                picked.ids.extend(ids);
            }
        })
    }
    pub fn toggle_all(&self) -> ChapterPicksState {
        self.change(|picked| picked.ids = if picked.ids.len() == self.rows.len() { HashSet::new() } else { self.rows.iter().map(|r| r.id.clone()).collect() })
    }
    /// Picks everything from the anchor to a chapter, which becomes the new anchor.
    pub fn pick_range(&self, to: String) -> ChapterPicksState {
        self.change(|picked| {
            let position = |id: &String| self.rows.iter().position(|r| r.id == *id);
            let Some((a, b)) = picked.anchor.as_ref().and_then(position).zip(position(&to)) else { return };
            picked.ids.extend(self.rows[a.min(b)..=a.max(b)].iter().map(|r| r.id.clone()));
            picked.anchor = Some(to);
        })
    }
}

impl ChapterPicks {
    fn change(&self, change: impl FnOnce(&mut Picked)) -> ChapterPicksState {
        let mut picked = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut picked);
        let rows = self.rows.iter().filter(|r| picked.ids.contains(&r.id));
        ChapterPicksState { ids: rows.clone().map(|r| r.id.clone()).collect(), anchor: picked.anchor.clone(), are_all_picked: picked.ids.len() == self.rows.len(), actions: ChapterActions::new(rows) }
    }
}

/// What the page of a chapter offers for the progress on the tracker.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReadUpToOption {
    /// The chapter is the last one that was read.
    IsLastRead,
    /// `goes_back_from` is the number of the last chapter read, if it is a later one.
    MarkRead { goes_back_from: Option<String> },
}

#[uniffi::export]
impl Chapter {
    /// `None` for a chapter without a number, which trackers can't store.
    pub fn read_up_to_option(&self, tracking: Option<Tracking>) -> Option<ReadUpToOption> {
        let number = self.number.as_ref()?;
        let last_read = tracking.as_ref().and_then(|t| t.chapter.clone());
        // Progress without a volume is in the first one.
        let has_same_volume = self.volume.as_deref().is_none_or(|volume| volume == tracking.as_ref().and_then(|t| t.volume.as_deref()).unwrap_or("1"));
        if last_read.as_ref() == Some(number) && has_same_volume {
            return Some(ReadUpToOption::IsLastRead);
        }
        let is_read = self.is_read_with(tracking.as_ref());
        Some(ReadUpToOption::MarkRead { goes_back_from: last_read.filter(|last| is_read && last != number) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str) -> ChapterListItem {
        ChapterListItem {
            id: id.into(), is_read: false, is_next: false, is_bookmarked: false, has_history: false, is_locked: false, tile_label: String::new(), progress_text: None, groups: None, subtitle: None,
            missing_above_count: 0, older_unread_count: 0, volume_heading: None,
        }
    }
    fn picks(ids: &[&str]) -> ChapterPicks {
        ChapterPicks::new(["5", "4", "3", "2", "1"].map(row).to_vec(), ids.iter().map(|id| (*id).to_owned()).collect())
    }

    #[test]
    fn a_range_goes_both_ways_from_the_last_picked_chapter() {
        let picks = picks(&["4"]);
        assert_eq!(picks.pick_range("2".into()).ids, ["4", "3", "2"]);
        assert_eq!(picks.toggle("3".into()).ids, ["4", "2"]);
        assert_eq!(picks.state().anchor.as_deref(), Some("2"), "a chapter that is put back starts no range");
        assert_eq!(picks.pick_range("5".into()).ids, ["5", "4", "3", "2"]);
        assert_eq!(picks.pick_range("gone".into()).anchor.as_deref(), Some("5"));
        assert_eq!(self::picks(&[]).pick_range("2".into()).ids, [""; 0]);
    }

    #[test]
    fn a_volume_and_the_list_are_picked_and_put_back_as_a_whole() {
        let picks = picks(&["4"]);
        let volume = || vec!["4".to_owned(), "3".to_owned()];
        assert_eq!(picks.toggle_volume(volume()).ids, ["4", "3"]);
        assert_eq!(picks.toggle_volume(volume()).ids, [""; 0]);
        let all = picks.toggle_all();
        assert_eq!((all.ids.len(), all.are_all_picked), (5, true));
        assert!(!picks.toggle("1".into()).are_all_picked);
        assert!(picks.toggle_all().are_all_picked);
        assert_eq!(picks.toggle_all().ids, [""; 0]);
    }

    #[test]
    fn only_what_changes_something_is_offered() {
        let actions = |rows: &[ChapterListItem]| chapter_actions(rows.to_vec());
        assert_eq!(actions(&[]), ChapterActions { can_mark_read: false, can_mark_unread: false, are_bookmarked: false });
        let (read, left, marked) = (ChapterListItem { is_read: true, ..row("1") }, ChapterListItem { has_history: true, ..row("2") }, ChapterListItem { is_bookmarked: true, ..row("3") });
        assert_eq!(actions(std::slice::from_ref(&read)), ChapterActions { can_mark_read: false, can_mark_unread: true, are_bookmarked: false });
        assert_eq!(actions(std::slice::from_ref(&left)), ChapterActions { can_mark_read: true, can_mark_unread: true, are_bookmarked: false });
        assert_eq!(actions(std::slice::from_ref(&marked)), ChapterActions { can_mark_read: true, can_mark_unread: false, are_bookmarked: true });
        assert_eq!(actions(&[read, marked]), ChapterActions { can_mark_read: true, can_mark_unread: true, are_bookmarked: false });
    }

    #[test]
    fn marking_an_earlier_chapter_goes_back() {
        let option = |number: Option<&str>, volume: Option<&str>, last_read: Option<(&str, Option<&str>)>| {
            let chapter = Chapter { number: number.map(str::to_owned), volume: volume.map(str::to_owned), ..Default::default() };
            chapter.read_up_to_option(last_read.map(|(chapter, volume)| Tracking { chapter: Some(chapter.into()), volume: volume.map(str::to_owned), ..Default::default() }))
        };
        let marks = |goes_back_from: Option<&str>| Some(ReadUpToOption::MarkRead { goes_back_from: goes_back_from.map(str::to_owned) });
        assert_eq!(option(None, None, Some(("4", None))), None);
        assert_eq!(option(Some("4"), None, None), marks(None));
        assert_eq!(option(Some("4"), None, Some(("4", None))), Some(ReadUpToOption::IsLastRead));
        assert_eq!(option(Some("5"), None, Some(("4", None))), marks(None));
        assert_eq!(option(Some("3"), None, Some(("4", None))), marks(Some("4")));
        assert_eq!(option(Some("4"), Some("1"), Some(("4", None))), Some(ReadUpToOption::IsLastRead), "without a volume it is the first one");
        assert_eq!(option(Some("4"), Some("2"), Some(("4", None))), marks(None));
    }
}
