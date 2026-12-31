//! The home page, the pages of single sources, and the search in all sources.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::{Either, select};
use futures_util::stream::{FuturesUnordered, StreamExt};

use crate::log::LogArea;
use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::model::*;
use crate::sources::catalog::{FilterChange, SourceFilter, SourceListing, filter_changes, missing_choices, to_app_filters};
use crate::sources::chapter_matching::comparison_key;
use crate::sources::{ReadingSource, SourceResults, title_similarity};
use crate::t;
use super::*;

/// How many sources get a rail on the home page. The row above the rails has all sources.
pub(super) const MAX_HOME_RAILS: usize = 12;

/// The filter that limits the search to some sources, or leaves some out.
const SOURCES_FILTER: &str = "sources";

/// Options of the source filter besides single sources, whose keys always have a colon.
const PINNED_SOURCES: &str = "pinned";
const EVERY_SOURCE: &str = "all";

/// How long a search waits for sources.
pub(super) const SOURCE_TIMEOUT: Duration = Duration::from_secs(15);

/// How long a search waits before it requests the filters of a source again.
const FILTERS_DELAY: Duration = Duration::from_secs(2);

/// How long a search waits for the other sources after the first results. Slower sources are searched again after all others.
pub(super) const TIMEOUT_AFTER_FIRST_RESULT: Duration = Duration::from_millis(1500);

