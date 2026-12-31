//! Library filters, groups and statistics.

use std::borrow::Borrow;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::dates::parse_day;
use crate::library::organization::SeriesCategory;
use crate::library::text_search::{NameKey, sorted_names};
use crate::library::view::*;
use crate::model::{Filter, FilterOption, FilterValue, SeriesItem};
use crate::series::chapter_numbers::{CHAPTER_NUMBER_LIMIT, is_date_number};
use crate::settings::options::LibraryGrouping;
use crate::store::now;
use crate::t;
use crate::{LibraryEntry, TrackingStatus};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryStatistics {
    pub series_count: u32,
    /// The sum of the last read chapter of all series.
    pub read_chapter_count: u64,
    /// The unread chapters of the series with the status Reading. Rereading is a status of its own.
    pub unread_count: u32,
    pub average_score: Option<f64>,
    pub scored_count: u32,
    /// `None` if too few of the scored series have an average score.
    pub score_comparison: Option<ScoreComparison>,
    /// Whether filters exclude some series.
    pub is_filtered: bool,
    pub breakdowns: Vec<Breakdown>,
}

/// Compares the user's scores with the tracker's average scores, on the user's scale.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ScoreComparison {
    /// A text such as "0.6 lower".
    pub text: String,
    /// The series with the largest differences, largest first.
    pub series: Vec<ScoreDifference>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ScoreDifference {
    pub title: String,
    /// The user's score and the average.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Breakdown {
    pub title: String,
    pub total: u32,
    /// Most frequent first.
    pub counts: Vec<BreakdownCount>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BreakdownCount {
    pub name: String,
    pub count: u32,
    /// The shelf and filters that show exactly these series in the library.
    pub shelf: LibraryShelf,
    pub filters: HashMap<String, FilterValue>,
}

/// The data that filters need besides the library entries.
pub(crate) struct FilterContext<'a> {
    pub(crate) categories: HashMap<&'a str, HashSet<&'a str>>,
    /// The names of the sources that each series is linked to.
    pub(crate) linked: HashMap<String, HashSet<String>>,
    /// The ids of series with chapters on this device.
    pub(crate) downloaded: HashSet<String>,
    pub(crate) saved_filters: HashMap<String, HashMap<String, FilterValue>>,
    /// When a chapter of each series was last open on this device. Only loaded if a filter needs it.
    pub(crate) last_read_times: HashMap<String, i64>,
}

impl FilterContext<'_> {
    fn matches_option(&self, entry: &LibraryEntry, filter: &str, option: &str) -> bool {
        let id = entry.item.id.as_str();
        match (filter, option) {
            ("category", name) => self.is_in_category(entry, name),
            ("status", name) => status_id(entry.tracking.status) == name,
            ("genre", name) => entry.item.genres.iter().any(|g| g == name),
            ("author", name) => entry.item.authors.iter().any(|a| a == name),
            ("more", "source") => self.linked.contains_key(id),
            ("more", "sources") => self.linked.get(id).is_some_and(|all| all.len() > 1),
            ("saved", "several") => entry.tracker_names.len() > 1,
            ("saved", name) => entry.tracker_names.iter().any(|n| n == name),
            ("source", name) => self.linked.get(id).is_some_and(|all| all.contains(name)),
            ("more", "downloaded") => entry.all_ids().any(|id| self.downloaded.contains(id)),
            ("more", "score") => entry.tracking.score.is_some(),
            ("more", "mature") => entry.item.mature,
            ("progress", "new") => entry.unread_count.is_some_and(|n| n > 0),
            ("progress", "caughtUp") => entry.unread_count == Some(0),
            ("progress", "notStarted") => entry.last_read_chapter().is_none(),
            (facet, value) => facet.strip_prefix("facet ").is_some_and(|name| entry.item.facets.get(name).is_some_and(|v| v == value)),
        }
    }
    /// Whether a date of the entry is within or before the last days, such as "in 7" or "over 90". Entries without the date never match.
    fn matches_date(&self, entry: &LibraryEntry, date: &str, range: &str) -> bool {
        let day = |date: &Option<String>| date.as_deref().and_then(parse_day);
        let entry_day = match date {
            "read" => {
                let last_read = entry.all_ids().filter_map(|id| self.last_read_times.get(id)).max().map(|at| at / 86_400);
                day(&entry.read_at).max(last_read)
            }
            "added" => day(&entry.added_at),
            "newest" => day(&entry.item.updated_at),
            _ => return true,
        };
        let Some((is_over, days)) = range.split_once(' ').and_then(|(direction, days)| Some((direction == "over", days.parse::<i64>().ok()?))) else { return true };
        entry_day.is_some_and(|day| (now() / 86_400 - day > days) == is_over)
    }
    fn is_in_category(&self, entry: &LibraryEntry, category: &str) -> bool {
        let ids = || entry.all_ids();
        self.categories.get(category).is_some_and(|all| ids().any(|id| all.contains(id.as_str())))
    }
    /// With "any", one of the selected filters is enough. What the user excludes is left out either way.
    pub(crate) fn matches(&self, entry: &LibraryEntry, filters: &HashMap<String, FilterValue>) -> bool {
        let is_any = matches_any(filters);
        let (mut has_condition, mut has_match) = (false, false);
        for (id, value) in filters {
            let matches_option = |option: &String| self.matches_option(entry, id, option);
            let is_match = match value {
                FilterValue::MultiSelect { exclude, .. } if exclude.iter().any(matches_option) => return false,
                FilterValue::MultiSelect { include, .. } if include.is_empty() => continue,
                // A series can have several genres, options of "more" and trackers, and each further one narrows the list. Hardly any series has two
                // chosen authors, so one of them is enough, as with the filters of which a series has a single value.
                FilterValue::MultiSelect { include, .. } if !is_any && ["genre", "more", "saved"].contains(&id.as_str()) => include.iter().all(matches_option),
                FilterValue::MultiSelect { include, .. } => include.iter().any(matches_option),
                FilterValue::Range { min, max } => entry.tracking.score.is_some_and(|s| s >= min.unwrap_or(0.0) && s <= max.unwrap_or(f64::INFINITY)),
                FilterValue::Select { value } if value.is_empty() || id == MATCH || id == LIMIT => continue,
                FilterValue::Select { value } if id == LENGTH => has_length(entry, value),
                FilterValue::Select { value } => self.matches_date(entry, id, value),
                _ => continue,
            };
            if !is_match && !is_any {
                return false;
            }
            has_condition = true;
            has_match |= is_match;
        }
        has_match || !has_condition
    }
    pub(crate) fn is_on_shelf(&self, entry: &LibraryEntry, shelf: &LibraryShelf) -> bool {
        match shelf {
            LibraryShelf::All => true,
            LibraryShelf::Status { status } => entry.tracking.status == *status,
            LibraryShelf::Category { name } => self.is_in_category(entry, name),
            LibraryShelf::SavedFilter { name } => self.saved_filters.get(name).is_some_and(|filters| self.matches(entry, filters)),
        }
    }
}

