//! Choosing filters, for searches and the library alike.

use std::collections::HashMap;

use crate::model::{Filter, FilterValue};
use crate::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FilterMark {
    Off,
    Include,
    Exclude,
}

fn lists(value: Option<FilterValue>) -> (Vec<String>, Vec<String>) {
    match value {
        Some(FilterValue::MultiSelect { include, exclude }) => (include, exclude),
        _ => (vec![], vec![]),
    }
}

/// How an option of a filter with several choices is marked.
#[uniffi::export]
pub fn filter_mark(value: Option<FilterValue>, option: &str) -> FilterMark {
    let (include, exclude) = lists(value);
    let has = |list: &[String]| list.iter().any(|o| o == option);
    if has(&include) { FilterMark::Include } else if has(&exclude) { FilterMark::Exclude } else { FilterMark::Off }
}

/// After a tap on an option: off, then included, then excluded where the tracker allows it. Nothing once no option is chosen, so that unused filters
/// aren't sent.
#[uniffi::export]
pub fn mark_filter(value: Option<FilterValue>, option: String, can_exclude: bool) -> Option<FilterValue> {
    let mark = filter_mark(value.clone(), &option);
    let (mut include, mut exclude) = lists(value);
    include.retain(|o| *o != option);
    exclude.retain(|o| *o != option);
    match mark {
        FilterMark::Off => include.push(option),
        FilterMark::Include if can_exclude => exclude.push(option),
        _ => {}
    }
    (!include.is_empty() || !exclude.is_empty()).then_some(FilterValue::MultiSelect { include, exclude })
}

/// How much is chosen, in words.
#[uniffi::export]
pub fn filter_summary(value: Option<FilterValue>) -> String {
    let (include, exclude) = lists(value);
    let parts: Vec<_> = [
        (!include.is_empty()).then(|| t::filters::included(include.len() as u64)),
        (!exclude.is_empty()).then(|| t::filters::excluded(exclude.len() as u64)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() { t::filters::ANY.get().into() } else { parts.join(", ") }
}

/// One thing that is chosen, to show above the results and take away again.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct ChosenFilter {
    pub filter: String,
    /// Of a filter with several choices. Without it, the filter has only this one.
    pub option: Option<String>,
    pub text: String,
}

/// All that is chosen. A first filter with one choice isn't among them: it is normally the sort order, and stands apart.
#[uniffi::export]
pub fn chosen_filters(available: Vec<Filter>, values: HashMap<String, FilterValue>) -> Vec<ChosenFilter> {
    let skipped = usize::from(matches!(available.first(), Some(Filter::Select { .. })));
    available.iter().skip(skipped).flat_map(|filter| chosen(filter, &values)).collect()
}

fn chosen(filter: &Filter, values: &HashMap<String, FilterValue>) -> Vec<ChosenFilter> {
    let (Filter::Text { id, title } | Filter::Select { id, title, .. } | Filter::MultiSelect { id, title, .. } | Filter::Toggle { id, title } | Filter::Range { id, title, .. }) = filter else { return vec![] };
    let one = |text: String| vec![ChosenFilter { filter: id.clone(), option: None, text }];
    match (filter, values.get(id)) {
        (Filter::Select { options, .. }, Some(FilterValue::Select { value })) => one(options.iter().find(|o| o.id == *value).map_or(value, |o| &o.title).clone()),
        (Filter::MultiSelect { options, .. }, Some(FilterValue::MultiSelect { include, exclude })) => {
            let name = |id: &String| options.iter().find(|o| o.id == *id).map_or(id, |o| &o.title).clone();
            let mark = |option: &String, text| ChosenFilter { filter: id.clone(), option: Some(option.clone()), text };
            include.iter().map(|o| mark(o, name(o))).chain(exclude.iter().map(|o| mark(o, t::filters::not(name(o))))).collect()
        }
        (Filter::Toggle { .. }, Some(FilterValue::Toggle { value: true })) => one(title.clone()),
        (Filter::Text { .. }, Some(FilterValue::Text { value })) => one(format!("{title}: {value}")),
        (Filter::Range { .. }, Some(FilterValue::Range { min, max })) => match (min, max) {
            (Some(min), Some(max)) => one(format!("{title} {min}–{max}")),
            (Some(min), None) => one(format!("{title} ≥ {min}")),
            (None, Some(max)) => one(format!("{title} ≤ {max}")),
            (None, None) => vec![],
        },
        _ => vec![],
    }
}

/// What stays chosen after the reader took one away.
#[uniffi::export]
pub fn without_filter(values: HashMap<String, FilterValue>, chosen: ChosenFilter) -> HashMap<String, FilterValue> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FilterOption;

    #[test]
    fn what_is_chosen_can_be_taken_away() {
        let option = |id: &str, title: &str| FilterOption { id: id.into(), title: title.into(), group: None };
        let sort = Filter::Select { id: "sort".into(), title: "Sort".into(), options: vec![option("new", "New")] };
        let genres = Filter::MultiSelect { id: "genres".into(), title: "Genres".into(), options: vec![option("1", "Action"), option("2", "Drama")], can_exclude: true };
        let year = Filter::Range { id: "year".into(), title: "Year".into(), min: 1900.0, max: 2030.0, step: 1.0 };
        let values: HashMap<_, _> = [
            ("sort".into(), FilterValue::Select { value: "new".into() }),
            ("genres".into(), FilterValue::MultiSelect { include: vec!["1".into()], exclude: vec!["2".into()] }),
            ("year".into(), FilterValue::Range { min: Some(1999.0), max: None }),
        ]
        .into();
        let all = chosen_filters(vec![sort, genres, year], values.clone());
        assert_eq!(all.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Action", &t::filters::not("Drama"), "Year ≥ 1999"]);
        let left = without_filter(without_filter(values, all[0].clone()), all[2].clone());
        assert_eq!(left["genres"], FilterValue::MultiSelect { include: vec![], exclude: vec!["2".into()] });
        assert!(!left.contains_key("year"));
    }

    #[test]
    fn taps_go_round() {
        let tap = |value, can_exclude| mark_filter(value, "a".into(), can_exclude);
        let once = tap(None, true);
        assert_eq!(filter_mark(once.clone(), "a"), FilterMark::Include);
        assert_eq!(tap(once.clone(), false), None);
        let twice = tap(once, true);
        assert_eq!(filter_mark(twice.clone(), "a"), FilterMark::Exclude);
        assert_eq!(tap(twice, true), None);
    }
}