impl Vendetta {
    pub(super) async fn fetch_raw_filters(&self, source: &ReadingSource) -> Result<Vec<SourceFilter>> {
        // Not cached: some extensions add more filters after they have connected to their site.
        self.provider(source.backend)?.fetch_filters(&source.id).await
    }
    pub(crate) async fn source_filters(&self, chosen: &HashMap<String, FilterValue>) -> Result<Vec<Filter>> {
        let sources = self.visible_sources().await?;
        let option = |id: &str, title: &str| FilterOption { id: id.into(), title: title.into(), group: None };
        let (all_title, pinned_title) = (t::everything::ALL_SOURCES.get(), t::everything::PINNED_SOURCES.get());
        let settings = self.app_options()?;
        // The first option is the default from the settings, the second one applies to this search only.
        let mut options = match (sources.iter().any(|s| settings.pinned_sources.contains(&s.id)), settings.searches_pinned_only) {
            (false, _) => vec![option("", all_title)],
            (true, false) => vec![option("", all_title), option(PINNED_SOURCES, pinned_title)],
            (true, true) => vec![option("", pinned_title), option(EVERY_SOURCE, all_title)],
        };
        options.extend(sources.iter().map(|s| FilterOption { id: source_key(s.backend, &s.id), title: display_name(s), group: None }));
        for t in self.trackers()?.into_iter().filter(|t| !t.is_built_in) {
            options.push(FilterOption { id: format!("@{}", t.id), title: t.name, group: None });
        }
        let selected = selected_source(chosen);
        let mut filters = vec![];
        if let Some(tracker) = selected.as_deref().and_then(|p| p.strip_prefix('@')) {
            filters = self.fetch_plugin_filters(tracker).await?;
        } else if let Some(selected) = &selected {
            let source = self.find_source(selected).await?;
            if !options.iter().any(|o| &o.id == selected) {
                options.push(FilterOption { id: selected.clone(), title: display_name(&source), group: None });
            }
            match self.fetch_raw_filters(&source).await {
                Ok(raw) => filters = to_app_filters(&raw),
                Err(e) => filters.push(Filter::Note { text: t::everything::filters_failed(e, &source.name) }),
            }
        } else if sources.len() > 2 {
            let options = sources.iter().map(|s| FilterOption { id: source_key(s.backend, &s.id), title: display_name(s), group: None }).collect();
            filters.push(Filter::MultiSelect { id: SOURCES_FILTER.into(), title: t::everything::SOURCES.get().into(), options, can_exclude: true });
        }
        filters.insert(0, Filter::Select { id: "source".into(), title: t::everything::SOURCE.get().into(), options });
        Ok(filters)
    }
    pub(super) async fn home_page(&self) -> Result<Page> {
        let section = |id: &str, component| Section { component: Some(component), ..empty_section(id) };
        let rail = |id: &str, title: &str, show| Section { title: Some(title.into()), ..section(id, Component::library(show)) };
        let mut sections = vec![
            rail("new", t::everything::NEW_CHAPTERS.get(), LibraryRailKind::NewChapters),
            rail("history", t::everything::CONTINUE_READING.get(), LibraryRailKind::History),
            rail("left-alone", t::everything::PICK_UP_AGAIN.get(), LibraryRailKind::Inactive),
        ];
        let sources = self.visible_sources().await?;
        if sources.is_empty() {
            let button = |title: &str, icon: &str, prominent, action| ActionButton { title: title.into(), icon: Some(icon.into()), prominent, action };
            let has_tracker = !self.installed_plugins(crate::PluginKind::Tracker)?.is_empty();
            let (title, text, buttons) = if let Some(reason) = self.hidden_sources().await? {
                let action = match reason {
                    HiddenSources::NotSelected => Action::OpenSources,
                    HiddenSources::Mature => Action::OpenMatureContentSetting,
                };
                (t::everything::ALL_SOURCES_ARE_HIDDEN, reason.explanation(), vec![ActionButton { title: reason.button(), icon: None, prominent: true, action }])
            } else if has_tracker {
                (t::everything::NO_SOURCES_YET, t::everything::ADD_SOURCES_TO_SEARCH_AND_READ.into(), vec![button(t::everything::ADD_SOURCES.get(), "plus", true, Action::OpenSources)])
            } else {
                let buttons = vec![button(t::everything::ADD_A_TRACKER.get(), "plus", true, Action::AddTracker), button(t::everything::ADD_SOURCES.get(), "plus", false, Action::OpenSources)];
                (t::everything::WELCOME_TO_VENDETTA, t::everything::A_TRACKER_FINDS_NEW_SERIES_AND.into(), buttons)
            };
            sections.push(section(WELCOME_SECTION, Component::Text(TextSet {
                title: Some(title.into()),
                text,
                icon: Some("book".into()),
                layout: TextLayout::Page,
                ..Default::default()
            })));
            sections.push(section("start", Component::buttons(buttons)));
            return Ok(Page { title: Some(t::everything::SOURCES.get().into()), tabs: vec![], sections, follow: None });
        }
        let chips = sources.iter().map(source_chip).collect();
        sections.push(section("sources", Component::Chips(ChipSet { groups: vec![ChipGroup { chips, ..Default::default() }], layout: ChipLayout::Row, limit: None })));
        sections.extend(sources.iter().take(MAX_HOME_RAILS).map(|s| Section {
            title: Some(display_name(s)),
            see_all: Some(open_source_action(s)),
            placeholder: Some(Component::series(SeriesLayout::Rail, vec![])),
            ..empty_section(&source_key(s.backend, &s.id))
        }));
        Ok(Page { title: Some(t::everything::SOURCES.get().into()), tabs: vec![], sections, follow: None })
    }
    pub(super) async fn source_page(&self, page: &PageRef) -> Result<Page> {
        let id = page.params.get("source").cloned().unwrap_or_default();
        let source = self.find_source(&id).await?;
        let option = |id: &str, title: &str| Choice { id: id.into(), title: title.into() };
        let mut options = vec![match source.backend {
            SourceBackend::Device | SourceBackend::Server => option("popular", t::everything::POPULAR.get()),
            // Files and servers don't count views, so there is no "Popular".
            SourceBackend::LocalFiles | SourceBackend::MediaServer => option("popular", t::library::ALL.get()),
        }];
        if source.has_latest {
            options.push(option("latest", t::everything::LATEST.get()));
        }
        let filters = HashMap::from([("source".to_owned(), FilterValue::Select { value: id })]);
        let search = ActionButton {
            title: t::everything::SEARCH_AND_FILTER.get().into(),
            icon: Some("search".into()),
            prominent: false,
            action: Action::OpenSearch { query: String::new(), filters },
        };
        Ok(Page {
            title: Some(source.name.clone()),
            tabs: vec![],
            sections: vec![
                Section { component: Some(Component::buttons(vec![search])), ..empty_section("search") },
                Section {
                    selectors: if options.len() > 1 { vec![Selector { id: "list".into(), options, selected: None, style: SelectorStyle::Tabs }] } else { vec![] },
                    placeholder: Some(Component::series(SeriesLayout::Grid, vec![])),
                    endless: true,
                    ..empty_section("list")
                },
            ],
            follow: None,
        })
    }
    pub(super) async fn fetch_source_section(&self, page: PageRef, section: String, selected: HashMap<String, String>, cursor: Option<String>) -> Result<SectionContent> {
        let is_list = page.id == "source";
        let source = self.find_source(if is_list { page.params.get("source").map_or("", String::as_str) } else { &section }).await?;
        let listing = if selected.get("list").is_some_and(|l| l == "latest") { SourceListing::Latest } else { SourceListing::Popular };
        let page_index = page_number(&cursor);
        let results = self.provider(source.backend)?.fetch_listing(&source.id, listing, page_index).await?;
        let next = next_cursor(&results, page_index).filter(|_| is_list);
        let items = self.save_and_list_items(&source, results.items, false)?;
        Ok(SectionContent::new(Component::series(if is_list { SeriesLayout::Grid } else { SeriesLayout::Rail }, items), next))
    }
    /// The changes for the chosen filters, and the names of those that the source doesn't have.
    async fn fetch_filter_changes(&self, source: &ReadingSource, chosen: &HashMap<String, FilterValue>, can_wait: bool) -> Result<(Vec<FilterChange>, Vec<String>)> {
        let mut filters = self.fetch_raw_filters(source).await?;
        // Some extensions only know all of their filters once their site has answered.
        if can_wait && !missing_choices(&to_app_filters(&filters), chosen).is_empty() {
            futures_timer::Delay::new(FILTERS_DELAY).await;
            filters = self.fetch_raw_filters(source).await?;
        }
        Ok((filter_changes(&filters, chosen), missing_choices(&to_app_filters(&filters), chosen)))
    }
    /// The sources that a search in several sources asks.
    async fn sources_to_search(&self, filters: &HashMap<String, FilterValue>) -> Result<Vec<ReadingSource>> {
        let mut sources = self.visible_sources().await?;
        let options = self.app_options()?;
        let (include, exclude) = match filters.get(SOURCES_FILTER) {
            Some(FilterValue::MultiSelect { include, exclude }) => (include.as_slice(), exclude.as_slice()),
            _ => (&[][..], &[][..]),
        };
        let searches_pinned_only = match filters.get("source") {
            Some(FilterValue::Select { value }) if value == PINNED_SOURCES => true,
            Some(FilterValue::Select { value }) if value == EVERY_SOURCE => false,
            _ => options.searches_pinned_only,
        };
        // A choice that would leave no source has no effect. The sources may have been removed or unpinned since then.
        let mut limit = |is_searched: &dyn Fn(&ReadingSource) -> bool| {
            let has_some = sources.iter().any(is_searched);
            if has_some {
                sources.retain(is_searched);
            }
            has_some
        };
        if !limit(&|s| include.contains(&source_key(s.backend, &s.id))) && searches_pinned_only {
            limit(&|s| options.pinned_sources.contains(&s.id));
        }
        limit(&|s| !exclude.contains(&source_key(s.backend, &s.id)));
        Ok(sources)
    }
    async fn search_selected_source(&self, selected: &str, query: &str, filters: &HashMap<String, FilterValue>, cursor: &Option<String>) -> Result<SearchResults> {
        let source = self.find_source(selected).await?;
        let provider = self.provider(source.backend)?;
        let number = page_number(cursor);
        let (changes, missing) = if filters.len() > 1 { self.fetch_filter_changes(&source, filters, number == 1).await? } else { Default::default() };
        let note = (number == 1 && !missing.is_empty()).then(|| t::everything::filters_not_found(missing.join(", ")));
        let results = if query.is_empty() && changes.is_empty() {
            provider.fetch_listing(&source.id, SourceListing::Popular, number).await?
        } else {
            provider.search_with_filters(&source.id, query, &changes, number).await?
        };
        let cursor = next_cursor(&results, number);
        Ok(SearchResults { items: self.save_and_list_items(&source, results.items, false)?, cursor, note, ..Default::default() })
    }
    /// Searches several sources, given by their index. Once one has found something, the others get little time, unless they were too slow before.
    async fn search_at_once(&self, sources: &[ReadingSource], indices: &[usize], query: &str, is_retry: bool) -> HashMap<usize, Result<SourceResults>> {
        let mut searches: FuturesUnordered<_> = indices.iter().map(|&i| {
            let s = &sources[i];
            async move { (i, self.search_source(s.backend, s.id.clone(), query.to_owned(), 1).await) }
        }).collect();
        let mut timeout = futures_timer::Delay::new(SOURCE_TIMEOUT);
        let mut responses = HashMap::new();
        let mut has_results = false;
        while let Either::Left((Some((i, response)), _)) = select(searches.next(), &mut timeout).await {
            if !has_results && !is_retry && response.as_ref().is_ok_and(|a| !a.items.is_empty()) {
                has_results = true;
                timeout.reset(TIMEOUT_AFTER_FIRST_RESULT);
            }
            responses.insert(i, response);
        }
        responses
    }
    pub(super) async fn search_sources(&self, query: String, filters: HashMap<String, FilterValue>, cursor: Option<String>) -> Result<SearchResults> {
        let query = query.trim();
        if let Some(selected) = selected_source(&filters) {
            return self.search_selected_source(&selected, query, &filters, &cursor).await;
        }

        let sources = self.sources_to_search(&filters).await?;
        if sources.is_empty() {
            return Err(CoreError::NoSources { hidden: self.hidden_sources().await? });
        }
        // The cursor has the index of the next source, then those of the sources that were too slow.
        let mut indices = cursor.as_deref().unwrap_or("0").split(',').filter_map(|p| p.parse::<usize>().ok());
        let start = indices.next().unwrap_or(0).min(sources.len());
        let mut slow_indices: Vec<usize> = indices.filter(|p| *p < sources.len()).collect();
        let is_retry = start == sources.len();
        let next = sources.len().min(start + SOURCES_PER_REQUEST);
        let batch: Vec<usize> = if is_retry { slow_indices.drain(..slow_indices.len().min(SOURCES_PER_REQUEST)).collect() } else { (start..next).collect() };

        let mut responses = self.search_at_once(&sources, &batch, query, is_retry).await;
        let has_results = !is_retry && responses.values().any(|r| r.as_ref().is_ok_and(|a| !a.items.is_empty()));
        let (mut results, mut last_error, mut has_response) = (vec![], None, false);
        let mut failed_names = vec![];
        let mut wanted_check: Option<WantedCheck> = None;
        for i in batch {
            let source = &sources[i];
            let response = match responses.remove(&i) {
                Some(response) => response,
                None if has_results => {
                    slow_indices.push(i);
                    continue;
                }
                None => Err(CoreError::plugin(t::everything::IT_TOOK_TOO_LONG_TO_ANSWER.get())),
            };
            match response {
                Ok(page) => {
                    has_response = true;
                    results.push(self.save_and_list_items(source, page.items, true)?);
                }
                Err(e) => {
                    self.platform.log_warning(LogArea::Sources, format!("{} couldn't be searched: {}", source.name, e.log_text()));
                    if let CoreError::Challenge { url } = &e {
                        wanted_check = WantedCheck::join(wanted_check, Some(WantedCheck { sources: vec![display_name(source)], url: url.clone() }));
                    } else {
                        failed_names.push(display_name(source));
                    }
                    // The user can do something about a check.
                    if !matches!(last_error, Some(CoreError::Challenge { .. })) {
                        last_error = Some(e);
                    }
                }
            }
        }
        let cursor = (next < sources.len() || !slow_indices.is_empty())
            .then(|| [next].iter().chain(&slow_indices).map(usize::to_string).collect::<Vec<_>>().join(","));
        // Without a connection the other sources would fail as well.
        if let (false, Some(e)) = (has_response, last_error)
            && (cursor.is_none() || matches!(e, CoreError::Network { is_offline: true, .. }))
        {
            return Err(e);
        }
        let items = take_turns(results, query);
        let note = (!failed_names.is_empty()).then(|| t::everything::couldnt_search(failed_names.join(", ")));
        Ok(SearchResults { items, cursor, note, wanted_check, ..Default::default() })
    }
}

