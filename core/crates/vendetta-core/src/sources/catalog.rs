//! The lists, filters and series details of a source.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::library::text_search::NameKey;
use crate::model::{Filter, FilterOption, FilterValue, ReadingDirection};
use crate::sources::SourceLink;
use crate::t;

/// A list of series that a source offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceListing {
    Popular,
    Latest,
}

/// The details that a source has about a series.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDetails {
    /// The link with the current title, cover and `detail`.
    pub link: SourceLink,
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub status: Option<&'static str>,
    pub url: Option<String>,
    /// Name and url of the series on other websites.
    pub links: Vec<(String, String)>,
    /// Only files and servers provide this, extensions never do.
    pub direction: Option<ReadingDirection>,
}

/// A filter as extensions define it. Extensions identify filters by their index in the list, and groups contain a list of their own.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SourceFilter {
    Header { name: String },
    Separator,
    Select { name: String, values: Vec<String>, #[serde(default)] state: usize },
    Text { name: String },
    CheckBox { name: String, #[serde(default)] state: bool },
    TriState { name: String },
    Sort { name: String, values: Vec<String>, #[serde(default)] state: Option<SortState> },
    Group { name: String, filters: Vec<SourceFilter> },
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SortState {
    pub index: usize,
    pub ascending: bool,
}

/// A value that the user has set. `path` has the index of the filter, followed by its index within the group if it is in one.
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

/// The names in a group that only has check boxes or only tri-state filters, and whether they are tri-state. Such a group is shown as one
/// filter.
fn group_options(filters: &[SourceFilter]) -> Option<(Vec<&String>, bool)> {
    let check_boxes: Option<Vec<_>> = filters.iter().map(|f| if let SourceFilter::CheckBox { name, .. } = f { Some(name) } else { None }).collect();
    let tri_states: Option<Vec<_>> = filters.iter().map(|f| if let SourceFilter::TriState { name } = f { Some(name) } else { None }).collect();
    check_boxes.map(|p| (p, false)).or(tri_states.map(|t| (t, true))).filter(|(names, _)| !names.is_empty())
}

fn option(id: impl ToString, title: impl Into<String>) -> FilterOption {
    FilterOption { id: id.to_string(), title: title.into(), group: None }
}
/// The first option of a `Select` counts as the default.
fn move_default_first(mut options: Vec<FilterOption>, default: &str) -> Vec<FilterOption> {
    if let Some(i) = options.iter().position(|o| o.id == default) {
        let option = options.remove(i);
        options.insert(0, option);
    }
    options
}

/// The filters as the app shows them.
pub fn to_app_filters(filters: &[SourceFilter]) -> Vec<Filter> {
    let mut shown = vec![];
    append_filters(filters, "", None, &mut shown);
    shown
}
/// Numbers repeated names, so that each can serve as an id. Names are more stable than indices, which change when a source adds filters.
fn unique_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    names.map(|name| {
        let count = counts.entry(name.trim()).or_default();
        *count += 1;
        if *count == 1 { name.trim().to_owned() } else { format!("{} #{count}", name.trim()) }
    }).collect()
}
/// The ids of the filters, made of their names. They start with "=" to tell them from the indices in old saved searches.
fn filter_ids(filters: &[SourceFilter], prefix: &str) -> Vec<String> {
    let names = filters.iter().map(|f| match f {
        SourceFilter::Header { name } | SourceFilter::Select { name, .. } | SourceFilter::Text { name } | SourceFilter::CheckBox { name, .. }
        | SourceFilter::TriState { name } | SourceFilter::Sort { name, .. } | SourceFilter::Group { name, .. } => name.as_str(),
        SourceFilter::Separator => "",
    });
    let prefix = if prefix.is_empty() { "=".to_owned() } else { format!("{prefix}/") };
    unique_names(names).into_iter().map(|name| format!("{prefix}{name}")).collect()
}
fn option_ids(values: &[String]) -> Vec<String> {
    unique_names(values.iter().map(String::as_str))
}
fn append_filters(filters: &[SourceFilter], prefix: &str, group: Option<&str>, shown: &mut Vec<Filter>) {
    for (filter, id) in filters.iter().zip(filter_ids(filters, prefix)) {
        let title = |name: &String| match (group, name.trim()) {
            (Some(group), "") => group.to_owned(),
            (Some(group), name) => format!("{group}: {name}"),
            (None, name) => name.to_owned(),
        };
        shown.push(match filter {
            SourceFilter::Separator => continue,
            SourceFilter::Header { name } if name.trim().is_empty() => continue,
            SourceFilter::Header { name } => Filter::Note { text: name.trim().to_owned() },
            SourceFilter::Text { name } => Filter::Text { id, title: title(name) },
            SourceFilter::Select { name, values, state } => {
                let ids = option_ids(values);
                let default = ids.get(*state).cloned().unwrap_or_default();
                let options = values.iter().zip(ids).map(|(v, id)| option(id, v)).collect();
                Filter::Select { id, title: title(name), options: move_default_first(options, &default) }
            }
            // A toggle only sends "on", so a check box that is on by default needs two options.
            SourceFilter::CheckBox { name, state: true } => {
                let options = vec![option("on", t::filters::YES.get()), option("off", t::filters::NO.get())];
                Filter::Select { id, title: title(name), options }
            }
            SourceFilter::CheckBox { name, .. } => Filter::Toggle { id, title: title(name) },
            SourceFilter::TriState { name } => {
                let options = vec![option(0, t::filters::ANY.get()), option(1, t::filters::YES.get()), option(2, t::filters::NO.get())];
                Filter::Select { id, title: title(name), options }
            }
            SourceFilter::Sort { name, values, state } => {
                let ids = option_ids(values);
                let directions = |(id, v): (&String, &String)| [option(format!("{id} down"), format!("{v} ↓")), option(format!("{id} up"), format!("{v} ↑"))];
                let mut options: Vec<_> = ids.iter().zip(values).flat_map(directions).collect();
                match state {
                    Some(s) => {
                        let direction = if s.ascending { "up" } else { "down" };
                        options = move_default_first(options, &format!("{} {direction}", ids.get(s.index).map_or("", String::as_str)));
                    }
                    None => options.insert(0, option("", t::filters::DEFAULT.get())),
                }
                Filter::Select { id, title: title(name), options }
            }
            SourceFilter::Group { name, filters } => match group_options(filters) {
                Some((names, can_exclude)) => {
                    let options = unique_names(names.iter().map(|n| n.as_str())).into_iter().zip(names).map(|(id, n)| option(id, n)).collect();
                    Filter::MultiSelect { id, title: name.trim().to_owned(), options, can_exclude }
                }
                None => {
                    append_filters(filters, &id, Some(name.trim()), shown);
                    continue;
                }
            },
        });
    }
}

/// The names of the chosen filters and options that aren't in `filters`. Filters in old saved searches have no names, so they are left out.
pub fn missing_choices(filters: &[Filter], values: &HashMap<String, FilterValue>) -> Vec<String> {
    let mut names = vec![];
    for (id, value) in values.iter().filter(|(id, _)| id.starts_with('=')) {
        let name = id[1..].replace('/', ": ");
        let options = filters.iter().find_map(|filter| match filter {
            Filter::Select { id: known, options, .. } | Filter::MultiSelect { id: known, options, .. } if known == id => Some(options.as_slice()),
            Filter::Text { id: known, .. } | Filter::Toggle { id: known, .. } | Filter::Range { id: known, .. } if known == id => Some(&[][..]),
            _ => None,
        });
        let Some(options) = options else {
            names.push(name);
            continue;
        };
        let chosen: Vec<_> = match value {
            FilterValue::Select { value } => vec![value],
            FilterValue::MultiSelect { include, exclude } => include.iter().chain(exclude).collect(),
            FilterValue::Text { .. } | FilterValue::Toggle { .. } | FilterValue::Range { .. } => continue,
        };
        let missing = chosen.into_iter().filter(|c| !c.is_empty() && !options.iter().any(|o| o.id == **c));
        names.extend(missing.map(|c| format!("{name}: {}", c.trim_end_matches(" down").trim_end_matches(" up"))));
    }
    names.sort_by_cached_key(|name| NameKey::new(name));
    names
}

/// The changes to send to the extension. Filters without a value keep the source's default.
pub fn filter_changes(filters: &[SourceFilter], values: &HashMap<String, FilterValue>) -> Vec<FilterChange> {
    let mut changes = vec![];
    for (id, value) in values {
        let has_name_id = id.starts_with('=');
        let path = if has_name_id { find_path(filters, "", id) } else { id.split('.').map(|p| p.parse().ok()).collect() };
        let Some(path) = path else { continue };
        let Some(filter) = filter_at(filters, &path) else { continue };
        let mut set = |state| changes.push(FilterChange { path: path.clone(), state });
        match (filter, value) {
            (SourceFilter::Text { .. }, FilterValue::Text { value }) => set(FilterState::Text(value.clone())),
            (SourceFilter::CheckBox { .. }, FilterValue::Toggle { value }) => set(FilterState::CheckBox(*value)),
            (SourceFilter::CheckBox { .. }, FilterValue::Select { value }) => set(FilterState::CheckBox(value == "on")),
            (SourceFilter::Select { values, .. }, FilterValue::Select { value }) => {
                option_index(has_name_id, values, value).into_iter().for_each(|i| set(FilterState::Select(i)));
            }
            (SourceFilter::TriState { .. }, FilterValue::Select { value }) => {
                value.parse().ok().filter(|i| *i < 3).into_iter().for_each(|i| set(FilterState::TriState(i)));
            }
            (SourceFilter::Sort { values, .. }, FilterValue::Select { value }) => {
                let state = value.rsplit_once(' ')
                    .and_then(|(v, direction)| Some(SortState { index: option_index(has_name_id, values, v)?, ascending: direction == "up" }));
                state.into_iter().for_each(|s| set(FilterState::Sort(s)));
            }
            // The group is one choice, so check boxes that are on by default are turned off unless the user has picked them.
            (SourceFilter::Group { filters, .. }, FilterValue::MultiSelect { include, exclude }) => {
                let names = group_options(filters).map(|(names, _)| unique_names(names.into_iter().map(String::as_str))).unwrap_or_default();
                for (i, filter) in filters.iter().enumerate() {
                    let is_listed = |list: &[String]| if has_name_id { names.get(i).is_some_and(|n| list.contains(n)) } else { list.contains(&i.to_string()) };
                    let state = match filter {
                        SourceFilter::CheckBox { state, .. } if *state != is_listed(include) => FilterState::CheckBox(!state),
                        SourceFilter::TriState { .. } if is_listed(include) => FilterState::TriState(1),
                        SourceFilter::TriState { .. } if is_listed(exclude) => FilterState::TriState(2),
                        _ => continue,
                    };
                    changes.push(FilterChange { path: path.iter().copied().chain([i]).collect(), state });
                }
            }
            _ => {}
        }
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}
/// The path of the filter with this id.
fn find_path(filters: &[SourceFilter], prefix: &str, id: &str) -> Option<Vec<usize>> {
    filter_ids(filters, prefix).iter().zip(filters).enumerate().find_map(|(i, (filter_id, filter))| match filter {
        _ if filter_id == id => Some(vec![i]),
        SourceFilter::Group { filters, .. } if id.starts_with(filter_id.as_str()) => Some([vec![i], find_path(filters, filter_id, id)?].concat()),
        _ => None,
    })
}
fn option_index(has_name_id: bool, values: &[String], value: &str) -> Option<usize> {
    if has_name_id { option_ids(values).iter().position(|v| v == value) } else { value.parse().ok().filter(|i| *i < values.len()) }
}
fn filter_at<'a>(filters: &'a [SourceFilter], path: &[usize]) -> Option<&'a SourceFilter> {
    let (first, rest) = path.split_first()?;
    match (filters.get(*first)?, rest) {
        (filter, []) => Some(filter),
        (SourceFilter::Group { filters, .. }, rest) => filter_at(filters, rest),
        _ => None,
    }
}

/// The name of a status code of the extension interface.
pub fn status_name(code: i64) -> Option<&'static str> {
    let index = usize::try_from(code).ok()?.checked_sub(1)?;
    [t::filters::ONGOING, t::filters::COMPLETED, t::filters::LICENSED, t::filters::FINISHED, t::filters::CANCELED, t::filters::ON_HIATUS].get(index).map(|text| text.get())
}

