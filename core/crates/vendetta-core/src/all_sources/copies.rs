//! The search in all sources lists a series once, with the sources that have it.

use std::collections::{HashMap, HashSet};

use crate::model::{SearchResults, SeriesItem};
use crate::sources::chapter_matching::comparison_key;
use crate::t;
use crate::{Result, Vendetta};
use super::{BUILT_IN, parse_series_id};

/// The results as each source gave them.
fn separated(results: &mut SearchResults) -> Vec<SeriesItem> {
    let mut copies = std::mem::take(&mut results.copies);
    std::mem::take(&mut results.items).into_iter().flat_map(|item| copies.remove(&item.id).unwrap_or_else(|| vec![item])).collect()
}

/// Groups the results with the same title. A source that lists a title twice has two different series, so a group has at most one result of
/// each source.
fn group_by_title(items: Vec<SeriesItem>) -> Vec<Vec<SeriesItem>> {
    let source = |item: &SeriesItem| parse_series_id(&item.id).map(|(backend, source, _)| (backend, source.to_owned()));
    let mut groups: Vec<Vec<SeriesItem>> = vec![];
    let mut groups_by_title: HashMap<String, Vec<usize>> = HashMap::new();
    let mut seen = HashSet::new();
    for item in items.into_iter().filter(|i| seen.insert(i.id.clone())) {
        let title = comparison_key(&item.title);
        if title.is_empty() {
            groups.push(vec![item]);
            continue;
        }
        let same_title = groups_by_title.entry(title).or_default();
        match same_title.iter().copied().find(|&g| groups[g].iter().all(|copy| source(copy) != source(&item))) {
            Some(group) => groups[group].push(item),
            None => {
                same_title.push(groups.len());
                groups.push(vec![item]);
            }
        }
    }
    groups
}

impl Vendetta {
    /// Joins the results with the same title to one item, and adds those of the next batch to the items that are already shown. The item is
    /// the copy in the library if there is one, and otherwise the first.
    pub(crate) fn join_copies(&self, mut shown: SearchResults, mut next: SearchResults) -> Result<SearchResults> {
        let all = separated(&mut shown).into_iter().chain(separated(&mut next)).collect();
        let library: HashSet<_> = self.store.cached_library(BUILT_IN)?.entries.iter().map(|e| e.item.id.clone()).collect();
        let mut results = SearchResults { items: vec![], copies: HashMap::new(), ..next };
        for copies in group_by_title(all) {
            let shown = copies.iter().find(|c| library.contains(&c.id)).unwrap_or(&copies[0]);
            let mut item = shown.clone();
            if copies.len() > 1 {
                let names: Vec<_> = copies.iter().filter_map(|c| c.subtitle.as_deref()).collect();
                item.subtitle = Some(t::everything::in_sources(copies.len() as u64, names.join(", ")));
                results.copies.insert(item.id.clone(), copies);
            }
            results.items.push(item);
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, title: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: title.into(), ..Default::default() }
    }
    fn ids(items: &[(&str, &str)]) -> Vec<Vec<String>> {
        let groups = group_by_title(items.iter().map(|(id, title)| item(id, title)).collect());
        groups.into_iter().map(|g| g.into_iter().map(|i| i.id).collect()).collect()
    }

    #[test]
    fn titles_are_compared_without_punctuation() {
        assert_eq!(ids(&[("d:1:/a", "Paper Boats!"), ("d:2:/b", "Night"), ("d:2:/a", "paper-boats")]), [vec!["d:1:/a", "d:2:/a"], vec!["d:2:/b"]]);
        assert_eq!(ids(&[("d:1:/a", "?!"), ("d:2:/a", "…")]).len(), 2, "titles without letters say nothing");
    }

    #[test]
    fn series_of_one_source_are_never_joined() {
        let twice = [("d:1:/a", "A"), ("d:1:/b", "A"), ("d:2:/a", "A"), ("d:2:/b", "A"), ("d:1:/a", "A")];
        assert_eq!(ids(&twice), [vec!["d:1:/a", "d:2:/a"], vec!["d:1:/b", "d:2:/b"]]);
    }
}