/// The first result of each source, then the second, and so on. Better matching titles come first.
fn take_turns(results: Vec<Vec<SeriesItem>>, query: &str) -> Vec<SeriesItem> {
    let longest = results.iter().map(Vec::len).max().unwrap_or(0);
    let mut lists: Vec<_> = results.into_iter().map(Vec::into_iter).collect();
    let mut items: Vec<SeriesItem> = (0..longest).flat_map(|_| lists.iter_mut().filter_map(Iterator::next).collect::<Vec<_>>()).collect();
    if !query.is_empty() {
        let titles = [query.to_owned()];
        items.sort_by_key(|i| std::cmp::Reverse(title_similarity(&i.title, &titles)));
    }
    items
}

/// The name with the language, because sources often have one version per language under the same name.
pub(super) fn display_name(s: &ReadingSource) -> String {
    if matches!(s.language.as_str(), "all" | "en" | "") { s.name.clone() } else { format!("{} ({})", s.name, s.language.to_uppercase()) }
}

/// A chip with the name and logo of the source that opens its page. Local files get an icon.
pub(super) fn source_chip(s: &ReadingSource) -> Chip {
    let icon = (s.backend == SourceBackend::LocalFiles).then(|| "folder".into());
    Chip { text: display_name(s), icon, image: s.icon.clone(), action: Some(open_source_action(s)), ..Default::default() }
}

