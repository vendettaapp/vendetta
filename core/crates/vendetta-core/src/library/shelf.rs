//! What the reader arranged on this device and no tracker knows about: categories, groups and bookmarks.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::undo::Undo;
use crate::model::SeriesItem;
use crate::settings::options::choices;
use crate::store::now;
use crate::t;
use crate::{LibraryEntry, Result, Vendetta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesCategory {
    pub name: String,
    /// The tracker's ids.
    pub series: Vec<String>,
    pub rule: CategoryRule,
}

choices! {
    /// Where the series of a category can be seen.
    CategoryRule {
        /// Everywhere.
        #[default] Shown = t::categories::RULE_SHOWN,
        /// In the library only when it is open.
        Hidden = t::categories::RULE_HIDDEN,
        /// The same, and the app asks who it is before it opens.
        Locked = t::categories::RULE_LOCKED,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum GroupChoice {
    /// Read their release when a source has several.
    Prefer,
    Hide,
    /// Like any other group, for a series where the rule for all of them shouldn't count.
    Show,
}

/// What the reader thinks of a group that translates chapters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct GroupRule {
    pub group: String,
    pub choice: GroupChoice,
    /// Counts for all series, where a series has no other rule for the group.
    pub everywhere: bool,
}

/// What a reader can choose for a group while looking at a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum GroupStanding {
    Show,
    Prefer,
    Hide,
    PreferEverywhere,
    HideEverywhere,
}

/// `rules` are those of the series, from `group_rules`.
#[uniffi::export]
pub fn group_standing(rules: Vec<GroupRule>, group: &str) -> GroupStanding {
    match rules.iter().find(|r| r.group == group) {
        Some(GroupRule { choice: GroupChoice::Prefer, everywhere, .. }) => if *everywhere { GroupStanding::PreferEverywhere } else { GroupStanding::Prefer },
        Some(GroupRule { choice: GroupChoice::Hide, everywhere, .. }) => if *everywhere { GroupStanding::HideEverywhere } else { GroupStanding::Hide },
        _ => GroupStanding::Show,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Bookmark {
    pub item: SeriesItem,
    /// The tracker's chapter.
    pub chapter: String,
    pub name: String,
    /// Seconds since 1970. Set when added.
    pub added_at: i64,
}

#[uniffi::export]
impl Vendetta {
    /// In the reader's order.
    pub fn categories(&self, tracker: String) -> Result<Vec<SeriesCategory>> {
        self.store.categories(&tracker)
    }
    /// Goes last. Does nothing when there already is one with this name.
    pub fn add_category(&self, tracker: String, name: String) -> Result<()> {
        self.store.add_category(&tracker, name.trim())
    }
    /// Does nothing when another one has the new name.
    pub fn rename_category(&self, tracker: String, name: String, to: String) -> Result<()> {
        self.store.rename_category(&tracker, &name, to.trim())
    }
    pub fn remove_category(&self, tracker: String, name: String) -> Result<Arc<Undo>> {
        let undo = self.undo_category(&tracker, &name)?;
        self.store.remove_category(&tracker, &name)?;
        Ok(undo)
    }
    pub fn set_category_rule(&self, tracker: String, name: String, rule: CategoryRule) -> Result<()> {
        self.store.set_category_rule(&tracker, &name, rule)
    }
    pub fn arrange_categories(&self, tracker: String, names: Vec<String>) -> Result<()> {
        self.store.arrange_categories(&tracker, &names)
    }
    /// Puts these series into the category, or takes them out.
    pub fn categorize(&self, tracker: String, category: String, series: Vec<String>, member: bool) -> Result<()> {
        let mut series = series;
        if tracker == BUILT_IN && !member {
            // It may be in there under one of its other ids.
            let also = self.library(tracker.clone())?.into_iter().filter(|e| series.contains(&e.item.id)).flat_map(|e| e.also);
            series.extend(also.collect::<Vec<_>>());
        }
        self.store.categorize(&tracker, &category, &series, member)
    }

    /// Those that count for this series: its own ones, and the ones for everything. Without a series, only the latter.
    pub fn group_rules(&self, tracker: String, series: Option<String>) -> Result<Vec<GroupRule>> {
        let (tracker, series) = self.maybe_real(tracker, series);
        self.store.group_rules(&tracker, series.as_deref())
    }
    /// For one series, or for all. No choice removes the rule.
    pub fn set_group_rule(&self, tracker: String, series: Option<String>, group: String, choice: Option<GroupChoice>) -> Result<()> {
        let (tracker, series) = self.maybe_real(tracker, series);
        self.store.set_group_rule(&tracker, series.as_deref(), &group, choice)
    }
    pub fn set_group_standing(&self, tracker: String, series: String, group: String, standing: GroupStanding) -> Result<()> {
        let set = |series: Option<&String>, choice| self.set_group_rule(tracker.clone(), series.cloned(), group.clone(), choice);
        let own = Some(&series);
        match standing {
            GroupStanding::Prefer => set(own, Some(GroupChoice::Prefer)),
            GroupStanding::Hide => set(own, Some(GroupChoice::Hide)),
            GroupStanding::Show => {
                set(own, None)?;
                // What still counts then is a rule for all series, which stays for the others.
                let remains = self.group_rules(tracker.clone(), own.cloned())?.iter().any(|r| r.group == group);
                if remains { set(own, Some(GroupChoice::Show)) } else { Ok(()) }
            }
            GroupStanding::PreferEverywhere | GroupStanding::HideEverywhere => {
                set(own, None)?;
                set(None, Some(if standing == GroupStanding::PreferEverywhere { GroupChoice::Prefer } else { GroupChoice::Hide }))
            }
        }
    }

    /// Newest first; of one series or all.
    pub fn bookmarks(&self, tracker: String, series: Option<String>) -> Result<Vec<Bookmark>> {
        let own = |tracker: &str, series: Option<&str>| self.dressed(tracker, self.store.bookmarks(tracker, series)?);
        match series {
            Some(series) => {
                let asked = tracker.clone();
                let (tracker, series) = self.real(tracker, series);
                let all = own(&tracker, Some(&series))?;
                Ok(if asked == tracker { all } else { all.into_iter().map(|b| Bookmark { item: listed_item(&tracker, b.item), ..b }).collect() })
            }
            None if tracker != BUILT_IN => own(&tracker, None),
            None => {
                let mut all = vec![];
                for tracker in self.all_trackers()? {
                    all.extend(own(&tracker, None)?.into_iter().map(|b| Bookmark { item: listed_item(&tracker, b.item), ..b }));
                }
                all.sort_by_key(|b| std::cmp::Reverse(b.added_at));
                Ok(all)
            }
        }
    }
    pub fn add_bookmark(&self, tracker: String, bookmark: Bookmark) -> Result<()> {
        let (tracker, item) = self.real_item(tracker, bookmark.item);
        self.store.add_bookmark(&tracker, &Bookmark { item: self.undressed(&tracker, item)?, added_at: now(), ..bookmark })
    }
    pub fn remove_bookmark(&self, tracker: String, series: String, chapter: String) -> Result<Arc<Undo>> {
        let (tracker, series) = self.real(tracker, series);
        let undo = self.undo_bookmark(&tracker, &series, &chapter)?;
        self.store.remove_bookmark(&tracker, &series, &chapter)?;
        Ok(undo)
    }
}

/// Series that keep out of sight, whatever list of whichever tracker they are in: tracker and id.
#[derive(Default)]
pub(crate) struct Apart {
    hidden: HashSet<(String, String)>,
    locked: HashSet<(String, String)>,
}

impl Apart {
    pub(crate) fn has_locked(&self) -> bool {
        !self.locked.is_empty()
    }
}

impl Vendetta {
    pub(crate) fn apart(&self) -> Result<Apart> {
        let mut found = Apart::default();
        for (tracker, category) in self.store.ruled_categories()? {
            let series = category.series.into_iter().map(|s| self.real(tracker.clone(), s));
            match category.rule {
                CategoryRule::Shown => {}
                CategoryRule::Hidden => found.hidden.extend(series),
                CategoryRule::Locked => found.locked.extend(series),
            }
        }
        Ok(found)
    }
    pub(crate) fn is_locked(&self, apart: &Apart, tracker: &str, series: &str) -> bool {
        !apart.locked.is_empty() && apart.locked.contains(&self.real(tracker.to_owned(), series.to_owned()))
    }
    /// Whether an entry stays out of the library's other shelves and the pages.
    pub(crate) fn is_apart(&self, apart: &Apart, tracker: &str, entry: &LibraryEntry) -> bool {
        if apart.locked.is_empty() && apart.hidden.is_empty() {
            return false;
        }
        std::iter::once(&entry.item.id).chain(&entry.also).any(|id| {
            let key = self.real(tracker.to_owned(), id.clone());
            apart.locked.contains(&key) || apart.hidden.contains(&key)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn groups_can_stand_apart_in_one_series() {
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        let of = |series: &str| group_standing(core.group_rules("t".into(), Some(series.into())).unwrap(), "G");
        let set = |series: &str, standing| core.set_group_standing("t".into(), series.into(), "G".into(), standing).unwrap();
        set("1", GroupStanding::HideEverywhere);
        assert_eq!((of("1"), of("2")), (GroupStanding::HideEverywhere, GroupStanding::HideEverywhere));
        set("1", GroupStanding::Show);
        assert_eq!((of("1"), of("2")), (GroupStanding::Show, GroupStanding::HideEverywhere));
        set("2", GroupStanding::Prefer);
        assert_eq!((of("1"), of("2")), (GroupStanding::Show, GroupStanding::Prefer));
    }

    #[test]
    fn categories_can_keep_to_themselves() {
        use crate::{LibraryShelf, Tracking, TrackingStatus};
        let (fixture, t) = (crate::tests::Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let reading = Tracking { status: TrackingStatus::Reading, chapter: Some("1".into()), volume: None, score: None };
        for id in ["a", "b", "c"] {
            let item = SeriesItem { id: id.into(), title: id.into(), chapter: Some("3".into()), ..Default::default() };
            core.set_tracking(t(), item.clone(), Some(reading.clone())).unwrap();
            let read = crate::Reading { chapter: "1".into(), name: "1".into(), page: 1, offset: 0.0, pages: 9, finished: true, read_at: 0 };
            core.record_reading(t(), item, read, 5).unwrap();
        }
        for (name, series) in [("Quiet", "a"), ("Secret", "b")] {
            core.add_category(t(), name.into()).unwrap();
            core.categorize(t(), name.into(), vec![series.into()], true).unwrap();
        }
        core.set_category_rule(t(), "Quiet".into(), CategoryRule::Hidden).unwrap();
        core.set_category_rule(t(), "Secret".into(), CategoryRule::Locked).unwrap();
        let view = |shelf| core.library_view(t(), shelf, String::new(), Default::default()).unwrap();
        let all = view(LibraryShelf::All);
        assert_eq!((all.shown.as_slice(), all.shelves[0].count), (["c".to_owned()].as_slice(), 1));
        assert_eq!(all.shelves.iter().map(|s| (s.title.as_str(), s.count, s.is_locked)).take(3).collect::<Vec<_>>(), [("All", 1, false), ("Quiet", 1, false), ("Secret", 1, true)]);
        assert_eq!(view(LibraryShelf::Category { name: "Secret".into() }).shown, ["b"]);
        assert_eq!(core.library_rail(t(), crate::LibraryRailKind::NewChapters).unwrap().len(), 1);
        assert_eq!(core.history(t(), String::new(), 0, 10).unwrap().iter().filter(|h| h.item.id == "b").count(), 0);
        assert_eq!(core.history(t(), String::new(), 1, 10).unwrap().len(), 1, "pages count what is shown");

        // Removing one brings its series back into view, and that can be undone.
        let undo = core.remove_category(t(), "Quiet".into()).unwrap();
        assert_eq!(view(LibraryShelf::All).shown.len(), 2);
        core.undo(undo).unwrap();
        let back = core.categories(t()).unwrap();
        assert_eq!((back[0].name.as_str(), back[0].rule, back[0].series.as_slice()), ("Quiet", CategoryRule::Hidden, ["a".to_owned()].as_slice()));
    }

    #[test]
    fn categories_keep_their_order_and_series() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        for name in ["B", "A", "B"] {
            store.add_category("t", name).unwrap();
        }
        store.categorize("t", "B", &["1".into(), "2".into()], true).unwrap();
        store.categorize("t", "B", &["1".into()], false).unwrap();
        store.categorize("t", "nowhere", &["1".into()], true).unwrap();
        store.rename_category("t", "B", "A").unwrap();
        store.rename_category("t", "B", "C").unwrap();
        let shown = |store: &Store| store.categories("t").unwrap().into_iter().map(|c| (c.name, c.series)).collect::<Vec<_>>();
        assert_eq!(shown(&store), [("C".to_owned(), vec!["2".to_owned()]), ("A".to_owned(), vec![])]);
        store.arrange_categories("t", &["A".into(), "C".into()]).unwrap();
        assert_eq!(shown(&store)[0].0, "A");
        store.remove_category("t", "C").unwrap();
        store.add_category("t", "C").unwrap();
        assert_eq!(shown(&store)[1], ("C".to_owned(), vec![]));
    }

    #[test]
    fn a_series_overrules_what_counts_everywhere() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        store.set_group_rule("t", None, "Fast", Some(GroupChoice::Hide)).unwrap();
        store.set_group_rule("t", Some("1"), "Fast", Some(GroupChoice::Prefer)).unwrap();
        let of = |series| store.group_rules("t", series).unwrap().iter().map(|r| (r.choice, r.everywhere)).collect::<Vec<_>>();
        assert_eq!(of(Some("1")), [(GroupChoice::Prefer, false)]);
        assert_eq!(of(Some("2")), [(GroupChoice::Hide, true)]);
        store.set_group_rule("t", Some("1"), "Fast", None).unwrap();
        assert_eq!(of(Some("1")), [(GroupChoice::Hide, true)]);
        assert_eq!(of(None), [(GroupChoice::Hide, true)]);
    }
}
