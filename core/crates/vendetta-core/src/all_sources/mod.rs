//! The built-in tracker: all reading sources together, with a library on this device. It is for users without a tracker, and for
//! series that their tracker doesn't know. It handles the same calls as a plugin, so the apps draw it the same way.
//!
//! Its library also lists the series of the other trackers, under the id `@tracker/id`. `resolve_series` turns such an id into the
//! tracker and its own id, and everything about a series is stored under those.

mod browsing;
mod copies;
mod library;
pub(crate) mod listed_ids;
pub(crate) mod same_series;
mod series;
mod theme;

pub(crate) use self::browsing::single_source;
pub(crate) use self::series::{latest_chapter, restarts_in_volumes, to_uploads};
use std::collections::HashMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

use crate::error::{CoreError, Result};
use crate::library::details::TrackingField;
use crate::library::{Tracking, TrackingStatus};
use crate::model::*;
use crate::sources::catalog::SourceDetails;
use crate::sources::{HiddenSources, ReadingSource, SourceLink, SourceManga, SourceBackend, SourceResults};
use crate::t;
use crate::trackers::manifest::{Account, ScoreScale, Tracker, TrackerTab, TrackingOptions};
use crate::{Vendetta, app_version};
use self::browsing::{selected_source, display_name};
use self::theme::theme;

pub const BUILT_IN: &str = "app.sources";
/// Says what to do while there are no sources, instead of the page with them.
pub(crate) const WELCOME_SECTION: &str = "welcome";

/// How many sources one request searches or updates. A search continues with the next ones when the user scrolls.
pub(crate) const SOURCES_PER_REQUEST: usize = 6;

/// The id under which the built-in library lists a series of a tracker.
pub(crate) fn listed_id(tracker: &str, series: &str) -> String {
    if tracker == BUILT_IN { series.to_owned() } else { format!("@{tracker}/{series}") }
}
pub(crate) fn listed_item(tracker: &str, item: SeriesItem) -> SeriesItem {
    SeriesItem { id: listed_id(tracker, &item.id), ..item }
}

/// The id of a source in filters and pages. With the source's id for a series behind it, it is the id of that series.
fn source_key(backend: SourceBackend, source: &str) -> String {
    format!("{}:{source}", backend.id_prefix())
}
pub(crate) fn series_id(backend: SourceBackend, source: &str, manga: &str) -> String {
    format!("{}:{manga}", source_key(backend, source))
}
pub(crate) fn parse_series_id(id: &str) -> Option<(SourceBackend, &str, &str)> {
    let mut parts = id.splitn(3, ':');
    let letter = parts.next()?;
    let backend = SourceBackend::ALL.into_iter().find(|p| p.id_prefix() == letter)?;
    Some((backend, parts.next()?, parts.next().unwrap_or_default()))
}

fn take_argument<T: DeserializeOwned>(args: &mut Value, index: usize) -> Result<T> {
    let argument = args.get_mut(index).map(Value::take).unwrap_or_default();
    serde_json::from_value(argument).map_err(CoreError::internal)
}
fn to_json(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(CoreError::internal)
}

/// Whether a series that the built-in tracker lists belongs to another tracker.
#[uniffi::export]
pub fn is_from_tracker(series: &str) -> bool {
    series.starts_with('@')
}
/// Whether the built-in tracker lists a series that belongs to this tracker.
#[uniffi::export]
pub fn is_listed_from(series: &str, tracker: &str) -> bool {
    series.strip_prefix('@').and_then(|s| s.split_once('/')).is_some_and(|(owner, _)| owner == tracker)
}