/// The id of a status in filters, which is also its stored name.
fn status_id(status: TrackingStatus) -> &'static str {
    match status {
        TrackingStatus::Reading => "reading",
        TrackingStatus::Rereading => "rereading",
        TrackingStatus::Completed => "completed",
        TrackingStatus::OnHold => "onHold",
        TrackingStatus::Dropped => "dropped",
        TrackingStatus::Planned => "planned",
    }
}

pub(crate) const LENGTH: &str = "length";
/// Whether a series has to match all of the other filters or one of them. Versions before 0.1.3 ignore this filter and the next one.
pub(crate) const MATCH: &str = "match";
pub(crate) const ANY: &str = "any";
/// How many series are shown at most.
pub(crate) const LIMIT: &str = "limit";

fn matches_any(filters: &HashMap<String, FilterValue>) -> bool {
    matches!(filters.get(MATCH), Some(FilterValue::Select { value }) if value == ANY)
}
/// The number of series that the filters show, of those that match.
pub(crate) fn limit_of(filters: &HashMap<String, FilterValue>) -> usize {
    match filters.get(LIMIT) {
        Some(FilterValue::Select { value }) => value.parse().unwrap_or(usize::MAX),
        _ => usize::MAX,
    }
}

/// Whether the number of released chapters is in a range, such as "up 25" or "over 100".
fn has_length(entry: &LibraryEntry, range: &str) -> bool {
    let limit = range.split_once(' ').and_then(|(side, count)| Some((side == "over", count.parse::<f64>().ok()?)));
    let Some((is_over, count)) = limit else { return true };
    entry.latest_position().is_some_and(|latest| latest < CHAPTER_NUMBER_LIMIT && (latest > count) == is_over)
}

impl FilterContext<'_> {
    pub(crate) fn group_entries(&self, entries: &[&LibraryEntry], grouping: LibraryGrouping, categories: &[SeriesCategory], statuses: &[TrackingStatus]) -> Vec<LibraryGroup> {
        let group = |title: String, has: &dyn Fn(&LibraryEntry) -> bool| LibraryGroup {
            title,
            series_ids: entries.iter().filter(|e| has(e)).map(|e| e.item.id.clone()).collect(),
            is_collapsed: false,
        };
        let mut groups: Vec<_> = match grouping {
            LibraryGrouping::Off => return vec![],
            LibraryGrouping::Status => statuses.iter().map(|s| group(s.label(), &|e| e.tracking.status == *s)).collect(),
            LibraryGrouping::Category => categories.iter().map(|c| group(c.name.clone(), &|e| self.is_in_category(e, &c.name))).collect(),
            LibraryGrouping::Type => {
                let types = count_names(entries.iter().filter_map(|e| e.item.facets.get(TYPE_FACET).map(String::as_str)));
                types.into_iter().map(|t| group(t.name.clone(), &|e| e.item.facets.get(TYPE_FACET) == Some(&t.name))).collect()
            }
            LibraryGrouping::Source => {
                let names = sorted_names(entries.iter().filter_map(|e| self.linked.get(&e.item.id)).flatten());
                names.into_iter().map(|n| group(n.clone(), &|e| self.linked.get(&e.item.id).is_some_and(|all| all.contains(&n)))).collect()
            }
        };
        let grouped: HashSet<_> = groups.iter().flat_map(|g| g.series_ids.clone()).collect();
        let name = match grouping {
            LibraryGrouping::Category => t::library::NO_CATEGORY.get(),
            LibraryGrouping::Source => t::library::NO_SOURCE.get(),
            _ => t::library::OTHER.get(),
        };
        groups.push(group(name.to_owned(), &|e| !grouped.contains(&e.item.id)));
        groups.retain(|g| !g.series_ids.is_empty());
        groups
    }
}

