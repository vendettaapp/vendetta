//! The state of filters, for searches and for the library.

use std::collections::HashMap;

use crate::all_sources::single_source;
use crate::library::text_search::NameKey;
use crate::model::{Filter, FilterOption, FilterValue};
use crate::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FilterOptionState {
    Off,
    Include,
    Exclude,
}

pub(crate) fn included_and_excluded(value: Option<FilterValue>) -> (Vec<String>, Vec<String>) {
    match value {
        Some(FilterValue::MultiSelect { include, exclude }) => (include, exclude),
        _ => (vec![], vec![]),
    }
}

/// The state of an option in a filter with several choices.
#[uniffi::export]
pub fn filter_option_state(value: Option<FilterValue>, option: &str) -> FilterOptionState {
    let (include, exclude) = included_and_excluded(value);
    let has = |list: &[String]| list.iter().any(|o| o == option);
    if has(&include) { FilterOptionState::Include } else if has(&exclude) { FilterOptionState::Exclude } else { FilterOptionState::Off }
}

/// The value after a tap on an option: off, then included, then excluded if the tracker supports it. `None` if no option is chosen, so that
/// unused filters aren't sent.
#[uniffi::export]
pub fn toggle_filter_option(value: Option<FilterValue>, option: String, can_exclude: bool) -> Option<FilterValue> {
    let state = filter_option_state(value.clone(), &option);
    let (mut include, mut exclude) = included_and_excluded(value);
    include.retain(|o| *o != option);
    exclude.retain(|o| *o != option);
    match state {
        FilterOptionState::Off => include.push(option),
        FilterOptionState::Include if can_exclude => exclude.push(option),
        _ => {}
    }
    (!include.is_empty() || !exclude.is_empty()).then_some(FilterValue::MultiSelect { include, exclude })
}

