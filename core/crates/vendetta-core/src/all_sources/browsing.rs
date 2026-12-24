//! The home page, single sources and searching all of them.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::{Either, select};
use futures_util::stream::{FuturesUnordered, StreamExt};

use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::model::*;
use crate::sources::catalogue::{Listing, RawFilter, changes, shown};
use crate::sources::matching::words;
use crate::sources::{ReadingSource, SourceResults, likeness};
use crate::t;
use super::*;

/// Rails on the first page. All sources are in the row above them.
pub(super) const RAILS: usize = 12;

/// One slow source doesn't hold up the others for longer.
pub(super) const PATIENCE: Duration = Duration::from_secs(15);

/// What the others get once there is something to show. Whoever takes longer is asked again when the reader has seen the rest.
pub(super) const GRACE: Duration = Duration::from_millis(1500);

impl Vendetta {
    pub(super) async fn raw_filters(&self, source: &ReadingSource) -> Result<Vec<RawFilter>> {
        // Not kept: some extensions fill in more once they have reached their site.
        self.provider(source.place)?.filters(&source.id).await
    }
    pub(crate) async fn source_filters(&self, chosen: &HashMap<String, FilterValue>) -> Result<Vec<Filter>> {
        let sources = self.all_sources().await?;
        let mut options = vec![FilterOption { id: String::new(), title: t::everything::ALL_SOURCES.get().into(), group: None }];
        options.extend(sources.iter().map(|s| FilterOption { id: key(s.place, &s.id), title: title(s), group: None }));
        for t in self.trackers()?.into_iter().filter(|t| !t.is_built_in) {
            options.push(FilterOption { id: format!("@{}", t.id), title: t.name, group: None });
        }
        let picked = picked_source(chosen);
        let mut all = vec![];
        if let Some(other) = picked.as_deref().and_then(|p| p.strip_prefix('@')) {
            all = self.plugin_filters(other).await?;
        } else if let Some(picked) = &picked {
            let source = self.source(picked).await?;
            if !options.iter().any(|o| &o.id == picked) {
                options.push(FilterOption { id: picked.clone(), title: title(&source), group: None });
            }
            match self.raw_filters(&source).await {
                Ok(raw) => all = shown(&raw),
                Err(e) => all.push(Filter::Note { text: t::everything::filters_failed(e, &source.name) }),
            }
        }
        all.insert(0, Filter::Select { id: "source".into(), title: t::everything::SOURCE.get().into(), options });
        Ok(all)
    }
    pub(super) async fn home(&self) -> Result<Page> {
        let section = |id: &str, component| Section { component: Some(component), ..empty(id) };
        let rail = |id: &str, title: &str, show| Section { title: Some(title.into()), ..section(id, Component::library(show)) };
        let mut sections = vec![
            rail("new", t::everything::NEW_CHAPTERS.get(), LibraryRailKind::NewChapters),
            rail("history", t::everything::CONTINUE_READING.get(), LibraryRailKind::History),
        ];
        let sources = self.all_sources().await?;
        if sources.is_empty() {
            let has_tracker = !self.installed(crate::PluginKind::Tracker)?.is_empty();
            let button = |title: &str, icon: &str, prominent, action| ActionButton { title: title.into(), icon: Some(icon.into()), prominent, action };
            let text = if has_tracker {
                t::everything::ADD_SOURCES_TO_SEARCH_AND_READ.get()
            } else {
                t::everything::A_TRACKER_FINDS_NEW_SERIES_AND.get()
            };
            sections.push(section("welcome", Component::Text(TextSet {
                title: Some(if has_tracker { t::everything::NO_SOURCES_YET.get() } else { t::everything::WELCOME_TO_VENDETTA.get() }.into()),
                text: text.into(),
                icon: Some("book".into()),
                layout: TextLayout::Page,
                ..Default::default()
            })));
            let mut buttons = vec![button(t::everything::ADD_SOURCES.get(), "plus", has_tracker, Action::OpenSources)];
            if !has_tracker {
                buttons.insert(0, button(t::everything::ADD_A_TRACKER.get(), "plus", true, Action::AddTracker));
            }
            sections.push(section("start", Component::buttons(buttons)));
            return Ok(Page { title: Some(t::everything::SOURCES.get().into()), tabs: vec![], sections });
        }
        let chips = sources.iter().map(chip).collect();
        sections.push(section("sources", Component::Chips(ChipSet { groups: vec![ChipGroup { title: None, chips }], layout: ChipLayout::Row, limit: None })));
        sections.extend(sources.iter().take(RAILS).map(|s| Section {
            title: Some(title(s)),
            see_all: Some(open(s)),
            placeholder: Some(Component::series(SeriesLayout::Rail, vec![])),
            ..empty(&key(s.place, &s.id))
        }));
        Ok(Page { title: Some(t::everything::SOURCES.get().into()), tabs: vec![], sections })
    }
    pub(super) async fn source_page(&self, page: &PageRef) -> Result<Page> {
        let id = page.params.get("source").cloned().unwrap_or_default();
        let source = self.source(&id).await?;
        let choice = |id: &str, title: &str| Choice { id: id.into(), title: title.into() };
        let mut options = vec![match source.place {
            SourcePlace::Device | SourcePlace::Server => choice("popular", t::everything::POPULAR.get()),
            // Nobody counts there.
            SourcePlace::Files | SourcePlace::Komga => choice("popular", t::library::ALL.get()),
        }];
        if source.has_latest {
            options.push(choice("latest", t::everything::LATEST.get()));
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
                Section { component: Some(Component::buttons(vec![search])), ..empty("search") },
                Section {
                    selectors: if options.len() > 1 { vec![Selector { id: "list".into(), options, selected: None, style: SelectorStyle::Tabs }] } else { vec![] },
                    placeholder: Some(Component::series(SeriesLayout::Grid, vec![])),
                    endless: true,
                    ..empty("list")
                },
            ],
        })
    }
    pub(super) async fn source_section(&self, page: PageRef, section: String, selected: HashMap<String, String>, cursor: Option<String>) -> Result<SectionContent> {
        let is_list = page.id == "source";
        let source = self.source(if is_list { page.params.get("source").map_or("", String::as_str) } else { &section }).await?;
        let listing = if selected.get("list").is_some_and(|l| l == "latest") { Listing::Latest } else { Listing::Popular };
        let number = page_number(&cursor);
        let found = self.provider(source.place)?.list(&source.id, listing, number).await?;
        let next = next_page(&found, number).filter(|_| is_list);
        let items = self.items(&source, found.items, false)?;
        Ok(SectionContent {
            component: Component::series(if is_list { SeriesLayout::Grid } else { SeriesLayout::Rail }, items),
            cursor: next,
        })
    }
    pub(super) async fn search_sources(&self, query: String, filters: HashMap<String, FilterValue>, cursor: Option<String>) -> Result<SearchResults> {
        let query = query.trim();
        if let Some(picked) = picked_source(&filters) {
            let source = self.source(&picked).await?;
            let provider = self.provider(source.place)?;
            let changes = if filters.len() > 1 { changes(&self.raw_filters(&source).await?, &filters) } else { vec![] };
            let number = page_number(&cursor);
            let found = if query.is_empty() && changes.is_empty() {
                provider.list(&source.id, Listing::Popular, number).await?
            } else {
                provider.find(&source.id, query, &changes, number).await?
            };
            let cursor = next_page(&found, number);
            return Ok(SearchResults { items: self.items(&source, found.items, false)?, cursor, note: None });
        }

        let sources = self.all_sources().await?;
        if sources.is_empty() {
            let note = Some(t::everything::NO_SOURCES_NOTE.into());
            return Ok(SearchResults { items: vec![], cursor: None, note });
        }
        // The next source to ask, then those that were too slow before.
        let mut places = cursor.as_deref().unwrap_or("0").split(',').filter_map(|p| p.parse::<usize>().ok());
        let start = places.next().unwrap_or(0).min(sources.len());
        let mut slow: Vec<usize> = places.filter(|p| *p < sources.len()).collect();
        let asks_again = start == sources.len();
        let next = sources.len().min(start + AT_ONCE);
        let now: Vec<usize> = if asks_again { slow.drain(..slow.len().min(AT_ONCE)).collect() } else { (start..next).collect() };

        let mut searches: FuturesUnordered<_> = now.iter().map(|&i| {
            let s = &sources[i];
            async move { (i, self.search_source(s.place, s.id.clone(), query.to_owned(), 1).await) }
        }).collect();
        let mut wait = futures_timer::Delay::new(PATIENCE);
        let mut answers = HashMap::new();
        let mut has_some = false;
        while let Either::Left((Some((i, answer)), _)) = select(searches.next(), &mut wait).await {
            if !has_some && !asks_again && answer.as_ref().is_ok_and(|a| !a.items.is_empty()) {
                has_some = true;
                wait.reset(GRACE);
            }
            answers.insert(i, answer);
        }
        drop(searches);

        let (mut found, mut failure, mut answered) = (vec![], None, false);
        let mut failed = vec![];
        for i in now {
            let source = &sources[i];
            let answer = match answers.remove(&i) {
                Some(answer) => answer,
                None if has_some => {
                    slow.push(i);
                    continue;
                }
                None => Err(CoreError::plugin(t::everything::IT_TOOK_TOO_LONG_TO_ANSWER.get())),
            };
            match answer {
                Ok(some) => {
                    answered = true;
                    found.push(self.items(source, some.items, true)?);
                }
                Err(e) => {
                    self.platform.log(format!("{} couldn't be searched: {e}", source.name));
                    failed.push(title(source));
                    failure = Some(e);
                }
            }
        }
        let cursor = (next < sources.len() || !slow.is_empty())
            .then(|| [next].iter().chain(&slow).map(usize::to_string).collect::<Vec<_>>().join(","));
        // Without a connection there is no point in asking the others.
        if let (false, Some(e)) = (answered, failure)
            && (cursor.is_none() || matches!(e, CoreError::Network { offline: true, .. }))
        {
            return Err(e);
        }
        // The first of each source, then the second. An exact title still goes first.
        let longest = found.iter().map(Vec::len).max().unwrap_or(0);
        let mut lists: Vec<_> = found.into_iter().map(Vec::into_iter).collect();
        let mut items: Vec<SeriesItem> = (0..longest).flat_map(|_| lists.iter_mut().filter_map(Iterator::next).collect::<Vec<_>>()).collect();
        if !query.is_empty() {
            let wanted = [query.to_owned()];
            items.sort_by_key(|i| std::cmp::Reverse(likeness(&i.title, &wanted)));
        }
        let note = (!failed.is_empty()).then(|| t::everything::couldnt_search(failed.join(", ")));
        Ok(SearchResults { items, cursor, note })
    }
}