/// Counts how often each name occurs, most frequent first.
pub(crate) fn count_names<'a>(values: impl Iterator<Item = &'a str>) -> Vec<BreakdownCount> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    values.for_each(|v| *counts.entry(v).or_default() += 1);
    let mut counts: Vec<_> = counts.into_iter().map(|(name, count)| BreakdownCount { name: name.to_owned(), count, shelf: LibraryShelf::All, filters: HashMap::new() }).collect();
    counts.sort_by_cached_key(|c| (Reverse(c.count), NameKey::new(&c.name)));
    counts
}

/// The facet with the type of a series, such as manga or manhwa. All trackers use this name.
pub(crate) const TYPE_FACET: &str = "Type";

/// Facets that all trackers have are shown in the app's language, and others in the tracker's.
pub(crate) fn localized_facet_name(name: &str) -> &str {
    match name {
        TYPE_FACET => t::library::TYPE.get(),
        "Publication" => t::library::PUBLICATION.get(),
        other => other,
    }
}

pub(crate) fn facet_names(entries: &[impl Borrow<LibraryEntry>]) -> BTreeSet<&str> {
    entries.iter().flat_map(|e| e.borrow().item.facets.keys().map(String::as_str)).collect()
}

pub(crate) fn facet_counts(entries: &[impl Borrow<LibraryEntry>], name: &str) -> Vec<BreakdownCount> {
    count_names(entries.iter().filter_map(|e| e.borrow().item.facets.get(name).map(String::as_str)))
}

