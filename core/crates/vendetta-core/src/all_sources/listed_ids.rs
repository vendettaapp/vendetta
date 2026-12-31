//! The built-in tracker lists series of all trackers and shows their pages. In such a page every id gets the tracker in front
//! (see `listed_id`), so that the apps can open it like any other.

use crate::all_sources::{BUILT_IN, listed_id};
use crate::model::*;
use crate::{CachedPage, CachedSection, CachedSeries};

pub(crate) trait ListedIds {
    /// Replaces the ids of `tracker` with those that the built-in tracker uses.
    fn replace_ids(&mut self, tracker: &str);
}

/// The response of `tracker` with listed ids, if the page belongs to the built-in tracker.
pub(crate) fn with_listed_ids<T: ListedIds>(requested_tracker: &str, tracker: &str, mut value: T) -> T {
    if requested_tracker == BUILT_IN && tracker != BUILT_IN {
        value.replace_ids(tracker);
    }
    value
}

impl<T: ListedIds> ListedIds for Vec<T> {
    fn replace_ids(&mut self, tracker: &str) {
        self.iter_mut().for_each(|t| t.replace_ids(tracker));
    }
}
impl<T: ListedIds> ListedIds for Option<T> {
    fn replace_ids(&mut self, tracker: &str) {
        self.iter_mut().for_each(|t| t.replace_ids(tracker));
    }
}
impl ListedIds for SeriesItem {
    fn replace_ids(&mut self, tracker: &str) {
        self.id = listed_id(tracker, &self.id);
        self.by.replace_ids(tracker);
    }
}
impl ListedIds for Action {
    fn replace_ids(&mut self, tracker: &str) {
        match self {
            Self::OpenSeries { id } => *id = listed_id(tracker, id),
            Self::OpenPage { page } => page.replace_ids(tracker),
            Self::OpenSearch { filters, .. } => {
                filters.insert("source".into(), FilterValue::Select { value: format!("@{tracker}") });
            }
            Self::OpenUrl { .. } | Self::Share { .. } | Self::AddTracker | Self::OpenSources | Self::OpenMatureContentSetting | Self::ChooseCommentSeries { .. } => {}
        }
    }
}
impl ListedIds for PageRef {
    fn replace_ids(&mut self, tracker: &str) {
        self.id = listed_id(tracker, &self.id);
    }
}
impl ListedIds for Comment {
    fn replace_ids(&mut self, tracker: &str) {
        self.series.replace_ids(tracker);
    }
}
impl ListedIds for MetadataRow {
    fn replace_ids(&mut self, tracker: &str) {
        self.chips.replace_ids(tracker);
    }
}
impl ListedIds for ChipGroup {
    fn replace_ids(&mut self, tracker: &str) {
        self.chips.replace_ids(tracker);
        self.spoilers.replace_ids(tracker);
    }
}
impl ListedIds for Component {
    fn replace_ids(&mut self, tracker: &str) {
        self.series_lists_mut().into_iter().for_each(|items| items.replace_ids(tracker));
        match self {
            Self::Collections(c) => c.items.iter_mut().for_each(|i| i.action.replace_ids(tracker)),
            Self::Links(l) => l.groups.iter_mut().flat_map(|g| &mut g.links).for_each(|l| l.action.replace_ids(tracker)),
            Self::Chips(c) => c.groups.replace_ids(tracker),
            Self::Header(h) => {
                h.facts.replace_ids(tracker);
                h.people.replace_ids(tracker);
                h.titles.replace_ids(tracker);
            }
            Self::People(p) => p.items.iter_mut().for_each(|i| i.action.replace_ids(tracker)),
            Self::Numbers(n) => n.items.iter_mut().for_each(|i| i.action.replace_ids(tracker)),
            Self::Facts(f) => f.rows.replace_ids(tracker),
            Self::Text(t) => {
                t.by.replace_ids(tracker);
                t.button.iter_mut().chain(&mut t.buttons).for_each(|b| b.action.replace_ids(tracker));
            }
            Self::Comments(c) => {
                c.items.replace_ids(tracker);
                c.buttons.iter_mut().for_each(|b| b.action.replace_ids(tracker));
            }
            Self::Buttons(b) => b.buttons.iter_mut().for_each(|b| b.action.replace_ids(tracker)),
            Self::Chapters(c) => c.series = listed_id(tracker, &c.series),
            _ => {}
        }
    }
}
impl ListedIds for Chip {
    fn replace_ids(&mut self, tracker: &str) {
        self.action.replace_ids(tracker);
    }
}
impl ListedIds for Page {
    fn replace_ids(&mut self, tracker: &str) {
        for s in &mut self.sections {
            s.component.replace_ids(tracker);
            s.see_all.replace_ids(tracker);
        }
    }
}
impl ListedIds for SeriesPage {
    fn replace_ids(&mut self, tracker: &str) {
        self.page.replace_ids(tracker);
        // The apps load these sections later and only pass the id of the section, which has to name the tracker.
        for s in self.page.sections.iter_mut().filter(|s| s.component.is_none()) {
            s.id = listed_id(tracker, &s.id);
        }
        self.info.id = listed_id(tracker, &self.info.id);
    }
}
macro_rules! impl_listed_ids {
    ($($type:ident . $($field:ident)|+),+) => {$(
        impl ListedIds for $type {
            fn replace_ids(&mut self, tracker: &str) {
                $(self.$field.replace_ids(tracker);)+
            }
        }
    )+};
}
impl_listed_ids!(SectionContent.component|hidden, SearchResults.items|hidden, CachedPage.value, CachedSection.value, CachedSeries.value);