impl Vendetta {
    /// The tracker that has a series, and the id of the series there. The opposite of `listed_id`.
    pub(crate) fn resolve_series(&self, tracker: String, series: String) -> (String, String) {
        if tracker == BUILT_IN && let Some((owner, id)) = series.strip_prefix('@').and_then(|s| s.split_once('/')) {
            return (owner.to_owned(), id.to_owned());
        }
        (tracker, series)
    }
    pub(crate) fn resolve_optional_series(&self, tracker: String, series: Option<String>) -> (String, Option<String>) {
        let Some(series) = series else { return (tracker, None) };
        let (tracker, series) = self.resolve_series(tracker, series);
        (tracker, Some(series))
    }
    pub(crate) fn resolve_item(&self, tracker: String, item: SeriesItem) -> (String, SeriesItem) {
        let (tracker, id) = self.resolve_series(tracker, item.id.clone());
        (tracker, SeriesItem { id, ..item })
    }
    pub(crate) fn resolve_page(&self, tracker: String, page: PageRef) -> (String, PageRef) {
        let (tracker, id) = self.resolve_series(tracker, page.id);
        (tracker, PageRef { id, ..page })
    }
    /// The source filter of the built-in tracker also offers the other trackers.
    pub(crate) fn resolve_search(&self, tracker: String, mut filters: HashMap<String, FilterValue>) -> (String, HashMap<String, FilterValue>) {
        match selected_source(&filters).as_deref().and_then(|p| p.strip_prefix('@')) {
            Some(other) if tracker == BUILT_IN => {
                filters.remove("source");
                (other.to_owned(), filters)
            }
            _ => (tracker, filters),
        }
    }
    /// Whether a search asks several sources, which can have the same series.
    pub(crate) fn searches_many_sources(tracker: &str, filters: &HashMap<String, FilterValue>) -> bool {
        tracker == BUILT_IN && selected_source(filters).is_none()
    }
    /// Limits tracking to the statuses, scores and fields that the tracker supports.
    pub(crate) fn convert_tracking(&self, tracker: &str, tracking: Tracking) -> Result<Tracking> {
        let options = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking);
        Ok(match options {
            Some(options) => tracking.fitted_to(&options),
            None => tracking,
        })
    }
    /// The ids of the trackers that were added, then the built-in one.
    pub(crate) fn library_tracker_ids(&self) -> Result<Vec<String>> {
        // Trackers that can't be loaded are included, because their libraries are still stored.
        let comments_provider_ids: Vec<_> = self.comments_providers()?.into_iter().map(|p| p.id).collect();
        Ok(self.store.trackers()?.into_iter().map(|t| t.id).filter(|id| !comments_provider_ids.contains(id)).chain([BUILT_IN.to_owned()]).collect())
    }

    pub(crate) fn built_in_tracker(&self) -> Result<Tracker> {
        let mut theme = theme();
        theme.variants.extend(self.custom_themes()?);
        let theme_override = self.apply_selected_themes(BUILT_IN, &mut theme)?;
        use TrackingStatus::*;
        Ok(Tracker {
            id: BUILT_IN.into(),
            name: t::everything::SOURCES.get().into(),
            description: t::everything::ALL_YOUR_READING_SOURCES_IN_ONE.get().into(),
            version: app_version().to_string(),
            icon_path: None,
            tabs: vec![TrackerTab {
                id: "home".into(),
                title: t::everything::HOME.get().into(),
                icon: "home".into(),
                page: PageRef { id: "home".into(), title: Some(t::everything::SOURCES.get().into()), params: HashMap::new() },
                optional: false,
            }],
            search_placeholder: Some(t::everything::SEARCH_ALL_SOURCES.into()),
            theme,
            can_login: false,
            sign_in: crate::trackers::manifest::SignIn::Browser,
            // The library on the device needs no login.
            account: Some(Account { id: "device".into(), name: t::everything::THIS_DEVICE.get().into(), avatar: None }),
            tracking: Some(TrackingOptions {
                statuses: vec![Reading, Planned, Completed, Rereading, OnHold, Dropped],
                score: Some(ScoreScale { min: 0.0, max: 10.0, step: 0.5 }),
                keeps: vec![TrackingField::StartedAt, TrackingField::FinishedAt, TrackingField::Rereads],
                ..Default::default()
            }),
            theme_override,
            is_built_in: true,
            leading_filter: Some("source".into()),
        })
    }

    // Sources

    /// Returns a function that says why the user's settings hide a source, or `None` if they show it.
    pub(crate) fn source_visibility(&self) -> Result<impl Fn(&ReadingSource) -> Option<HiddenSources> + use<>> {
        let options = self.app_options()?;
        let allows_mature = self.allows_mature_content()?;
        let mut languages = options.source_languages;
        if languages.is_empty() {
            languages = vec!["en".into(), self.locale.split(['-', '_']).next().unwrap_or("en").to_lowercase()];
        }
        let hidden = options.hidden_sources;
        Ok(move |s: &ReadingSource| {
            if hidden.contains(&s.id) || s.language != "all" && !languages.contains(&s.language) {
                Some(HiddenSources::NotSelected)
            } else {
                (s.is_mature && !allows_mature).then_some(HiddenSources::Mature)
            }
        })
    }
    /// Why no installed source is visible, or `None` if none is installed. Only for when `visible_sources` is empty.
    pub(super) async fn hidden_sources(&self) -> Result<Option<HiddenSources>> {
        let reason_to_hide = self.source_visibility()?;
        let mut reasons = vec![];
        for backend in self.source_backends()? {
            reasons.extend(self.reading_sources(backend).await?.iter().filter_map(&reason_to_hide));
        }
        // The list of sources is the better place to start if only some of them are for adults.
        Ok(reasons.iter().find(|r| **r == HiddenSources::NotSelected).or(reasons.first()).copied())
    }
    /// The sources that the user's settings show: pinned ones first, then the most used.
    pub(crate) async fn visible_sources(&self) -> Result<Vec<ReadingSource>> {
        let options = self.app_options()?;
        let reason_to_hide = self.source_visibility()?;
        let mut visible = vec![];
        let mut error = None;
        for backend in self.source_backends()? {
            match self.reading_sources(backend).await {
                Ok(sources) => visible.extend(sources),
                Err(e) => error = Some(e),
            }
        }
        visible.retain(|s| reason_to_hide(s).is_none());
        if let (true, Some(e)) = (visible.is_empty(), error) {
            return Err(e);
        }
        let mut name_counts: HashMap<String, usize> = HashMap::new();
        visible.iter().for_each(|s| *name_counts.entry(s.name.clone()).or_default() += 1);
        for s in visible.iter_mut().filter(|s| name_counts[&s.name] > 1) {
            match s.language.as_str() {
                "en" => s.name.push_str(" (EN)"),
                "all" => s.name.push_str(&format!(" ({})", t::everything::MULTILINGUAL)),
                _ => {}
            }
        }
        let mut use_counts: HashMap<String, usize> = HashMap::new();
        for tracker in self.library_tracker_ids()? {
            for (_, link) in self.store.all_source_links(&tracker)? {
                *use_counts.entry(source_key(link.backend, &link.source)).or_default() += 1;
            }
        }
        visible.sort_by_key(|s| {
            let pinned_index = options.pinned_sources.iter().position(|id| *id == s.id).unwrap_or(usize::MAX);
            (pinned_index, std::cmp::Reverse(use_counts.get(&source_key(s.backend, &s.id)).copied().unwrap_or(0)))
        });
        Ok(visible)
    }
    /// Finds hidden sources too, because links to them still open.
    async fn find_source(&self, key: &str) -> Result<ReadingSource> {
        let not_installed = || CoreError::plugin(t::everything::THIS_SOURCE_ISNT_INSTALLED_ANYMORE.get());
        let (backend, id, _) = parse_series_id(key).ok_or_else(not_installed)?;
        self.reading_sources(backend).await?.into_iter().find(|s| s.id == id).ok_or_else(not_installed)
    }

    /// Turns results into items, and caches their links: a source needs its own `detail` back to load a series.
    fn save_and_list_items(&self, source: &ReadingSource, results: Vec<SourceManga>, shows_source_name: bool) -> Result<Vec<SeriesItem>> {
        let rows: Vec<_> = results.into_iter().map(|m| {
            let link = source.link(m);
            (series_id(link.backend, &link.source, &link.manga), link)
        }).collect();
        self.store.cache_source_links(&rows)?;
        Ok(rows.into_iter().map(|(id, link)| SeriesItem {
            id,
            title: link.title,
            cover: link.cover,
            subtitle: shows_source_name.then(|| display_name(source)),
            mature: source.is_mature,
            ..Default::default()
        }).collect())
    }

    /// The series that a page of the source's website is about. Some sources find a series when its url is searched, and most use
    /// the path of the url as the id of the series.
    pub(crate) async fn find_source_series_by_url(&self, source: &ReadingSource, url: &Url) -> Result<Option<String>> {
        let provider = self.provider(source.backend)?;
        let path = url.query().map_or_else(|| url.path().to_owned(), |q| format!("{}?{q}", url.path()));
        let manga = match provider.search_with_filters(&source.id, url.as_str(), &[], 1).await {
            Ok(SourceResults { mut items, has_more: false }) if items.len() == 1 => items.pop(),
            Err(e @ (CoreError::Network { .. } | CoreError::Cancelled)) => return Err(e),
            _ => {
                let detail = serde_json::json!({ "url": path, "title": "" }).to_string();
                let link = SourceLink { backend: source.backend, source: source.id.clone(), source_name: source.name.clone(), manga: path, title: String::new(), cover: None, detail: Some(detail) };
                // Every page has a title, but only a series has chapters.
                match provider.fetch_details(&link).await {
                    Ok(SourceDetails { link, .. }) if !link.title.is_empty() && provider.fetch_chapters(&link).await.is_ok_and(|c| !c.is_empty()) =>
                        Some(SourceManga { id: link.manga, title: link.title, cover: link.cover, detail: link.detail }),
                    _ => None,
                }
            }
        };
        Ok(self.save_and_list_items(source, manga.into_iter().collect(), false)?.pop().map(|i| i.id))
    }

    /// The link to the source that the series was found on.
    pub(crate) fn original_link(&self, series: &str) -> Result<SourceLink> {
        if let Some(link) = self.store.cached_source_link(series)? {
            return Ok(link);
        }
        let (backend, source, manga) = parse_series_id(series).ok_or_else(|| CoreError::plugin(t::everything::THIS_SERIES_ISNT_FROM_A_READING.get()))?;
        let entry = self.store.entry(BUILT_IN, series)?;
        let title = entry.map(|e| e.item.title).unwrap_or_default();
        let detail = (backend == SourceBackend::Device).then(|| serde_json::json!({ "url": manga, "title": title }).to_string());
        let source_name = match backend {
            SourceBackend::Device | SourceBackend::Server => String::new(),
            SourceBackend::LocalFiles => t::files::FILES.get().to_owned(),
            SourceBackend::MediaServer => self.servers()?.into_iter().find(|s| s.id == source).map(|s| s.name).unwrap_or_default(),
        };
        Ok(SourceLink { backend, source: source.to_owned(), source_name, manga: manga.to_owned(), title, cover: None, detail })
    }
    /// The link that is read from. The user can choose another source than the original one.
    fn preferred_link(&self, series: &str) -> Result<SourceLink> {
        self.store.source_links(BUILT_IN, series)?.into_iter().next().map_or_else(|| self.original_link(series), Ok)
    }

    /// Handles a call that would go to a plugin for any other tracker.
    pub(crate) async fn handle_call(&self, path: &str, mut args: Value) -> Result<Value> {
        match path {
            "page" => {
                let page: PageRef = take_argument(&mut args, 0)?;
                to_json(if page.id == "source" { self.source_page(&page).await? } else { self.home_page().await? })
            }
            "section" => {
                let (page, section) = (take_argument(&mut args, 0)?, take_argument(&mut args, 1)?);
                let (selected, cursor) = (take_argument(&mut args, 2)?, take_argument(&mut args, 3)?);
                to_json(self.fetch_source_section(page, section, selected, cursor).await?)
            }
            "series" => to_json(self.fetch_series_page(take_argument(&mut args, 0)?).await?),
            "chapters" => to_json(self.fetch_uploads(take_argument(&mut args, 0)?).await?),
            "search.filters" => to_json(self.source_filters(&HashMap::new()).await?),
            "search.query" => to_json(self.search_sources(take_argument(&mut args, 0)?, take_argument(&mut args, 1)?, take_argument(&mut args, 2)?).await?),
            optional if optional.ends_with('?') => Ok(Value::Null),
            _ => Err(CoreError::internal(format!("the built-in tracker has no {path}"))),
        }
    }
}

pub(crate) fn empty_section(id: &str) -> Section {
    Section { id: id.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_ids_round_trip() {
        let id = series_id(SourceBackend::Device, "42", "/m/a:b?c=d");
        assert_eq!(parse_series_id(&id), Some((SourceBackend::Device, "42", "/m/a:b?c=d")));
        assert_eq!(parse_series_id("abc"), None);
        let listed = listed_id("app.one", "7/a");
        assert!(is_from_tracker(&listed) && is_listed_from(&listed, "app.one"));
        assert!(!is_listed_from(&listed, "app") && !is_listed_from("7", "app.one"));
    }
}
