//! What sources have beyond single series: their own lists and filters, and what they say about a series.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{Filter, FilterOption, FilterValue, ReadingDirection};
use crate::sources::SourceLink;
use crate::t;

/// A list of series that a source offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    Popular,
    Latest,
}

/// What a source says about a series.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDetails {
    /// With what the source wants back from now on.
    pub link: SourceLink,
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub status: Option<&'static str>,
    pub url: Option<String>,
    /// Extensions never say, unlike files and servers.
    pub direction: Option<ReadingDirection>,
}

/// Filters as extensions have them: a list where each one is known by its place, and groups hold others.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RawFilter {
    Header { name: String },
    Separator,
    Select { name: String, values: Vec<String>, #[serde(default)] state: usize },
    Text { name: String },
    CheckBox { name: String, #[serde(default)] state: bool },
    TriState { name: String },
    Sort { name: String, values: Vec<String>, #[serde(default)] state: Option<SortState> },
    Group { name: String, filters: Vec<RawFilter> },
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SortState {
    pub index: usize,
    pub ascending: bool,
}

/// What the reader set, for the filter at `path`: its place, and its place in that group.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterChange {
    pub path: Vec<usize>,
    pub state: FilterState,
}
#[derive(Debug, Clone, PartialEq)]
pub enum FilterState {
    Select(usize),
    Text(String),
    CheckBox(bool),
    /// 1 includes, 2 excludes.
    TriState(u8),
    Sort(SortState),
}

/// The names of a group that only has check boxes, or only ones with a third state. Those become one filter.
fn options(filters: &[RawFilter]) -> Option<(Vec<&String>, bool)> {
    let plain: Option<Vec<_>> = filters.iter().map(|f| if let RawFilter::CheckBox { name, .. } = f { Some(name) } else { None }).collect();
    let three: Option<Vec<_>> = filters.iter().map(|f| if let RawFilter::TriState { name } = f { Some(name) } else { None }).collect();
    plain.map(|p| (p, false)).or(three.map(|t| (t, true))).filter(|(names, _)| !names.is_empty())
}

fn option(id: impl ToString, title: impl Into<String>) -> FilterOption {
    FilterOption { id: id.to_string(), title: title.into(), group: None }
}
/// The first option of a `Select` counts as the default.
fn first(mut options: Vec<FilterOption>, default: &str) -> Vec<FilterOption> {
    if let Some(i) = options.iter().position(|o| o.id == default) {
        let it = options.remove(i);
        options.insert(0, it);
    }
    options
}

/// As the app shows them.
pub fn shown(filters: &[RawFilter]) -> Vec<Filter> {
    let mut all = vec![];
    show(filters, "", None, &mut all);
    all
}
fn show(filters: &[RawFilter], before: &str, group: Option<&str>, all: &mut Vec<Filter>) {
    for (place, filter) in filters.iter().enumerate() {
        let id = format!("{before}{place}");
        let named = |name: &String| match (group, name.trim()) {
            (Some(group), "") => group.to_owned(),
            (Some(group), name) => format!("{group}: {name}"),
            (None, name) => name.to_owned(),
        };
        all.push(match filter {
            RawFilter::Separator => continue,
            RawFilter::Header { name } if name.trim().is_empty() => continue,
            RawFilter::Header { name } => Filter::Note { text: name.trim().to_owned() },
            RawFilter::Text { name } => Filter::Text { id, title: named(name) },
            RawFilter::Select { name, values, state } => {
                let options = values.iter().enumerate().map(|(i, v)| option(i, v)).collect();
                Filter::Select { id, title: named(name), options: first(options, &state.to_string()) }
            }
            // A plain switch couldn't say "off" when that isn't the default.
            RawFilter::CheckBox { name, state: true } => Filter::Select { id, title: named(name), options: vec![option("on", t::filters::YES.get()), option("off", t::filters::NO.get())] },
            RawFilter::CheckBox { name, .. } => Filter::Toggle { id, title: named(name) },
            RawFilter::TriState { name } => Filter::Select { id, title: named(name), options: vec![option(0, t::filters::ANY.get()), option(1, t::filters::YES.get()), option(2, t::filters::NO.get())] },
            RawFilter::Sort { name, values, state } => {
                let both = |(i, v): (usize, &String)| [option(format!("{i} down"), format!("{v} ↓")), option(format!("{i} up"), format!("{v} ↑"))];
                let mut options: Vec<_> = values.iter().enumerate().flat_map(both).collect();
                match state {
                    Some(s) => options = first(options, &format!("{} {}", s.index, if s.ascending { "up" } else { "down" })),
                    None => options.insert(0, option("", t::filters::DEFAULT.get())),
                }
                Filter::Select { id, title: named(name), options }
            }
            RawFilter::Group { name, filters } => match options(filters) {
                Some((names, can_exclude)) => {
                    let options = names.into_iter().enumerate().map(|(i, n)| option(i, n)).collect();
                    Filter::MultiSelect { id, title: name.trim().to_owned(), options, can_exclude }
                }
                None => {
                    show(filters, &format!("{id}."), Some(name.trim()), all);
                    continue;
                }
            },
        });
    }
}

/// What to tell the extension. Whatever isn't set keeps the source's default.
pub fn changes(filters: &[RawFilter], values: &HashMap<String, FilterValue>) -> Vec<FilterChange> {
    let mut all = vec![];
    for (id, value) in values {
        let Some(path) = id.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<usize>>>() else { continue };
        let Some(filter) = find(filters, &path) else { continue };
        let mut set = |state| all.push(FilterChange { path: path.clone(), state });
        match (filter, value) {
            (RawFilter::Text { .. }, FilterValue::Text { value }) => set(FilterState::Text(value.clone())),
            (RawFilter::CheckBox { .. }, FilterValue::Toggle { value }) => set(FilterState::CheckBox(*value)),
            (RawFilter::CheckBox { .. }, FilterValue::Select { value }) => set(FilterState::CheckBox(value == "on")),
            (RawFilter::Select { values, .. }, FilterValue::Select { value }) => {
                value.parse().ok().filter(|i| *i < values.len()).into_iter().for_each(|i| set(FilterState::Select(i)));
            }
            (RawFilter::TriState { .. }, FilterValue::Select { value }) => {
                value.parse().ok().filter(|i| *i < 3).into_iter().for_each(|i| set(FilterState::TriState(i)));
            }
            (RawFilter::Sort { values, .. }, FilterValue::Select { value }) => {
                let state = value.split_once(' ').and_then(|(i, way)| Some(SortState { index: i.parse().ok()?, ascending: way == "up" }));
                state.filter(|s| s.index < values.len()).into_iter().for_each(|s| set(FilterState::Sort(s)));
            }
            // Together they are one choice, so those that are on by default go off unless they were picked.
            (RawFilter::Group { filters, .. }, FilterValue::MultiSelect { include, exclude }) => {
                for (i, filter) in filters.iter().enumerate() {
                    let is_in = |list: &[String]| list.contains(&i.to_string());
                    let state = match filter {
                        RawFilter::CheckBox { state, .. } if *state != is_in(include) => FilterState::CheckBox(!state),
                        RawFilter::TriState { .. } if is_in(include) => FilterState::TriState(1),
                        RawFilter::TriState { .. } if is_in(exclude) => FilterState::TriState(2),
                        _ => continue,
                    };
                    all.push(FilterChange { path: path.iter().copied().chain([i]).collect(), state });
                }
            }
            _ => {}
        }
    }
    all.sort_by(|a, b| a.path.cmp(&b.path));
    all
}
fn find<'a>(filters: &'a [RawFilter], path: &[usize]) -> Option<&'a RawFilter> {
    let (first, rest) = path.split_first()?;
    match (filters.get(*first)?, rest) {
        (filter, []) => Some(filter),
        (RawFilter::Group { filters, .. }, rest) => find(filters, rest),
        _ => None,
    }
}

