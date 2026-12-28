//! Similar series that other trackers list, on the pages of the built-in tracker. Only there can a list have series of several trackers.

use std::collections::HashMap;

use super::recommendations::{Origin, SUGGESTED, confidences, normalized_titles, with_note};
use crate::all_sources::{BUILT_IN, empty_section};
use crate::model::*;
use crate::series::chapters::add_tab;
use crate::t;
use crate::{Result, Vendetta};

/// The id of the section, before the id of the series.
const SECTION: &str = "app.similar ";
const MAX_SERIES: usize = 30;

/// The series that a section of similar series belongs to.
pub(super) fn similar_target(section: &str) -> Option<&str> {
    section.strip_prefix(SECTION)
}

/// Joins the lists of several trackers, named by the tracker. Series that several of them name come first.
fn join_lists(lists: Vec<(String, Vec<SeriesItem>)>, excluded: &[String]) -> Vec<SeriesItem> {
    struct Candidate {
        item: SeriesItem,
        points: f64,
        trackers: Vec<String>,
    }
    let mut candidates: Vec<Candidate> = vec![];
    let mut index_by_title: HashMap<String, usize> = HashMap::new();
    for (tracker, items) in lists {
        for (item, confidence) in items.iter().zip(confidences(&items)) {
            let index = normalized_titles(item).find_map(|title| index_by_title.get(&title).copied()).unwrap_or_else(|| {
                candidates.push(Candidate { item: item.clone(), points: 0.0, trackers: vec![] });
                candidates.len() - 1
            });
            index_by_title.extend(normalized_titles(item).map(|title| (title, index)));
            if !candidates[index].trackers.contains(&tracker) {
                candidates[index].trackers.push(tracker.clone());
                candidates[index].points += confidence;
            }
        }
    }
    candidates.retain(|c| !normalized_titles(&c.item).any(|title| excluded.contains(&title)));
    candidates.sort_by(|a, b| b.trackers.len().cmp(&a.trackers.len()).then(b.points.total_cmp(&a.points)));
    candidates.into_iter().take(MAX_SERIES).map(|c| with_note(c.item, c.trackers.join(" · "))).collect()
}

impl Vendetta {
    /// The series on the other trackers that it is linked to.
    fn linked_origins(&self, series: &str) -> Result<Vec<Origin>> {
        let (owner, id) = self.resolve_series(BUILT_IN.to_owned(), series.to_owned());
        let trackers = self.trackers()?;
        let linked = self.store.linked_series(&owner, &id)?.into_iter().filter(|t| t.tracker != BUILT_IN);
        Ok(linked.filter_map(|t| {
            let name = trackers.iter().find(|tracker| tracker.id == t.tracker)?.name.clone();
            Some(Origin { listed_series: vec![], title: name, weight: 1.0, series: t.item.id, tracker: t.tracker })
        }).collect())
    }

    /// Adds the section with similar series to a page of the built-in tracker if the series is linked to other trackers.
    pub(super) fn with_similar_section(&self, requested_tracker: &str, series: &str, mut page: SeriesPage) -> Result<SeriesPage> {
        if requested_tracker == BUILT_IN && !self.linked_origins(series)?.is_empty() {
            let has_tab = page.page.tabs.iter().any(|tab| tab.id == "similar");
            let tab = if has_tab { "similar".to_owned() } else { add_tab(&mut page.page, None, "similar", t::series_page::SIMILAR.get()) };
            page.page.sections.push(Section {
                title: Some(t::series_page::SIMILAR_ON_OTHERS.get().into()),
                placeholder: Some(Component::series(SeriesLayout::Rail, vec![])),
                tab: Some(tab),
                ..empty_section(&format!("{SECTION}{series}"))
            });
        }
        Ok(page)
    }

    pub(super) async fn fetch_similar(&self, series: &str) -> Result<SectionContent> {
        let origins = self.linked_origins(series)?;
        self.fetch_parts(origins.iter().map(|o| (o.tracker.clone(), o.series.clone())).collect(), SUGGESTED).await?;
        self.similar(series, &origins).map(|(content, _)| content)
    }
    /// `None` until all of the trackers were asked.
    pub(super) fn cached_similar(&self, series: &str) -> Option<SectionContent> {
        let origins = self.linked_origins(series).ok()?;
        self.similar(series, &origins).ok().filter(|(_, is_complete)| *is_complete).map(|(content, _)| content)
    }
    /// The joined lists from what is cached, and whether every tracker's is.
    fn similar(&self, series: &str, origins: &[Origin]) -> Result<(SectionContent, bool)> {
        let (owner, id) = self.resolve_series(BUILT_IN.to_owned(), series.to_owned());
        // Neither the series itself nor what its own tracker lists above.
        let itself = self.store.stored_item(&owner, &id)?.into_iter().flat_map(|item| normalized_titles(&item).collect::<Vec<_>>());
        let mut excluded: Vec<_> = itself.chain(origins.iter().map(|o| format!("#@{}/{}", o.tracker, o.series))).collect();
        if owner != BUILT_IN {
            let origin = Origin { tracker: owner, series: id, title: String::new(), weight: 1.0, listed_series: vec![] };
            excluded.extend(self.cached_part(BUILT_IN, &origin, SUGGESTED)?.iter().flatten().flat_map(|item| normalized_titles(item).collect::<Vec<_>>()));
        }
        let (mut lists, mut is_complete) = (vec![], true);
        for origin in origins {
            match self.cached_part(BUILT_IN, origin, SUGGESTED)? {
                Some(items) => lists.push((origin.title.clone(), items)),
                None => is_complete = false,
            }
        }
        Ok((SectionContent::new(Component::series(SeriesLayout::Rail, join_lists(lists, &excluded)), None), is_complete))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_that_several_trackers_name_come_first() {
        let item = |id: &str, title: &str| SeriesItem { id: id.into(), title: title.into(), ..Default::default() };
        let one = vec![item("1", "First"), item("2", "The Shared One"), item("3", "Hidden")];
        let two = vec![item("a", "Another"), item("b", "the shared one!")];
        let joined = join_lists(vec![("One".into(), one), ("Two".into(), two)], &["hidden".to_owned()]);
        let texts: Vec<_> = joined.iter().map(|i| (i.id.as_str(), i.note.as_deref().unwrap())).collect();
        assert_eq!(texts, [("2", "One · Two"), ("1", "One"), ("a", "Two")]);
    }
}
