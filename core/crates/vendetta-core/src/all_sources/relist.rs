//! Shows another tracker's pages inside the built-in one, whose lists have series of all of them. Everything in them that
//! leads somewhere gets an id that says whose it is, so apps need to know nothing about it.

use crate::all_sources::{BUILT_IN, listed_id};
use crate::model::*;
use crate::{CachedPage, CachedSection, CachedSeries};

pub(crate) trait Relist {
    fn relist(&mut self, tracker: &str);
}

/// `value` as `tracker` answered it, for a call that was made to `asked`.
pub(crate) fn relisted<T: Relist>(asked: &str, tracker: &str, mut value: T) -> T {
    if asked == BUILT_IN && tracker != BUILT_IN {
        value.relist(tracker);
    }
    value
}

impl<T: Relist> Relist for Vec<T> {
    fn relist(&mut self, tracker: &str) {
        self.iter_mut().for_each(|t| t.relist(tracker));
    }
}
impl<T: Relist> Relist for Option<T> {
    fn relist(&mut self, tracker: &str) {
        self.iter_mut().for_each(|t| t.relist(tracker));
    }
}
impl Relist for SeriesItem {
    fn relist(&mut self, tracker: &str) {
        self.id = listed_id(tracker, &self.id);
        self.by.relist(tracker);
    }
}
impl Relist for Action {
    fn relist(&mut self, tracker: &str) {
        match self {
            Self::OpenSeries { id } => *id = listed_id(tracker, id),
            Self::OpenPage { page } => page.relist(tracker),
            Self::OpenSearch { filters, .. } => {
                filters.insert("source".into(), FilterValue::Select { value: format!("@{tracker}") });
            }
            Self::OpenUrl { .. } | Self::Share { .. } | Self::AddTracker | Self::OpenSources | Self::ChooseCommentSeries { .. } => {}
        }
    }
}
impl Relist for PageRef {
    fn relist(&mut self, tracker: &str) {
        self.id = listed_id(tracker, &self.id);
    }
}
impl Relist for Comment {
    fn relist(&mut self, tracker: &str) {
        self.series.relist(tracker);
    }
}
impl Relist for MetadataRow {
    fn relist(&mut self, tracker: &str) {
        self.chips.relist(tracker);
    }
}
impl Relist for ChipGroup {
    fn relist(&mut self, tracker: &str) {
        self.chips.relist(tracker);
    }
}
impl Relist for Component {
    fn relist(&mut self, tracker: &str) {
        self.lists_mut().into_iter().for_each(|items| items.relist(tracker));
        match self {
            Self::Collections(c) => c.items.iter_mut().for_each(|i| i.action.relist(tracker)),
            Self::Links(l) => l.groups.iter_mut().flat_map(|g| &mut g.links).for_each(|l| l.action.relist(tracker)),
            Self::Chips(c) => c.groups.relist(tracker),
            Self::Header(h) => {
                h.facts.relist(tracker);
                h.people.relist(tracker);
                h.titles.relist(tracker);
            }
            Self::People(p) => p.items.iter_mut().for_each(|i| i.action.relist(tracker)),
            Self::Numbers(n) => n.items.iter_mut().for_each(|i| i.action.relist(tracker)),
            Self::Facts(f) => f.rows.relist(tracker),
            Self::Text(t) => {
                t.by.relist(tracker);
                t.button.iter_mut().chain(&mut t.buttons).for_each(|b| b.action.relist(tracker));
            }
            Self::Comments(c) => {
                c.items.relist(tracker);
                c.buttons.iter_mut().for_each(|b| b.action.relist(tracker));
            }
            Self::Buttons(b) => b.buttons.iter_mut().for_each(|b| b.action.relist(tracker)),
            Self::Chapters(c) => c.series = listed_id(tracker, &c.series),
            _ => {}
        }
    }
}
impl Relist for Chip {
    fn relist(&mut self, tracker: &str) {
        self.action.relist(tracker);
    }
}
impl Relist for Page {
    fn relist(&mut self, tracker: &str) {
        for s in &mut self.sections {
            s.component.relist(tracker);
            s.see_all.relist(tracker);
        }
    }
}
impl Relist for SeriesPage {
    fn relist(&mut self, tracker: &str) {
        self.page.relist(tracker);
        // They are asked for later, on a page whose id doesn't say whose it is.
        for s in self.page.sections.iter_mut().filter(|s| s.component.is_none()) {
            s.id = listed_id(tracker, &s.id);
        }
        self.info.id = listed_id(tracker, &self.info.id);
    }
}
macro_rules! relist {
    ($($type:ident . $field:ident),+) => {$(
        impl Relist for $type {
            fn relist(&mut self, tracker: &str) {
                self.$field.relist(tracker);
            }
        }
    )+};
}
relist!(SectionContent.component, SearchResults.items, CachedPage.value, CachedSection.value, CachedSeries.value);