pub(super) fn open_source_action(s: &ReadingSource) -> Action {
    let params = HashMap::from([("source".to_owned(), source_key(s.backend, &s.id))]);
    Action::OpenPage { page: PageRef { id: "source".into(), title: Some(s.name.clone()), params } }
}

pub(super) fn selected_source(filters: &HashMap<String, FilterValue>) -> Option<String> {
    match filters.get("source") {
        Some(FilterValue::Select { value }) if !["", PINNED_SOURCES, EVERY_SOURCE].contains(&value.as_str()) => Some(value.clone()),
        _ => None,
    }
}

/// The only source that a search asks, chosen in either of the two filters.
pub(crate) fn single_source(leading_filter: &str, filters: &HashMap<String, FilterValue>) -> Option<String> {
    let of_several = || match filters.get(SOURCES_FILTER) {
        Some(FilterValue::MultiSelect { include, .. }) if include.len() == 1 => include.first().cloned(),
        _ => None,
    };
    if leading_filter == "source" { selected_source(filters).or_else(of_several) } else { None }
}

/// Searches a source for a genre: with the source's filter if it has one for the genre, otherwise with the genre as the query.
pub(super) fn genre_search_action(source: &str, filters: &[Filter], genre: &str) -> Action {
    let mut filter_values = HashMap::from([("source".to_owned(), FilterValue::Select { value: source.to_owned() })]);
    let is_genre = |o: &&FilterOption| comparison_key(&o.title) == comparison_key(genre);
    let genre_filter = filters.iter().find_map(|f| match f {
        Filter::MultiSelect { id, options, .. } => options.iter().find(is_genre).map(|o| (id.clone(), FilterValue::MultiSelect { include: vec![o.id.clone()], exclude: vec![] })),
        Filter::Select { id, options, .. } => options.iter().find(is_genre).map(|o| (id.clone(), FilterValue::Select { value: o.id.clone() })),
        _ => None,
    });
    let query = if genre_filter.is_some() { String::new() } else { genre.to_owned() };
    filter_values.extend(genre_filter);
    Action::OpenSearch { query, filters: filter_values }
}

/// Sources count pages from 1.
pub(super) fn page_number(cursor: &Option<String>) -> u32 {
    cursor.as_deref().and_then(|c| c.parse().ok()).unwrap_or(1)
}

pub(super) fn next_cursor(results: &SourceResults, page: u32) -> Option<String> {
    (results.has_more && !results.items.is_empty()).then(|| (page + 1).to_string())
}