/// The number of chosen options, as text.
#[uniffi::export]
pub fn filter_summary(value: Option<FilterValue>) -> String {
    let (include, exclude) = included_and_excluded(value);
    let parts: Vec<_> = [
        (!include.is_empty()).then(|| t::filters::included(include.len() as u64)),
        (!exclude.is_empty()).then(|| t::filters::excluded(exclude.len() as u64)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() { t::filters::ANY.get().into() } else { parts.join(", ") }
}

/// A chosen filter, shown above the results, where the user can remove it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct ActiveFilter {
    pub filter: String,
    /// The option of a filter with several choices. `None` for all other filters.
    pub option: Option<String>,
    pub text: String,
}

/// All chosen filters. A single-choice filter in the first place is left out: it is normally the sort order, which is shown apart.
#[uniffi::export]
pub fn active_filters(available: Vec<Filter>, values: HashMap<String, FilterValue>) -> Vec<ActiveFilter> {
    let sort_filters = usize::from(matches!(available.first(), Some(Filter::Select { .. })));
    available.iter().skip(sort_filters).flat_map(|filter| active_filters_of(filter, &values)).collect()
}

pub(super) fn active_filters_of(filter: &Filter, values: &HashMap<String, FilterValue>) -> Vec<ActiveFilter> {
    let (Filter::Text { id, title } | Filter::Select { id, title, .. } | Filter::MultiSelect { id, title, .. } | Filter::Toggle { id, title } | Filter::Range { id, title, .. }) = filter else { return vec![] };
    let single = |text: String| vec![ActiveFilter { filter: id.clone(), option: None, text }];
    match (filter, values.get(id)) {
        (Filter::Select { options, .. }, Some(FilterValue::Select { value })) => single(options.iter().find(|o| o.id == *value).map_or(value, |o| &o.title).clone()),
        (Filter::MultiSelect { options, .. }, Some(FilterValue::MultiSelect { include, exclude })) => {
            let title_of = |id: &String| options.iter().find(|o| o.id == *id).map_or(id, |o| &o.title).clone();
            let option_filter = |option: &String, text| ActiveFilter { filter: id.clone(), option: Some(option.clone()), text };
            include.iter().map(|o| option_filter(o, title_of(o))).chain(exclude.iter().map(|o| option_filter(o, t::filters::not(title_of(o))))).collect()
        }
        (Filter::Toggle { .. }, Some(FilterValue::Toggle { value: true })) => single(title.clone()),
        (Filter::Text { .. }, Some(FilterValue::Text { value })) => single(format!("{title}: {value}")),
        (Filter::Range { .. }, Some(FilterValue::Range { min, max })) => match (min, max) {
            (Some(min), Some(max)) => single(format!("{title} {min}–{max}")),
            (Some(min), None) => single(format!("{title} ≥ {min}")),
            (None, Some(max)) => single(format!("{title} ≤ {max}")),
            (None, None) => vec![],
        },
        _ => vec![],
    }
}

/// What the search field says when only one source is chosen: `leading_filter` is that of the tracker, and `available` are its filters.
/// `None` if there are several sources.
#[uniffi::export]
pub fn search_hint(leading_filter: Option<String>, available: Vec<Filter>, chosen: HashMap<String, FilterValue>) -> Option<String> {
    let id = single_source(&leading_filter?, &chosen)?;
    let options = available.iter().filter_map(|filter| if let Filter::Select { options, .. } | Filter::MultiSelect { options, .. } = filter { Some(options) } else { None });
    // The filters load a moment later than the field.
    let name = options.flatten().find(|o| o.id == id).map(|o| &o.title);
    Some(name.map_or_else(|| t::search::SEARCH.get().to_owned(), t::matching::search))
}

/// What to try when a search finds nothing. `leading_filter` is that of the tracker, and stays when filters are removed.
/// `None` if there is nothing to change, or if the settings hide what was found.
#[uniffi::export]
pub fn no_results_text(leading_filter: Option<String>, chosen: HashMap<String, FilterValue>, query: String, hidden_count: u32) -> Option<String> {
    if hidden_count > 0 {
        None
    } else if chosen.keys().any(|id| Some(id) != leading_filter.as_ref()) {
        Some(t::search::TRY_REMOVING_SOME_FILTERS.get().to_owned())
    } else if !query.trim().is_empty() {
        Some(t::search::CHECK_THE_SPELLING_OR_TRY.get().to_owned())
    } else {
        None
    }
}

/// The values without one of the chosen filters.
#[uniffi::export]
pub fn without_filter(values: HashMap<String, FilterValue>, chosen: ActiveFilter) -> HashMap<String, FilterValue> {
    let mut values = values;
    let value = values.remove(&chosen.filter);
    if let (Some(option), Some(FilterValue::MultiSelect { mut include, mut exclude })) = (chosen.option, value) {
        include.retain(|o| *o != option);
        exclude.retain(|o| *o != option);
        if !include.is_empty() || !exclude.is_empty() {
            values.insert(chosen.filter, FilterValue::MultiSelect { include, exclude });
        }
    }
    values
}

/// The options of the filter for genres, by name.
pub(crate) fn genres(filters: Vec<Filter>) -> Vec<FilterOption> {
    let options = filters.into_iter().find_map(|f| match f {
        Filter::MultiSelect { id, options, .. } if id == "genres" => Some(options),
        _ => None,
    });
    let mut genres = options.unwrap_or_default();
    genres.sort_by_cached_key(|g| NameKey::new(&g.title));
    genres
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_filters_can_be_removed() {
        let option = |id: &str, title: &str| FilterOption { id: id.into(), title: title.into(), group: None };
        let sort = Filter::Select { id: "sort".into(), title: "Sort".into(), options: vec![option("new", "New")] };
        let genres = Filter::MultiSelect { id: "genres".into(), title: "Genres".into(), options: vec![option("2", "drama"), option("1", "Action")], can_exclude: true };
        let year = Filter::Range { id: "year".into(), title: "Year".into(), min: 1900.0, max: 2030.0, step: 1.0 };
        let values: HashMap<_, _> = [
            ("sort".into(), FilterValue::Select { value: "new".into() }),
            ("genres".into(), FilterValue::MultiSelect { include: vec!["1".into()], exclude: vec!["2".into()] }),
            ("year".into(), FilterValue::Range { min: Some(1999.0), max: None }),
        ]
        .into();
        assert_eq!(super::genres(vec![sort.clone(), genres.clone()]), [option("1", "Action"), option("2", "drama")]);
        let active = active_filters(vec![sort, genres, year], values.clone());
        assert_eq!(active.iter().map(|filter| filter.text.as_str()).collect::<Vec<_>>(), ["Action", &t::filters::not("drama"), "Year ≥ 1999"]);
        let remaining = without_filter(without_filter(values, active[0].clone()), active[2].clone());
        assert_eq!(remaining["genres"], FilterValue::MultiSelect { include: vec![], exclude: vec!["2".into()] });
        assert!(!remaining.contains_key("year"));
    }

    #[test]
    fn the_search_field_names_a_single_source() {
        let option = |id: &str, title: &str| FilterOption { id: id.into(), title: title.into(), group: None };
        let options = || vec![option("d:1", "Some Source"), option("d:2", "Other Source"), option("@a", "Some Tracker")];
        let filters = vec![
            Filter::Select { id: "source".into(), title: "Source".into(), options: [vec![option("", "All Sources"), option("pinned", "Pinned Sources")], options()].concat() },
            Filter::MultiSelect { id: "sources".into(), title: "Sources".into(), options: options(), can_exclude: true },
        ];
        let hint = |filters: &[Filter], values: Vec<(&str, FilterValue)>| {
            search_hint(Some("source".into()), filters.to_vec(), values.into_iter().map(|(id, value)| (id.to_owned(), value)).collect())
        };
        let source = |id: &str| ("source", FilterValue::Select { value: id.into() });
        let sources = |include: &[&str], exclude: &[&str]| {
            let ids = |all: &[&str]| all.iter().map(|id| (*id).to_owned()).collect();
            ("sources", FilterValue::MultiSelect { include: ids(include), exclude: ids(exclude) })
        };
        assert_eq!(hint(&filters, vec![source("d:2")]).as_deref(), Some("Search Other Source"));
        assert_eq!(hint(&filters, vec![source("@a")]).as_deref(), Some("Search Some Tracker"));
        assert_eq!(hint(&filters, vec![sources(&["d:1"], &[])]).as_deref(), Some("Search Some Source"));
        assert_eq!(hint(&[], vec![source("d:2")]).as_deref(), Some("Search"), "the name isn't known yet");
        for many in [vec![], vec![source("")], vec![source("pinned")], vec![sources(&["d:1", "d:2"], &[])], vec![sources(&[], &["d:1"])]] {
            assert_eq!(hint(&filters, many.clone()), None, "{many:?}");
        }
        assert_eq!(search_hint(None, filters, HashMap::from([("source".into(), FilterValue::Select { value: "d:1".into() })])), None, "a tracker without sources");
    }

    #[test]
    fn a_search_without_results_only_advises_what_helps() {
        let text = |chosen: &[&str], query: &str, hidden_count| {
            let chosen = chosen.iter().map(|id| ((*id).to_owned(), FilterValue::Select { value: "a".into() })).collect();
            no_results_text(Some("source".into()), chosen, query.into(), hidden_count)
        };
        let (spelling, filters) = (Some("Check the spelling or try another title."), Some("Try removing some filters."));
        assert_eq!(text(&[], "titel", 0).as_deref(), spelling);
        assert_eq!(text(&["source"], "titel", 0).as_deref(), spelling, "the source isn't removed with the filters");
        assert_eq!(text(&["source", "genre"], "titel", 0).as_deref(), filters);
        assert_eq!(text(&["genre"], "", 0).as_deref(), filters);
        assert_eq!(text(&["source"], " ", 0), None, "nothing was typed");
        assert_eq!(text(&["genre"], "title", 3), None, "it was found, but is hidden");
    }

    #[test]
    fn taps_cycle_through_the_states() {
        let tap = |value, can_exclude| toggle_filter_option(value, "a".into(), can_exclude);
        let once = tap(None, true);
        assert_eq!(filter_option_state(once.clone(), "a"), FilterOptionState::Include);
        assert_eq!(tap(once.clone(), false), None);
        let twice = tap(once, true);
        assert_eq!(filter_option_state(twice.clone(), "a"), FilterOptionState::Exclude);
        assert_eq!(tap(twice, true), None);
    }
}