/// Several sources can have one name in different languages.
pub(super) fn title(s: &ReadingSource) -> String {
    if matches!(s.language.as_str(), "all" | "en" | "") { s.name.clone() } else { format!("{} ({})", s.name, s.language.to_uppercase()) }
}

/// A button with its name and logo that opens it. Files have no site to take a logo from.
pub(super) fn chip(s: &ReadingSource) -> Chip {
    let icon = (s.place == SourcePlace::Files).then(|| "folder".into());
    Chip { text: title(s), icon, image: s.icon.clone(), action: Some(open(s)), ..Default::default() }
}

pub(super) fn open(s: &ReadingSource) -> Action {
    let params = HashMap::from([("source".to_owned(), key(s.place, &s.id))]);
    Action::OpenPage { page: PageRef { id: "source".into(), title: Some(s.name.clone()), params } }
}

pub(super) fn picked_source(filters: &HashMap<String, FilterValue>) -> Option<String> {
    match filters.get("source") {
        Some(FilterValue::Select { value }) if !value.is_empty() => Some(value.clone()),
        _ => None,
    }
}

/// The source's own filter for it, if it has one. Otherwise a search for the word.
pub(super) fn by_genre(source: &str, filters: &[Filter], genre: &str) -> Action {
    let mut chosen = HashMap::from([("source".to_owned(), FilterValue::Select { value: source.to_owned() })]);
    let same = |o: &&FilterOption| words(&o.title) == words(genre);
    let found = filters.iter().find_map(|f| match f {
        Filter::MultiSelect { id, options, .. } => options.iter().find(same).map(|o| (id.clone(), FilterValue::MultiSelect { include: vec![o.id.clone()], exclude: vec![] })),
        Filter::Select { id, options, .. } => options.iter().find(same).map(|o| (id.clone(), FilterValue::Select { value: o.id.clone() })),
        _ => None,
    });
    let query = if found.is_some() { String::new() } else { genre.to_owned() };
    chosen.extend(found);
    Action::OpenSearch { query, filters: chosen }
}

/// Sources count pages from 1.
pub(super) fn page_number(cursor: &Option<String>) -> u32 {
    cursor.as_deref().and_then(|c| c.parse().ok()).unwrap_or(1)
}

pub(super) fn next_page(found: &SourceResults, page: u32) -> Option<String> {
    (found.has_more && !found.items.is_empty()).then(|| (page + 1).to_string())
}
