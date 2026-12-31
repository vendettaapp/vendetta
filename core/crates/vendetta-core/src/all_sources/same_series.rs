//! Recognizes a series that several trackers have, each under its own id.

use std::collections::{HashMap, HashSet};

use crate::all_sources::BUILT_IN;
use crate::model::SeriesItem;
use crate::sources::chapter_matching::comparison_key;

/// Everything that a library entry is recognized by.
pub(crate) struct SeriesKeys {
    /// The ids of its series at sources.
    links: Vec<String>,
    /// The number that all trackers' entries of a joined series share.
    number: Option<i64>,
    title: String,
    other_titles: Vec<String>,
}
impl SeriesKeys {
    pub fn new(tracker: &str, item: &SeriesItem, mut links: Vec<String>, number: Option<i64>) -> Self {
        // A series that is only in the library on this device has the id of its source.
        if tracker == BUILT_IN {
            links.push(item.id.clone());
        }
        Self {
            links,
            number,
            title: Some(comparison_key(&item.title)).filter(|key| !key.is_empty()).unwrap_or_else(|| item.id.clone()),
            // An alternative title only matches the main title of another entry, and short ones are too common to match.
            other_titles: item.other_titles.iter().map(|title| comparison_key(title)).filter(|key| key.chars().count() > 3).collect(),
        }
    }
}

/// The index of each series in a list, by its keys.
#[derive(Default)]
pub(crate) struct SeriesIndex {
    by_link: HashMap<String, usize>,
    by_number: HashMap<i64, usize>,
    by_title: HashMap<String, usize>,
    by_other_title: HashMap<String, usize>,
}
impl SeriesIndex {
    pub fn find(&self, keys: &SeriesKeys) -> Option<usize> {
        keys.links.iter().find_map(|link| self.by_link.get(link))
            .or_else(|| self.by_number.get(&keys.number?))
            .or_else(|| self.by_title.get(&keys.title))
            .or_else(|| self.by_other_title.get(&keys.title))
            .or_else(|| keys.other_titles.iter().find_map(|other| self.by_title.get(other)))
            .copied()
    }
    pub fn add(&mut self, index: usize, keys: SeriesKeys) {
        keys.links.into_iter().for_each(|link| { self.by_link.entry(link).or_insert(index); });
        keys.number.into_iter().for_each(|number| { self.by_number.entry(number).or_insert(index); });
        self.by_title.entry(keys.title).or_insert(index);
        keys.other_titles.into_iter().for_each(|other| { self.by_other_title.entry(other).or_insert(index); });
    }
}

/// How many series the merged library of these trackers lists. The entries of one tracker are different series.
pub(crate) fn count_series(libraries: impl IntoIterator<Item = Vec<SeriesKeys>>) -> u32 {
    let (mut known, mut count) = (SeriesIndex::default(), 0);
    for library in libraries {
        let mut taken = HashSet::new();
        let added: Vec<_> = library.into_iter().map(|keys| {
            let index = known.find(&keys).filter(|index| taken.insert(*index)).unwrap_or_else(|| {
                count += 1;
                count - 1
            });
            (index, keys)
        }).collect();
        added.into_iter().for_each(|(index, keys)| known.add(index, keys));
    }
    count as u32
}