/// The names of authors and artists without duplicates. A text can list several names, separated by commas or semicolons.
pub fn split_names(texts: [Option<String>; 2]) -> Vec<String> {
    let mut people: Vec<String> = vec![];
    for name in texts.iter().flatten().flat_map(|t| t.split([',', ';'])).map(str::trim).filter(|n| !n.is_empty()) {
        if !people.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            people.push(name.to_owned());
        }
    }
    people
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn filters() -> Vec<SourceFilter> {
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
    fn source_defaults_are_listed_first() {
        let shown = to_app_filters(&filters());
        let titles: Vec<_> = shown.iter().map(|f| match f {
            Filter::Note { text } => text.clone(),
            Filter::Select { id, title, options } => format!("{id} {title}: {}", options[0].title),
            Filter::MultiSelect { id, title, can_exclude, .. } => format!("{id} {title} {can_exclude}"),
            Filter::Text { id, title } | Filter::Toggle { id, title } | Filter::Range { id, title, .. } => format!("{id} {title}"),
        }).collect();
        assert_eq!(titles, ["Ignored with text", "=Status Status: Ongoing", "=Order Order: Name ↑", "=Rating Rating false", "=Genres Genres true", "=Year/From Year: From", "=Year/Exact Year: Exact"]);
    }

    #[test]
    fn chosen_filters_can_be_missing() {
        let values: HashMap<String, FilterValue> = serde_json::from_value(json!({
            "=Order": { "type": "select", "value": "Rating down" }, "=Genres": { "type": "multiSelect", "include": ["Drama", "Gone"], "exclude": ["Action", "Old"] },
            "=Year/From": { "type": "text", "value": "2020" }, "=Year/To": { "type": "text", "value": "2021" }, "=Status": { "type": "select", "value": "Done" },
            "5": { "type": "select", "value": "1" }, "source": { "type": "select", "value": "device:1" },
        })).unwrap();
        assert_eq!(missing_choices(&to_app_filters(&filters()), &values), ["Genres: Gone", "Genres: Old", "Order: Rating", "Year: To"]);
    }

    #[test]
    fn filters_are_matched_by_name() {
        let values: HashMap<String, FilterValue> = serde_json::from_value(json!({
            "=Order": { "type": "select", "value": "Views down" }, "=Genres": { "type": "multiSelect", "include": ["Drama"], "exclude": ["Action", "Gone"] },
            "=Rating": { "type": "multiSelect", "include": ["Safe", "Other"] }, "=Year/From": { "type": "text", "value": "2020" },
            "=Status": { "type": "select", "value": "Done" }, "=Gone": { "type": "text", "value": "x" },
        })).unwrap();
        let states = |filters: &[SourceFilter]| filter_changes(filters, &values).into_iter().map(|c| c.state).collect::<Vec<_>>();
        let mut now = filters();
        let before = states(&now);
        assert_eq!(before.len(), 6);
        // The source adds a filter at the top, and an option before the others.
        now.insert(0, SourceFilter::Text { name: "Author".into() });
        for filter in &mut now {
            match filter {
                SourceFilter::Group { name, filters } if name == "Genres" => filters.insert(0, SourceFilter::TriState { name: "Comedy".into() }),
                SourceFilter::Select { values, .. } => values.push("Paused".into()),
                _ => {}
            }
        }
        assert_eq!(states(&now), before);
        // Two filters with the same name have different ids.
        let two: Vec<SourceFilter> = serde_json::from_value(json!([{ "type": "Text", "name": "A" }, { "type": "Text", "name": "A" }])).unwrap();
        let second = HashMap::from([("=A #2".to_owned(), FilterValue::Text { value: "x".into() })]);
        assert_eq!(filter_changes(&two, &second), [FilterChange { path: vec![1], state: FilterState::Text("x".into()) }]);
    }

    /// The ids are those of a search that an old version has saved: the indices of the filters.
    #[test]
    fn only_set_filters_are_sent() {
        let set = |values: serde_json::Value| filter_changes(&filters(), &serde_json::from_value(values).unwrap()).into_iter().map(|c| (c.path, c.state)).collect::<Vec<_>>();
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