/// The filters that the library page offers for these entries.
pub(crate) fn available_filters(entries: &[LibraryEntry], categories: &[SeriesCategory], sources: HashSet<&String>, score: Option<(f64, f64)>) -> Vec<Filter> {
    let multi_select = |id: String, title: &str, options: Vec<(String, String)>| Filter::MultiSelect {
        id,
        title: title.to_owned(),
        options: options.into_iter().map(|(id, title)| FilterOption { id, title, group: None }).collect(),
        can_exclude: true,
    };
    let fixed = |options: &[(&str, &str)]| options.iter().map(|(id, title)| ((*id).to_owned(), (*title).to_owned())).collect();
    let same_names = |names: Vec<String>| names.into_iter().map(|n| (n.clone(), n)).collect();
    let progress = fixed(&[("new", t::library::NEW_CHAPTERS.get()), ("caughtUp", t::library::CAUGHT_UP.get()), ("notStarted", t::library::NOT_STARTED.get())]);
    let mut filters = vec![multi_select("progress".to_owned(), t::library::PROGRESS.get(), progress)];
    let mut statuses: Vec<_> = entries.iter().map(|e| e.tracking.status).collect();
    statuses.sort_unstable_by_key(|status| *status as u8);
    statuses.dedup();
    filters.push(multi_select("status".to_owned(), t::library::STATUS.get(), statuses.into_iter().map(|status| (status_id(status).to_owned(), status.label())).collect()));
    if !categories.is_empty() {
        filters.push(multi_select("category".to_owned(), t::library::CATEGORIES.get(), same_names(categories.iter().map(|c| c.name.clone()).collect())));
    }
    for name in facet_names(entries) {
        let mut counts = facet_counts(entries, name);
        counts.sort_by_key(|c| c.name == t::library::OTHER.english());
        filters.push(multi_select(format!("facet {name}"), localized_facet_name(name), same_names(counts.into_iter().map(|c| c.name).collect())));
    }
    if knows(entries, |item| &item.genres) {
        filters.push(multi_select("genre".to_owned(), t::library::GENRES.get(), same_names(sorted_names(entries.iter().flat_map(|e| &e.item.genres)))));
    }
    if knows(entries, |item| &item.authors) {
        filters.push(multi_select("author".to_owned(), t::series_page::AUTHORS.get(), same_names(sorted_names(entries.iter().flat_map(|e| &e.item.authors)))));
    }
    if !sources.is_empty() {
        filters.push(multi_select("source".to_owned(), t::library::READING_SOURCE.get(), same_names(sorted_names(sources))));
    }
    // Only merged libraries have tracker names.
    let tracker_names = sorted_names(entries.iter().flat_map(|e| &e.tracker_names));
    if tracker_names.len() > 1 {
        let mut options = fixed(&[("several", t::library::MORE_THAN_ONE_PLACE.get())]);
        options.extend(tracker_names.into_iter().map(|name| (name.clone(), name)));
        filters.push(multi_select("saved".to_owned(), t::library::SAVED_IN.get(), options));
    }
    // The first option filters nothing.
    let times: Vec<_> = std::iter::once((String::new(), t::library::ANY_TIME.get().to_owned()))
        .chain([7, 30, 90].map(|n| (format!("in {n}"), t::library::within_days(n))))
        .chain([("in 365".to_owned(), t::library::WITHIN_A_YEAR.get().to_owned())])
        .chain([30, 90, 180].map(|n| (format!("over {n}"), t::library::over_days(n))))
        .chain([("over 365".to_owned(), t::library::OVER_A_YEAR.get().to_owned())])
        .map(|(id, title)| FilterOption { id, title, group: None })
        .collect();
    for (id, title) in [("read", t::library_sort::READ), ("added", t::library_sort::ADDED), ("newest", t::library_sort::RELEASED)] {
        filters.push(Filter::Select { id: id.to_owned(), title: title.get().to_owned(), options: times.clone() });
    }
    let lengths = std::iter::once((String::new(), t::library::ANY_LENGTH.get().to_owned()))
        .chain([25, 50, 100].map(|n| (format!("up {n}"), t::library::up_to_chapters(n))))
        .chain([100, 200].map(|n| (format!("over {n}"), t::library::over_chapters(n))));
    let lengths = lengths.map(|(id, title)| FilterOption { id, title, group: None }).collect();
    filters.push(Filter::Select { id: LENGTH.to_owned(), title: t::library::LENGTH.get().to_owned(), options: lengths });
    let mut more = vec![("downloaded", t::library::HAS_DOWNLOADS), ("source", t::library::HAS_A_SOURCE), ("sources", t::library::HAS_SEVERAL_SOURCES), ("score", t::library::HAS_A_SCORE)];
    more.extend(entries.iter().any(|e| e.item.mature).then_some(("mature", t::library::IS_MATURE)));
    filters.push(multi_select("more".to_owned(), t::library::MORE.get(), more.into_iter().map(|(id, title)| (id.to_owned(), title.get().to_owned())).collect()));
    if let Some((max, step)) = score {
        filters.push(Filter::Range { id: "score".to_owned(), title: t::library::SCORE.get().to_owned(), min: 0.0, max, step });
    }
    let options = |options: Vec<(String, String)>| options.into_iter().map(|(id, title)| FilterOption { id, title, group: None }).collect();
    let match_options = options(vec![(String::new(), t::library::MATCH_ALL.get().to_owned()), (ANY.to_owned(), t::library::MATCH_ANY.get().to_owned())]);
    filters.push(Filter::Select { id: MATCH.to_owned(), title: t::library::MATCH.get().to_owned(), options: match_options });
    let limits = [10, 20, 50, 100].map(|n: u64| (n.to_string(), t::counts::series(n)));
    let limits = options(std::iter::once((String::new(), t::library::NO_LIMIT.get().to_owned())).chain(limits).collect());
    filters.push(Filter::Select { id: LIMIT.to_owned(), title: t::library::LIMIT.get().to_owned(), options: limits });
    filters
}

/// Whether at least half of the series have such names, which are genres or authors. Some trackers don't include them in their library.
fn knows(entries: &[impl Borrow<LibraryEntry>], names: impl Fn(&SeriesItem) -> &Vec<String>) -> bool {
    let known = entries.iter().filter(|e| !names(&(*e).borrow().item).is_empty()).count();
    known > 0 && known * 2 >= entries.len()
}

/// Removes filters and options that the library doesn't have any more. Otherwise an invisible filter could leave the library empty.
pub(crate) fn without_unavailable_filters(mut selected: HashMap<String, FilterValue>, available: &[Filter]) -> HashMap<String, FilterValue> {
    selected.retain(|id, value| {
        available.iter().any(|filter| match (filter, &mut *value) {
            (Filter::MultiSelect { id: filter_id, options, .. }, FilterValue::MultiSelect { include, exclude }) if filter_id == id => {
                for list in [&mut *include, &mut *exclude] {
                    list.retain(|o| options.iter().any(|option| option.id == *o));
                }
                !include.is_empty() || !exclude.is_empty()
            }
            (Filter::Range { id: filter_id, .. }, _) => filter_id == id,
            (Filter::Select { id: filter_id, options, .. }, FilterValue::Select { value }) => filter_id == id && options.iter().any(|o| o.id == *value),
            _ => false,
        })
    });
    // Without other filters, there is nothing to choose between.
    if selected.keys().all(|id| id == MATCH) {
        selected.clear();
    }
    selected
}