/// The names that Mihon's interface has numbers for.
pub fn status(code: i64) -> Option<&'static str> {
    ["", t::filters::ONGOING.get(), t::filters::COMPLETED.get(), t::filters::LICENSED.get(), t::filters::FINISHED.get(), t::filters::CANCELLED.get(), t::filters::ON_HIATUS.get()].get(usize::try_from(code).ok()?).copied().filter(|s| !s.is_empty())
}

/// "A, B" and "A; B" are two people, and an artist is often the author too.
pub fn people(texts: [Option<String>; 2]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for name in texts.iter().flatten().flat_map(|t| t.split([',', ';'])).map(str::trim).filter(|n| !n.is_empty()) {
        if !all.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            all.push(name.to_owned());
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn filters() -> Vec<RawFilter> {
        serde_json::from_value(json!([
            { "type": "Header", "name": "Ignored with text" },
            { "type": "Separator" },
            { "type": "Select", "name": "Status", "values": ["Any", "Ongoing", "Done"], "state": 1 },
            { "type": "Sort", "name": "Order", "values": ["Views", "Name"], "state": { "index": 1, "ascending": true } },
            { "type": "Group", "name": "Rating", "filters": [{ "type": "CheckBox", "name": "Safe", "state": true }, { "type": "CheckBox", "name": "Other" }] },
            { "type": "Group", "name": "Genres", "filters": [{ "type": "TriState", "name": "Action" }, { "type": "TriState", "name": "Drama" }] },
            { "type": "Group", "name": "Year", "filters": [{ "type": "Text", "name": "From" }, { "type": "CheckBox", "name": "Exact" }] },
        ])).unwrap()
    }

    #[test]
    fn the_source_s_default_comes_first() {
        let shown = shown(&filters());
        let titles: Vec<_> = shown.iter().map(|f| match f {
            Filter::Note { text } => text.clone(),
            Filter::Select { id, title, options } => format!("{id} {title}: {}", options[0].title),
            Filter::MultiSelect { id, title, can_exclude, .. } => format!("{id} {title} {can_exclude}"),
            Filter::Text { id, title } | Filter::Toggle { id, title } | Filter::Range { id, title, .. } => format!("{id} {title}"),
        }).collect();
        assert_eq!(titles, ["Ignored with text", "2 Status: Ongoing", "3 Order: Name ↑", "4 Rating false", "5 Genres true", "6.0 Year: From", "6.1 Year: Exact"]);
    }

    #[test]
    fn only_what_the_reader_set_changes() {
        let set = |values: serde_json::Value| changes(&filters(), &serde_json::from_value(values).unwrap()).into_iter().map(|c| (c.path, c.state)).collect::<Vec<_>>();
        assert!(set(json!({})).is_empty());
        assert_eq!(set(json!({ "4": { "type": "multiSelect", "include": ["1"] } })), [(vec![4, 0], FilterState::CheckBox(false)), (vec![4, 1], FilterState::CheckBox(true))]);
        assert_eq!(
            set(json!({
                "3": { "type": "select", "value": "0 down" }, "5": { "type": "multiSelect", "include": ["0"], "exclude": ["1"] },
                "6.0": { "type": "text", "value": "2020" }, "2": { "type": "select", "value": "9" }, "source": { "type": "select", "value": "x" },
            })),
            [
                (vec![3], FilterState::Sort(SortState { index: 0, ascending: false })),
                (vec![5, 0], FilterState::TriState(1)),
                (vec![5, 1], FilterState::TriState(2)),
                (vec![6, 0], FilterState::Text("2020".into())),
            ]
        );
    }
}
