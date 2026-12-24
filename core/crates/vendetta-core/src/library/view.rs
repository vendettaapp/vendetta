//! What the library and a series' chapters show, and in which order.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::library::filters::*;
use crate::library::searching::*;
use crate::library::shelf::CategoryRule;
use crate::model::{Filter, FilterValue, LibraryRailKind, SeriesItem};
use crate::settings::options::choices;
use crate::t;
use crate::{LibraryEntry, Result, Tracking, TrackingStatus, Vendetta};

choices! {
    LibrarySort {
        #[default] Updated = t::library_sort::UPDATED,
        Read = t::library_sort::READ,
        Added = t::library_sort::ADDED,
        Released = t::library_sort::RELEASED,
        Unread = t::library_sort::UNREAD,
        Title = t::library_sort::TITLE,
        Score = t::library_sort::SCORE,
    }
}

#[uniffi::export]
pub fn library_sorts() -> Vec<LibrarySort> {
    LibrarySort::ALL.to_vec()
}

// Library

/// The part of the library that is shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LibraryShelf {
    All,
    Status { status: TrackingStatus },
    Category { name: String },
    /// Filters that the reader kept under a name.
    Filtered { name: String },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ShelfCount {
    pub shelf: LibraryShelf,
    pub title: String,
    pub count: u32,
    /// The app has to ask who it is before it shows what is on it.
    pub is_locked: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryView {
    /// The ids of the series on the shelf, in order.
    pub shown: Vec<String>,
    /// The same in parts, when the reader wants the library divided. A series can be in several.
    pub groups: Vec<LibraryGroup>,
    /// All, then the reader's categories, then what the tracker has.
    pub shelves: Vec<ShelfCount>,
    /// What can be filtered by.
    pub filters: Vec<Filter>,
    /// About every series that the filters let through.
    pub statistics: LibraryStatistics,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryGroup {
    pub title: String,
    pub series: Vec<String>,
}

impl Tracking {
    pub(crate) fn unread(&self, latest: Option<&str>) -> Option<u32> {
        let read = number(Some(self.chapter.as_deref().unwrap_or("0")))?;
        Some((number(latest)? - read).ceil().max(0.0) as u32)
    }
    pub(crate) fn progress(&self, latest: Option<&str>) -> Option<f64> {
        let (read, latest) = (number(self.chapter.as_deref())?, number(latest)?);
        (read > 0.0 && latest > 0.0).then(|| (read / latest).min(1.0))
    }
}
impl TrackingStatus {
    pub(crate) fn is_active(self) -> bool {
        matches!(self, Self::Reading | Self::Rereading)
    }
}

// Chapters

#[uniffi::export]
impl Vendetta {
    /// The library as it's sorted in the settings. `text` is part of a title.
    pub fn library_view(&self, tracker: String, shelf: LibraryShelf, text: String, filter: HashMap<String, FilterValue>) -> Result<LibraryView> {
        let (options, categories, mut entries) = (self.app_options()?, self.categories(tracker.clone())?, self.library(tracker.clone())?);
        let tracking = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking);
        let mut facts = Facts {
            categories: categories.iter().map(|c| (c.name.as_str(), c.series.iter().map(String::as_str).collect())).collect(),
            linked: self.linked(&tracker)?,
            views: HashMap::new(),
            downloaded: self.store.downloaded()?.into_iter().filter_map(|(t, series)| self.listed_series(tracker.clone(), t, series)).collect(),
        };
        let filters = filters(&entries, &categories, facts.linked.values().flatten().collect(), tracking.as_ref().and_then(|t| t.score.as_ref()).map(|s| (s.max, s.step)));
        let views = options.library_views.get(&tracker).cloned().unwrap_or_default();
        facts.views = views.iter().map(|v| (v.name.clone(), still_there(v.filters.clone(), &filters))).collect();
        // Filters are kept, but what they ask for can go away.
        let filter = still_there(filter, &filters);
        let total = entries.len();
        let apart = self.apart()?;
        entries.retain(|e| facts.matches(e, &filter));
        // They only show on the shelf of a category that keeps to itself.
        let rule = |name: &str| categories.iter().find(|c| c.name == name).map_or(CategoryRule::Shown, |c| c.rule);
        let is_on = |e: &LibraryEntry, shelf: &LibraryShelf| {
            let shows_all = matches!(shelf, LibraryShelf::Category { name } if rule(name) != CategoryRule::Shown);
            facts.is_on(e, shelf) && (shows_all || !self.is_apart(&apart, &tracker, e))
        };

        let mut shelves = vec![(LibraryShelf::All, t::library::ALL.get().to_owned())];
        shelves.extend(categories.iter().map(|c| (LibraryShelf::Category { name: c.name.clone() }, c.name.clone())));
        shelves.extend(views.into_iter().map(|v| (LibraryShelf::Filtered { name: v.name.clone() }, v.name)));
        shelves.extend(tracking.iter().flat_map(|t| &t.statuses).map(|s| (LibraryShelf::Status { status: *s }, s.label())));
        let count = |shelf: &LibraryShelf| entries.iter().filter(|e| is_on(e, shelf)).count() as u32;
        let shelves = shelves.into_iter().map(|(shelf, title)| {
            let is_locked = matches!(&shelf, LibraryShelf::Category { name } if rule(name) == CategoryRule::Locked);
            ShelfCount { count: count(&shelf), shelf, title, is_locked }
        }).collect();

        let mut shown: Vec<_> = entries.iter().filter(|e| is_on(e, &shelf)).collect();
        search(&mut shown, &text);
        sort(&mut shown, options.library_sort, options.library_reversed);
        let groups = facts.groups(&shown, options.library_grouping, &categories, tracking.as_ref().map_or(&[], |t| &t.statuses));
        let counted: Vec<_> = entries.iter().filter(|e| !self.is_apart(&apart, &tracker, e)).cloned().collect();
        Ok(LibraryView {
            groups: if groups.len() > 1 { groups } else { vec![] },
            shown: shown.into_iter().map(|e| e.item.id.clone()).collect(),
            shelves,
            filters,
            statistics: statistics(&counted, entries.len() < total),
        })
    }

    /// What a `libraryRail` shows, each with a line about its progress.
    pub fn library_rail(&self, tracker: String, kind: LibraryRailKind) -> Result<Vec<SeriesItem>> {
        let (mut entries, apart) = (self.library(tracker.clone())?, self.apart()?);
        entries.retain(|e| !self.is_apart(&apart, &tracker, e));
        let date = |e: &LibraryEntry| match kind {
            LibraryRailKind::NewChapters => e.item.updated_at.clone(),
            LibraryRailKind::History => e.read_at.clone(),
        };
        entries.retain(|e| match kind {
            LibraryRailKind::NewChapters => e.tracking.status.is_active() && e.unread.is_some_and(|n| n > 0),
            LibraryRailKind::History => e.read_at.is_some(),
        });
        entries.sort_by_key(|e| std::cmp::Reverse((date(e), e.item.id.clone())));
        Ok(entries.into_iter().take(30).map(|e| {
            let subtitle = match kind {
                LibraryRailKind::NewChapters => Some(t::library::with_new(e.item.chapter.as_deref().unwrap_or_default(), e.unread.unwrap_or_default().into())),
                LibraryRailKind::History => e.tracking.chapter.map(|c| t::library::chapter_short(c)),
            };
            SeriesItem { subtitle, ..e.item }
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::options::LibraryGrouping;
    use super::*;

    
    use crate::tests::Fixture;
    use serde_json::json;

    fn item(value: serde_json::Value) -> SeriesItem {
        serde_json::from_value(value).unwrap()
    }
    fn tracked(status: TrackingStatus, chapter: Option<&str>, score: Option<f64>) -> Option<Tracking> {
        Some(Tracking { status, chapter: chapter.map(str::to_owned), volume: None, score })
    }

    #[test]
    fn library() {
        use TrackingStatus::*;
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let add = |value, tracking| core.set_tracking(t(), item(value), tracking).unwrap();
        add(json!({ "id": "a", "title": "Café 10", "chapter": "12", "otherTitles": ["Kohi Ten"], "facets": { "Type": "Manga" }, "updatedAt": "2026-02-01" }), tracked(Reading, Some("9.5"), Some(8.0)));
        add(json!({ "id": "b", "title": "Cafe 9", "chapter": "5", "facets": { "Type": "Other" }, "updatedAt": "2026-03-01" }), tracked(Reading, Some("5"), None));
        add(json!({ "id": "c", "title": "Zoo", "chapter": "3", "facets": { "Type": "Other" } }), tracked(Planned, None, Some(6.0)));
        core.add_category(t(), "Best".into()).unwrap();
        core.categorize(t(), "Best".into(), vec!["a".into(), "c".into()], true).unwrap();
        core.set_app_options(crate::AppOptions { library_sort: LibrarySort::Title, ..core.app_options().unwrap() }).unwrap();

        let filter = |id: &str, include: &[&str], exclude: &[&str]| {
            let all = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
            HashMap::from([(id.to_owned(), FilterValue::MultiSelect { include: all(include), exclude: all(exclude) })])
        };
        let view = |shelf, text: &str, filter| core.library_view(t(), shelf, text.into(), filter).unwrap();
        let all = view(LibraryShelf::All, "", HashMap::new());
        assert_eq!(all.shown, ["b", "a", "c"]);
        assert_eq!(all.shelves.iter().map(|s| (s.title.as_str(), s.count)).collect::<Vec<_>>(), [("All", 3), ("Best", 2)]);
        let s = &all.statistics;
        assert_eq!((s.series, s.chapters_read, s.unread, s.average_score, s.scored, s.is_partial), (3, 14, 3, Some(7.0), 2, false));
        assert_eq!(s.breakdowns[1].counts[0], BreakdownCount { name: "Other".into(), count: 2 });
        let Filter::MultiSelect { options, .. } = &all.filters[2] else { panic!() };
        assert_eq!(options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["Manga", "Other"], "Other is last, however many there are");

        assert_eq!(view(LibraryShelf::All, "CAFE", HashMap::new()).shown, ["b", "a"]);
        assert_eq!(view(LibraryShelf::All, "kohi", HashMap::new()).shown, ["a"]);
        for (text, found) in [("ten kohi", "a"), ("10 cafe", "a"), ("manga", "a"), ("cafe -10", "b"), ("caef", "ba"), ("zooo", "c"), ("caught", ""), ("zo", "c")] {
            assert_eq!(view(LibraryShelf::All, text, HashMap::new()).shown.concat(), found, "{text}");
        }
        core.set_app_options(crate::AppOptions {
            library_grouping: LibraryGrouping::Category,
            library_views: HashMap::from([(t(), vec![crate::LibraryFilterView { name: "Scored".into(), filters: filter("more", &["score"], &[]) }])]),
            ..core.app_options().unwrap()
        }).unwrap();
        let divided = view(LibraryShelf::All, "", HashMap::new());
        assert_eq!(divided.groups.iter().map(|g| (g.title.as_str(), g.series.concat())).collect::<Vec<_>>(), [("Best", "ac".to_owned()), ("No Category", "b".to_owned())]);
        assert_eq!(divided.shelves[2], ShelfCount { shelf: LibraryShelf::Filtered { name: "Scored".into() }, title: "Scored".into(), count: 2, is_locked: false });
        assert_eq!(view(LibraryShelf::Filtered { name: "Scored".into() }, "", HashMap::new()).shown, ["a", "c"]);
        assert_eq!(view(LibraryShelf::All, "", filter("category", &["Deleted"], &[])).shown.len(), 3, "what no longer exists doesn't filter");
        assert_eq!(view(LibraryShelf::Category { name: "Best".into() }, "", HashMap::new()).shown, ["a", "c"]);
        assert_eq!(view(LibraryShelf::Status { status: Planned }, "", HashMap::new()).shown, ["c"]);
        assert_eq!(view(LibraryShelf::All, "", filter("progress", &["new"], &[])).shown, ["a", "c"]);
        assert_eq!(view(LibraryShelf::All, "", filter("facet Type", &[], &["Other"])).shown, ["a"]);
        assert!(view(LibraryShelf::All, "", filter("more", &["score", "source"], &[])).shown.is_empty());

        let rail = core.library_rail(t(), LibraryRailKind::NewChapters).unwrap();
        assert_eq!(rail.iter().map(|i| (i.id.as_str(), i.subtitle.as_deref())).collect::<Vec<_>>(), [("a", Some("Ch. 12 · 3 new"))]);
    }
}