/// Parses an average score such as "8.2" or "82%" to a number from 0 to 1.
pub(crate) fn parse_average_score(text: &str) -> Option<f64> {
    let n: f64 = text.trim_end_matches('%').trim().parse().ok()?;
    let fraction = if text.ends_with('%') || n > 10.0 { n / 100.0 } else { n / 10.0 };
    Some(fraction).filter(|s| *s > 0.0 && *s <= 1.0)
}

/// `max_score` is the highest score of the user's scale.
fn compare_scores(entries: &[impl Borrow<LibraryEntry>], max_score: f64) -> Option<ScoreComparison> {
    /// With fewer scores, the average difference isn't meaningful.
    const MIN_SCORES: usize = 5;
    /// The difference, on a scale from 0 to 1, from which a series is listed.
    const MIN_DIFFERENCE: f64 = 0.15;
    let format_score = |fraction: f64| format!("{:.1}", fraction * max_score).trim_end_matches(".0").to_owned();
    let both_scores = |e: &LibraryEntry| Some((e.item.title.clone(), e.tracking.score.filter(|s| *s > 0.0)? / max_score, parse_average_score(e.item.score.as_deref()?)?));
    let mut scored: Vec<_> = entries.iter().map(Borrow::borrow).filter_map(both_scores).collect();
    if scored.len() < MIN_SCORES {
        return None;
    }
    let difference = scored.iter().map(|(_, user_score, average)| user_score - average).sum::<f64>() / scored.len() as f64;
    let text = match format_score(difference.abs()) {
        difference_text if difference_text == "0" => t::library::SAME_AS_OTHERS.get().to_owned(),
        difference_text if difference > 0.0 => t::library::higher_than_others(difference_text),
        difference_text => t::library::lower_than_others(difference_text),
    };
    scored.retain(|(_, user_score, average)| (user_score - average).abs() >= MIN_DIFFERENCE);
    scored.sort_by(|a, b| (b.1 - b.2).abs().total_cmp(&(a.1 - a.2).abs()));
    let series = scored.into_iter().take(6).map(|(title, user_score, average)| ScoreDifference { title, text: t::library::own_and_others(format_score(average), format_score(user_score)) }).collect();
    Some(ScoreComparison { text, series })
}

/// Counts the scores in ten steps, highest first. Each step is shown as a range if the scale has finer steps.
fn score_breakdown(entries: &[&LibraryEntry], max_score: f64) -> Vec<BreakdownCount> {
    let step = max_score / 10.0;
    let step_of = |s: f64| (s / step + 1e-9).floor();
    let scores: Vec<f64> = entries.iter().filter_map(|e| e.tracking.score).filter(|s| *s > 0.0).collect();
    let range_length = if max_score > 10.0 { step - 1.0 } else if scores.iter().any(|s| (s / step).fract() > 1e-9) { 0.9 * step } else { 0.0 };
    let label = |s: f64| format!("{s:.1}").trim_end_matches(".0").to_owned();
    (0..=10).rev().filter_map(|n| {
        let count = scores.iter().filter(|s| step_of(**s) == f64::from(n)).count() as u32;
        let (from, to) = (f64::from(n) * step, (f64::from(n) * step + range_length).min(max_score));
        let name = if from == to { label(from) } else { format!("{}–{}", label(from), label(to)) };
        let filters = HashMap::from([("score".to_owned(), FilterValue::Range { min: Some(from), max: Some(to) })]);
        (count > 0).then_some(BreakdownCount { name, count, shelf: LibraryShelf::All, filters })
    }).collect()
}

/// `linked` has the names of the sources of each series, `skipped` has the number of chapters before the one that the user started with,
/// `max_score` is the highest score of the tracker, and `filters` are the ones that `entries` passed.
pub(crate) fn library_statistics(
    entries: &[impl Borrow<LibraryEntry>], linked: &HashMap<String, HashSet<String>>, skipped: &HashMap<String, f64>, max_score: Option<f64>, filters: &HashMap<String, FilterValue>, is_partial: bool,
) -> LibraryStatistics {
    /// For genres, authors and sources, which can be numerous.
    const MAX_COUNTS: usize = 10;
    let entries: &[&LibraryEntry] = &entries.iter().map(Borrow::borrow).collect::<Vec<_>>();
    let scores: Vec<f64> = entries.iter().filter_map(|e| e.tracking.score).collect();
    let mut statuses: Vec<BreakdownCount> = vec![];
    for status in entries.iter().map(|e| e.tracking.status) {
        let shelf = LibraryShelf::Status { status };
        match statuses.iter_mut().find(|c| c.shelf == shelf) {
            Some(existing) => existing.count += 1,
            None => statuses.push(BreakdownCount { name: status.label(), count: 1, shelf, filters: HashMap::new() }),
        }
    }
    statuses.sort_by_cached_key(|c| (Reverse(c.count), NameKey::new(&c.name)));
    let mut breakdowns = vec![(t::library::STATUS.get().to_owned(), statuses), (t::library::SCORE.get().to_owned(), max_score.map(|b| score_breakdown(entries, b)).unwrap_or_default())];
    let with_filter = |counts: Vec<BreakdownCount>, filter: &str| {
        let value = |name: &String| FilterValue::MultiSelect { include: vec![name.clone()], exclude: vec![] };
        counts.into_iter().map(|c| BreakdownCount { filters: HashMap::from([(filter.to_owned(), value(&c.name))]), ..c }).collect::<Vec<_>>()
    };
    breakdowns.extend(facet_names(entries).into_iter().map(|name| (localized_facet_name(name).to_owned(), with_filter(facet_counts(entries, name), &format!("facet {name}")))));
    let mut genres = if knows(entries, |item| &item.genres) { count_names(entries.iter().flat_map(|e| &e.item.genres).map(String::as_str)) } else { vec![] };
    let mut sources = count_names(entries.iter().filter_map(|e| linked.get(&e.item.id)).flatten().map(String::as_str));
    let mut authors = if knows(entries, |item| &item.authors) { count_names(entries.iter().flat_map(|e| &e.item.authors).map(String::as_str)) } else { vec![] };
    // A list of authors with one series each says nothing.
    authors.retain(|author| author.count > 1);
    [&mut genres, &mut authors, &mut sources].into_iter().for_each(|counts| counts.truncate(MAX_COUNTS));
    // A series can have several of these, so their total is the number of series.
    let shared = [t::library::GENRES.get(), t::series_page::AUTHORS.get(), t::library::READING_SOURCE.get()];
    breakdowns.push((shared[0].to_owned(), with_filter(genres, "genre")));
    breakdowns.push((shared[1].to_owned(), with_filter(authors, "author")));
    breakdowns.push((shared[2].to_owned(), with_filter(sources, "source")));
    // The filter of a count has to match in addition to the others, which isn't possible if any of them is enough.
    breakdowns.retain(|(_, counts)| !counts.is_empty() && (!matches_any(filters) || counts.iter().all(|c| c.filters.is_empty())));
    for count in breakdowns.iter_mut().flat_map(|(_, counts)| counts) {
        let other_filters = filters.iter().filter(|(id, _)| *id != LIMIT && !count.filters.contains_key(*id)).map(|(id, v)| (id.clone(), v.clone())).collect::<Vec<_>>();
        count.filters.extend(other_filters);
    }
    LibraryStatistics {
        series_count: entries.len() as u32,
        read_chapter_count: entries.iter().filter(|e| !is_date_number(e.last_read_chapter().map(String::as_str))).filter_map(|e| {
            Some((e.last_read_number()? - skipped.get(&e.item.id).unwrap_or(&0.0)).max(0.0))
        }).sum::<f64>() as u64,
        // Those that are read again have their own line.
        unread_count: entries.iter().filter(|e| e.tracking.status == TrackingStatus::Reading).filter_map(|e| e.unread_count).sum(),
        average_score: (!scores.is_empty()).then(|| scores.iter().sum::<f64>() / scores.len() as f64),
        scored_count: scores.len() as u32,
        score_comparison: compare_scores(entries, max_score.unwrap_or(10.0)),
        is_filtered: is_partial,
        breakdowns: breakdowns.into_iter().map(|(title, counts)| {
            let total = if shared.contains(&title.as_str()) { entries.len() as u32 } else { counts.iter().map(|c| c.count).sum() };
            Breakdown { title, total, counts }
        }).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tracking;
    use crate::model::SeriesItem;

    #[test]
    fn user_scores_are_compared_with_averages() {
        let entry = |title: &str, user_score: f64, average: &str| LibraryEntry {
            item: SeriesItem { title: title.into(), score: Some(average.into()), ..Default::default() },
            tracking: Tracking { score: Some(user_score), ..Default::default() },
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let mut entries = vec![entry("a", 9.0, "70%"), entry("b", 5.0, "8.5"), entry("c", 7.0, "7.5"), entry("d", 7.0, "75")];
        assert_eq!(compare_scores(&entries, 10.0), None);
        entries.push(entry("e", 8.0, "8"));
        let comparison = compare_scores(&entries, 10.0).unwrap();
        assert_eq!(comparison.text, "0.5 lower");
        assert_eq!(comparison.series.iter().map(|s| (s.title.as_str(), s.text.as_str())).collect::<Vec<_>>(), [("b", "You 5, average 8.5"), ("a", "You 9, average 7")]);
        let out_of_100: Vec<_> = entries.into_iter().map(|mut e| { e.tracking.score = e.tracking.score.map(|s| s * 10.0); e }).collect();
        assert_eq!(compare_scores(&out_of_100, 100.0).unwrap().text, "5 lower");
    }

    #[test]
    fn unread_in_reading_leaves_out_rereading() {
        let entry = |status, unread| LibraryEntry {
            item: SeriesItem::default(), tracking: Tracking { status, ..Default::default() },
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: Some(unread), progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let all = [entry(TrackingStatus::Reading, 3), entry(TrackingStatus::Rereading, 40), entry(TrackingStatus::OnHold, 5)];
        assert_eq!(library_statistics(&all, &HashMap::new(), &HashMap::new(), None, &HashMap::new(), false).unread_count, 3);
    }

    #[test]
    fn genres_and_sources_are_counted_and_open_their_series() {
        let entry = |id: &str, genres: &[&str]| LibraryEntry {
            item: SeriesItem { id: id.into(), genres: genres.iter().map(|g| (*g).to_owned()).collect(), ..Default::default() }, tracking: Tracking::default(),
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let all = [entry("a", &["Drama", "Action"]), entry("b", &["Drama"]), entry("c", &[])];
        let linked = HashMap::from([("a".to_owned(), HashSet::from(["One".to_owned(), "Two".to_owned()])), ("c".to_owned(), HashSet::from(["One".to_owned()]))]);
        let found = library_statistics(&all, &linked, &HashMap::new(), None, &HashMap::new(), false).breakdowns;
        let named: Vec<_> = found.iter().skip(1).map(|b| (b.title.as_str(), b.total, b.counts.iter().map(|c| (c.name.as_str(), c.count)).collect::<Vec<_>>())).collect();
        assert_eq!(named, [("Genres", 3, vec![("Drama", 2), ("Action", 1)]), ("Reading Source", 3, vec![("One", 2), ("Two", 1)])]);
        let context = FilterContext { categories: HashMap::new(), linked, downloaded: HashSet::new(), last_read_times: HashMap::new(), saved_filters: HashMap::new() };
        for count in found.iter().flat_map(|b| &b.counts) {
            assert_eq!(all.iter().filter(|e| context.is_on_shelf(e, &count.shelf) && context.matches(e, &count.filters)).count() as u32, count.count, "{count:?}");
        }
        // In addition to other filters, or not at all.
        let within = |filter: &str, value| HashMap::from([(filter.to_owned(), value), ("genre".into(), FilterValue::MultiSelect { include: vec!["Drama".into()], exclude: vec![] })]);
        let narrowed = |filters| library_statistics(&all[..2], &HashMap::new(), &HashMap::new(), None, &filters, true).breakdowns.into_iter().map(|b| (b.title, b.counts[0].filters.clone())).collect::<HashMap<_, _>>();
        assert_eq!(narrowed(within(LIMIT, FilterValue::Select { value: "10".into() }))["Status"].keys().collect::<Vec<_>>(), ["genre"], "a count shows all of its series");
        assert_eq!(narrowed(within(MATCH, FilterValue::Select { value: ANY.into() })).keys().collect::<Vec<_>>(), ["Status"]);
        assert!(library_statistics(&[entry("a", &["Drama"]), entry("b", &[]), entry("c", &[])], &HashMap::new(), &HashMap::new(), None, &HashMap::new(), false).breakdowns.iter().all(|b| b.title != "Genres"), "too few are known");
    }

    #[test]
    fn one_of_several_filters_can_be_enough() {
        let entry = |id: &str, genres: &[&str], authors: &[&str], score: Option<f64>, chapter: &str| LibraryEntry {
            item: SeriesItem { id: id.into(), genres: genres.iter().map(|g| (*g).to_owned()).collect(), authors: authors.iter().map(|a| (*a).to_owned()).collect(), chapter: Some(chapter.into()), ..Default::default() },
            tracking: Tracking { score, ..Default::default() },
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let all = [entry("a", &["Drama", "Action"], &["Mori"], Some(9.0), "10"), entry("b", &["Drama"], &["Aoi", "Mori"], Some(4.0), "200"), entry("c", &["Horror"], &["Aoi"], None, "300"), entry("d", &["Comedy"], &[], None, "80")];
        let context = FilterContext { categories: HashMap::new(), linked: HashMap::new(), downloaded: HashSet::new(), last_read_times: HashMap::new(), saved_filters: HashMap::new() };
        let options = |include: &[&str], exclude: &[&str]| FilterValue::MultiSelect { include: include.iter().map(|o| (*o).to_owned()).collect(), exclude: exclude.iter().map(|o| (*o).to_owned()).collect() };
        let select = |value: &str| FilterValue::Select { value: value.into() };
        let found = |filters: &[(&str, FilterValue)], how: &str| {
            let filters = filters.iter().cloned().chain([(MATCH, select(how))]).map(|(id, value)| (id.to_owned(), value)).collect();
            all.iter().filter(|e| context.matches(e, &filters)).map(|e| e.item.id.as_str()).collect::<String>()
        };
        for (filters, of_all, of_any) in [
            (vec![("genre", options(&["Drama", "Horror"], &[]))], "", "abc"),
            (vec![("author", options(&["Aoi", "Mori"], &[]))], "abc", "abc"),
            (vec![("author", options(&["Aoi", "Mori"], &[])), ("genre", options(&["Drama"], &[]))], "ab", "abc"),
            (vec![("genre", options(&["Action"], &[])), (LENGTH, select("over 100"))], "", "abc"),
            (vec![("genre", options(&["Action"], &["Horror"])), (LENGTH, select("over 100"))], "", "ab"),
            (vec![("genre", options(&[], &["Drama"]))], "cd", "cd"),
            (vec![("score", FilterValue::Range { min: Some(8.0), max: None }), ("genre", options(&["Comedy"], &[]))], "", "ad"),
            (vec![(LENGTH, select("")), ("genre", options(&["Comedy"], &[]))], "d", "d"),
            (vec![], "abcd", "abcd"),
        ] {
            assert_eq!((found(&filters, ""), found(&filters, ANY)), (of_all.into(), of_any.into()), "{filters:?}");
        }
        let left = without_unavailable_filters(HashMap::from([(MATCH.to_owned(), select(ANY))]), &available_filters(&all, &[], HashSet::new(), None));
        assert!(left.is_empty(), "alone, it isn't a filter");
        let authors = library_statistics(&all, &HashMap::new(), &HashMap::new(), None, &HashMap::new(), false).breakdowns.into_iter().find(|b| b.title == "Authors").unwrap();
        assert_eq!(authors.counts.iter().map(|c| (c.name.as_str(), c.count)).collect::<Vec<_>>(), [("Aoi", 2), ("Mori", 2)]);
        assert!(authors.counts.iter().all(|c| all.iter().filter(|e| context.matches(e, &c.filters)).count() as u32 == c.count));
    }

    #[test]
    fn a_shelf_can_ask_for_a_status_too() {
        let entry = |status| LibraryEntry {
            item: SeriesItem::default(), tracking: Tracking { status, ..Default::default() },
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let all = [entry(TrackingStatus::Planned), entry(TrackingStatus::OnHold), entry(TrackingStatus::Planned)];
        let found = available_filters(&all, &[], HashSet::new(), None);
        let Some(Filter::MultiSelect { options, .. }) = found.iter().find(|f| matches!(f, Filter::MultiSelect { id, .. } if id == "status")) else { panic!() };
        assert_eq!(options.iter().map(|o| o.title.as_str()).collect::<Vec<_>>(), ["On Hold", "Plan to Read"]);
        let wanted = HashMap::from([("status".to_owned(), FilterValue::MultiSelect { include: vec!["onHold".into()], exclude: vec![] })]);
        let context = FilterContext { categories: HashMap::new(), linked: HashMap::new(), downloaded: HashSet::new(), last_read_times: HashMap::new(), saved_filters: HashMap::new() };
        assert_eq!(all.iter().map(|e| context.matches(e, &wanted)).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn series_can_be_found_by_their_length() {
        let long = |chapter: Option<&str>, wanted: &str| has_length(&LibraryEntry {
            item: SeriesItem { chapter: chapter.map(Into::into), ..Default::default() }, tracking: Tracking::default(),
            updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        }, wanted);
        assert_eq!([long(Some("25.5"), "up 25"), long(Some("25"), "up 25"), long(Some("101"), "over 100"), long(None, "up 25"), long(None, ""), long(Some("20240131"), "over 100")], [false, true, true, false, true, false]);
    }

    #[test]
    fn score_counts_match_their_filters() {
        let context = FilterContext { categories: HashMap::new(), linked: HashMap::new(), downloaded: HashSet::new(), last_read_times: HashMap::new(), saved_filters: HashMap::new() };
        let check = |max_score: f64, scores: &[f64], expected: &[(&str, u32)]| {
            let entries: Vec<_> = scores.iter().map(|s| LibraryEntry {
                item: SeriesItem::default(), tracking: Tracking { score: Some(*s), ..Default::default() },
                updated_at: None, read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
            }).collect();
            let counts = score_breakdown(&entries.iter().collect::<Vec<_>>(), max_score);
            assert_eq!(counts.iter().map(|c| (c.name.as_str(), c.count)).collect::<Vec<_>>(), expected);
            for c in &counts {
                assert_eq!(entries.iter().filter(|e| context.matches(e, &c.filters)).count() as u32, c.count, "{c:?}");
            }
        };
        check(10.0, &[10.0, 8.0, 8.0, 3.0], &[("10", 1), ("8", 2), ("3", 1)]);
        check(10.0, &[10.0, 8.5, 8.0, 7.9], &[("10", 1), ("8–8.9", 2), ("7–7.9", 1)]);
        check(100.0, &[100.0, 89.0, 80.0, 5.0], &[("100", 1), ("80–89", 2), ("0–9", 1)]);
        check(5.0, &[5.0, 4.5, 4.0], &[("5", 1), ("4.5", 1), ("4", 1)]);
    }
}
