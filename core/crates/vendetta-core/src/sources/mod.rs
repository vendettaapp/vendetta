//! Reading sources. They are optional and get linked to series one by one. Browsing a tracker never uses them.

pub(crate) mod archives;
pub(crate) mod catalog;
mod chapter_export;
pub(crate) mod chapter_lists;
pub(crate) mod chapter_matching;
mod chapter_order;
mod comic_archives;
pub(crate) mod extension_updates;
pub(crate) mod extensions;
pub(crate) mod file_names;
pub(crate) mod kavita;
pub(crate) mod komga;
pub(crate) mod local_files;
pub(crate) mod locked_chapters;
pub(crate) mod migration;
pub(crate) mod moved_pages;
pub(crate) mod problems;
pub(crate) mod health;
pub(crate) mod progress;
pub(crate) mod search;
pub(crate) mod servers;
pub(crate) mod suwayomi;

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::awaited::run_awaited;
use crate::error::{CoreError, FailedSource, Result, SourceFault};
use crate::log::{LogArea, LogOption, mark_title};
use crate::series::chapters::Chapter;
use crate::sources::catalog::{FilterChange, SourceListing, SourceFilter, SourceDetails};
use crate::sources::extensions::DeviceExtensions;
use crate::sources::local_files::LOCAL_FILES_ID;
use crate::sources::chapter_matching::{ChapterChoice, ChapterMatch, SourceChapter, match_chapter, comparison_key};
use crate::sources::progress::RemoteProgress;
use crate::store::{begin_action, now};
use crate::t;
use crate::{Vendetta, demo};

/// Something that has sources: a runtime for extensions, a server, or the local files.
#[async_trait::async_trait]
pub trait SourceProvider: Send + Sync {
    async fn check_connection(&self) -> Result<()>;
    async fn sources(&self) -> Result<Vec<ReadingSource>>;
    async fn extensions(&self, _refresh: bool) -> Result<Vec<Extension>> {
        Ok(vec![])
    }
    async fn change_extension(&self, _id: &str, _change: ExtensionChange) -> Result<()> {
        Err(extensions_unsupported())
    }
    /// The id of the extension that has this source, if an added repository offers it.
    fn extension_providing(&self, _source: &str) -> Result<Option<String>> {
        Ok(None)
    }
    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        Ok(vec![])
    }
    async fn add_repository(&self, _url: &str) -> Result<()> {
        Err(extensions_unsupported())
    }
    async fn remove_repository(&self, _url: &str) -> Result<()> {
        Err(extensions_unsupported())
    }
    async fn fetch_settings(&self, _source: &str) -> Result<Vec<SourceSetting>> {
        Ok(vec![])
    }
    async fn change_setting(&self, _source: &str, _position: u32, _value: SourceSettingValue) -> Result<Vec<SourceSetting>> {
        Err(extensions_unsupported())
    }
    /// `page` starts at 1. `query` may be empty if there are `filters`.
    async fn search_with_filters(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults>;
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults>;
    async fn fetch_filters(&self, source: &str) -> Result<Vec<SourceFilter>>;
    /// The website of the source.
    async fn website_url(&self, _source: &str) -> Result<Option<String>> {
        Ok(None)
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails>;
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>>;

    /// Returns popular series if the query is empty.
    async fn search(&self, source: &str, query: &str, page: u32) -> Result<SourceResults> {
        match query.trim() {
            "" => self.fetch_listing(source, SourceListing::Popular, page).await,
            query => self.search_with_filters(source, query, &[], page).await,
        }
    }
    /// The urls of the page images, in reading order.
    async fn fetch_pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>>;
    /// The url of the chapter on the source's website, or that of its series.
    async fn chapter_url(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>>;
    /// The progress that a server has stored, by chapter id. Chapters that were never opened are left out.
    async fn fetch_progress(&self, _link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        Ok(HashMap::new())
    }
    /// The progress of one chapter, if it was ever opened.
    async fn fetch_chapter_progress(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<RemoteProgress>> {
        Ok(self.fetch_progress(link).await?.remove(&chapter.id))
    }
    async fn save_progress(&self, _link: &SourceLink, _chapter: &SourceChapter, _progress: &RemoteProgress) -> Result<()> {
        Ok(())
    }
    /// Marks whole chapters as read or unread. Those that the server no longer has are skipped.
    async fn mark_chapters(&self, _link: &SourceLink, _chapters: &[&SourceChapter], _is_read: bool) -> Result<()> {
        Ok(())
    }
}

fn extensions_unsupported() -> CoreError {
    CoreError::internal("this backend can't run extensions")
}

/// Why the user's settings hide all installed sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum HiddenSources {
    /// They are turned off, or their language isn't selected.
    NotSelected,
    /// They are for adults only.
    Mature,
}
impl HiddenSources {
    pub(crate) fn explanation(self) -> String {
        match self {
            Self::NotSelected => t::everything::SOURCES_ARE_NOT_SELECTED,
            Self::Mature => t::everything::SOURCES_ARE_MATURE,
        }.into()
    }
    /// The title of the button that opens the page where the user can change it.
    pub(crate) fn button(self) -> String {
        match self {
            Self::NotSelected => t::sources::READING_SOURCES,
            Self::Mature => t::settings::SETTINGS,
        }.into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SourceBackend {
    /// Extensions that the app runs.
    Device,
    /// A Suwayomi server.
    #[default]
    Server,
    /// Files that the user has added.
    #[serde(rename = "files")]
    LocalFiles,
    /// Servers with the user's own comics. Each server is a source.
    #[serde(rename = "komga")]
    MediaServer,
}
impl SourceBackend {
    pub(crate) const ALL: [Self; 4] = [Self::Device, Self::Server, Self::LocalFiles, Self::MediaServer];

    /// The name in stored data. It must never change.
    pub(crate) fn stored_name(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Server => "server",
            Self::LocalFiles => "files",
            // Komga was the first kind of media server.
            Self::MediaServer => "komga",
        }
    }
    /// The first letter of the stored name. Ids of sources and series start with it.
    pub(crate) fn id_prefix(self) -> &'static str {
        &self.stored_name()[..1]
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingSource {
    pub backend: SourceBackend,
    pub id: String,
    pub name: String,
    /// BCP 47, or `all`.
    pub language: String,
    pub icon: Option<String>,
    pub has_settings: bool,
    pub is_mature: bool,
    /// Whether the source can list the latest updates.
    pub has_latest: bool,
}

impl ReadingSource {
    /// The link to a series that this source has returned.
    pub(crate) fn link(&self, manga: SourceManga) -> SourceLink {
        SourceLink { backend: self.backend, source: self.id.clone(), source_name: self.name.clone(), manga: manga.id, title: manga.title, cover: manga.cover, detail: manga.detail }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub language: String,
    pub version: String,
    pub icon: Option<String>,
    pub is_installed: bool,
    pub has_update: bool,
    /// Its repository no longer offers it.
    pub is_obsolete: bool,
    pub is_mature: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ExtensionChange {
    Install,
    Update,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ExtensionRepository {
    pub url: String,
    pub name: String,
}

/// A setting that the source's extension defines.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceSetting {
    pub position: u32,
    pub title: String,
    pub summary: Option<String>,
    pub is_enabled: bool,
    pub kind: SourceSettingKind,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SourceSettingKind {
    Toggle { is_on: bool },
    Text { value: String, hint: Option<String> },
    Choice { value: Option<String>, options: Vec<SourceSettingOption> },
    MultiChoice { values: Vec<String>, options: Vec<SourceSettingOption> },
}

#[derive(Debug, Clone, PartialEq, Deserialize, uniffi::Record)]
pub struct SourceSettingOption {
    pub value: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SourceSettingValue {
    Toggle { is_on: bool },
    Text { value: String },
    MultiChoice { values: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceManga {
    pub id: String,
    pub title: String,
    /// An `https` url, or one for `fetch_extension_image`.
    pub cover: Option<String>,
    /// Data that the provider needs to load the series. It is stored in the link.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceResults {
    pub items: Vec<SourceManga>,
    pub has_more: bool,
}

/// Links a tracker's series to the same series at a source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SourceLink {
    /// Old links have no backend: they all belong to a Suwayomi server.
    #[serde(default)]
    #[serde(rename = "place")]
    pub backend: SourceBackend,
    pub source: String,
    pub source_name: String,
    pub manga: String,
    pub title: String,
    pub cover: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChapterLookup {
    pub result: ChapterMatch,
    /// All chapters of the source, newest first.
    pub chapters: Vec<SourceChapter>,
}

/// Older chapter lists are fetched again. So is a newer one if a chapter is missing in it.
const CHAPTERS_MAX_AGE_SECONDS: i64 = 30 * 60;

#[uniffi::export]
impl Vendetta {
    /// The backends that have sources, or could have some.
    pub fn source_backends(&self) -> Result<Vec<SourceBackend>> {
        let mut backends = vec![];
        for backend in SourceBackend::ALL {
            let is_available = match backend {
                SourceBackend::Device => self.has_device_sources(),
                SourceBackend::Server | SourceBackend::MediaServer => self.has_server(backend)?,
                SourceBackend::LocalFiles => !self.store.local_series()?.is_empty(),
            };
            if is_available {
                backends.push(backend);
            }
        }
        Ok(backends)
    }

    pub async fn reading_sources(&self, place: SourceBackend) -> Result<Vec<ReadingSource>> {
        self.provider(place)?.sources().await
    }
    pub async fn extensions(&self, place: SourceBackend, refresh: bool) -> Result<Vec<Extension>> {
        self.provider(place)?.extensions(refresh).await
    }
    pub async fn change_extension(&self, place: SourceBackend, id: String, change: ExtensionChange) -> Result<()> {
        let result = self.provider(place)?.change_extension(&id, change).await;
        match &result {
            Ok(()) => self.platform.log_note(LogArea::Sources, format!("{change:?} of the source {id} is done")),
            Err(e) => self.platform.log_problem(LogArea::Sources, format!("{change:?} of the source {id} failed: {}", e.log_text())),
        }
        result?;
        // Jobs may have been waiting for this extension.
        self.store.clear_backoff(None)
    }
    pub async fn extension_repositories(&self, place: SourceBackend) -> Result<Vec<ExtensionRepository>> {
        self.provider(place)?.repositories().await
    }
    pub async fn add_extension_repository(&self, place: SourceBackend, url: String) -> Result<()> {
        self.provider(place)?.add_repository(url.trim()).await
    }
    pub async fn remove_extension_repository(&self, place: SourceBackend, url: String) -> Result<()> {
        self.provider(place)?.remove_repository(&url).await
    }
    pub async fn source_settings(&self, place: SourceBackend, source: String) -> Result<Vec<SourceSetting>> {
        self.provider(place)?.fetch_settings(&source).await
    }
    /// Returns all settings, because one can change others.
    pub async fn change_source_setting(
        &self,
        place: SourceBackend,
        source: String,
        position: u32,
        value: SourceSettingValue,
    ) -> Result<Vec<SourceSetting>> {
        self.provider(place)?.change_setting(&source, position, value).await
    }
    /// Searches a source for a series by its titles, best match first. The user still has to confirm the match.
    pub async fn suggest_source_manga(&self, place: SourceBackend, source: String, titles: Vec<String>) -> Result<Vec<SourceManga>> {
        let provider = self.provider(place)?;
        let mut results: Vec<SourceManga> = vec![];
        let mut last_error = None;
        // Sources rarely find titles in other scripts, and more than three requests would take too long.
        let searched_titles = titles.iter().enumerate().filter(|(i, t)| *i == 0 || t.is_ascii()).take(3);
        for (_, title) in searched_titles {
            match provider.search(&source, title, 1).await {
                Ok(r) => results.extend(r.items.into_iter().filter(|m| !results.iter().any(|f| f.id == m.id)).collect::<Vec<_>>()),
                Err(e) => last_error = Some(e),
            }
            if results.iter().any(|m| title_similarity(&m.title, &titles) == 1000) {
                break;
            }
        }
        if let (true, Some(e)) = (results.is_empty(), last_error) {
            return Err(e);
        }
        results.sort_by_key(|m| std::cmp::Reverse(title_similarity(&m.title, &titles)));
        Ok(results)
    }

    // Links

    /// The preferred one comes first.
    pub fn source_links(&self, tracker: String, series: String) -> Result<Vec<SourceLink>> {
        let (owner, owner_series) = self.resolve_series(tracker.clone(), series.clone());
        let mut links = self.store.source_links(&owner, &owner_series)?;
        if links.is_empty() && owner == BUILT_IN {
            links.push(self.original_link(&owner_series)?);
        }
        // The merged library lists a series once, so the link may belong to the entry of another tracker.
        if links.is_empty() && tracker == BUILT_IN {
            let other_ids = self.merged_library()?.into_iter().find(|e| e.item.id == series).map(|e| e.other_ids);
            for id in other_ids.into_iter().flatten() {
                let (owner, owner_series) = self.resolve_series(tracker.clone(), id);
                links.extend(self.store.source_links(&owner, &owner_series)?);
            }
        }
        if links.is_empty() && self.demo {
            links.push(self.demo_link(&owner, &owner_series)?);
        }
        Ok(links)
    }
    /// Adds a link, or makes an existing one the preferred one.
    pub fn link_source(&self, tracker: String, series: String, link: SourceLink) -> Result<()> {
        let _action = begin_action()?;
        self.save_source_link(tracker, series, &link)
    }
    pub fn unlink_source(&self, tracker: String, series: String, link: SourceLink) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let _action = begin_action()?;
        self.store.remove_source_link(&tracker, &series, &link)?;
        // Failed jobs may succeed with the remaining sources.
        self.store.retry_jobs(Some((&tracker, &series)))
    }

    /// Saves which chapter of the source the user has picked.
    pub fn choose_source_chapter(
        &self,
        tracker: String,
        series: String,
        link: SourceLink,
        chapter: Chapter,
        picked: SourceChapter,
    ) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let numbers = chapter.number.zip(picked.number).map(|(tracker, source)| ChapterChoice { tracker_chapter: tracker, source_chapter: source });
        self.store.save_chapter_match(&tracker, &series, &link, &chapter.id, &picked.id, numbers, now())
    }

    /// The website of a chapter that is open in the reader: that of the source, or that of the tracker if the source has none. `found` is the
    /// source's chapter.
    pub async fn chapter_website(&self, chapter: Chapter, link: Option<SourceLink>, found: Option<SourceChapter>) -> Option<String> {
        if let (Some(link), Some(found)) = (link, found)
            && let Ok(provider) = self.provider(link.backend)
            && let Ok(Some(site)) = provider.chapter_url(&link, &found).await
            && site.starts_with("http")
        {
            return Some(site);
        }
        chapter.uploads.into_iter().find_map(|u| u.url)
    }

    /// Loads a cover or page whose url starts with `extension:`. `is_awaited` is set for the pages of the open chapter.
    pub async fn fetch_extension_image(&self, address: String, is_awaited: bool) -> Result<Vec<u8>> {
        if let Ok(url) = url::Url::parse(&address) {
            if url.host_str() == Some(LOCAL_FILES_ID) {
                return self.files().read_page(&url);
            }
            if let Some(image) = run_awaited(is_awaited, self.fetch_server_image(&url)).await {
                return image;
            }
        }
        if self.demo {
            return Err(demo::sources::image_error(&address));
        }
        let source = url::Url::parse(&address).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
        let sources = self.device_extensions()?;
        match run_awaited(is_awaited, sources.fetch_image(&address)).await {
            Err(e) => Err(problems::with_failed_source(&sources, SourceBackend::Device, &source, None, e).await),
            image => image,
        }
    }
}

impl Vendetta {
    /// Newest first.
    pub async fn fetch_source_chapters(&self, link: SourceLink, refresh: bool) -> Result<Vec<SourceChapter>> {
        self.chapters_with_max_age(link, if refresh { chapter_lists::PREFERRED_SOURCE_MAX_AGE_SECONDS } else { CHAPTERS_MAX_AGE_SECONDS }).await
    }
    /// The urls of the page images: `http(s)`, or for `fetch_extension_image`.
    pub async fn fetch_chapter_pages(&self, link: SourceLink, chapter: SourceChapter) -> Result<Vec<String>> {
        let pages = self.provider(link.backend)?.fetch_pages(&link.source, &chapter).await?;
        if pages.is_empty() {
            let failed_source = FailedSource { backend: link.backend, id: link.source, name: link.source_name, site: None };
            return Err(CoreError::Source { fault: SourceFault::NoPages, failed_source: Some(failed_source), reason: None });
        }
        Ok(pages)
    }
    /// Whether this app can run extensions itself.
    pub(crate) fn can_run_extensions(&self) -> bool {
        self.runtime.is_some()
    }
    /// Whether there are sources on this device. Those of the demo need no runtime.
    pub(crate) fn has_device_sources(&self) -> bool {
        self.demo || self.can_run_extensions()
    }
    /// Saves a link without an entry in the list of recent changes, for links that the app adds automatically.
    pub(crate) fn save_source_link(&self, tracker: String, series: String, link: &SourceLink) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        // The source that the series was found on stays linked.
        if tracker == BUILT_IN && self.store.source_links(&tracker, &series)?.is_empty() {
            self.store.add_source_link(&tracker, &series, &self.original_link(&series)?)?;
        }
        self.store.add_source_link(&tracker, &series, link)?;
        self.platform.log_note(LogArea::Sources, format!("Linked {} to {}", mark_title(&link.title), link.source_name));
        // Failed jobs may succeed with the new source.
        self.store.retry_jobs(Some((&tracker, &series)))
    }
    /// Finds the chapter of the source that matches a tracker's chapter. `previous_group` is the group of the previously read chapter.
    pub(crate) async fn match_source_chapter(&self, tracker: String, series: String, link: SourceLink, chapter: Chapter, previous_group: Option<&str>) -> Result<ChapterLookup> {
        if self.demo && demo::sources::has_every_chapter(&link) {
            return Ok(demo::sources::lookup(chapter));
        }
        let (tracker, series) = self.resolve_series(tracker, series);
        let result = self.match_chapter_at(&tracker, &series, link.clone(), &chapter, previous_group).await;
        self.platform.log_detail(LogOption::Sources, LogArea::Sources, || {
            let outcome = match &result {
                Ok(ChapterLookup { result: ChapterMatch::Found { .. }, .. }) => "found".to_owned(),
                Ok(lookup) => format!("no clear match among {} chapters", lookup.chapters.len()),
                Err(e) => e.log_text(),
            };
            format!("Chapter {} of {} at {}: {outcome}", chapter.log_number(), mark_title(&link.title), link.source_name)
        });
        match result {
            Err(e) if moved_pages::is_page_gone(&e) => match self.replace_gone_page(&tracker, &series, &link).await {
                Some(new) => self.match_chapter_at(&tracker, &series, new, &chapter, previous_group).await,
                None => Err(e),
            },
            result => result,
        }
    }
    async fn match_chapter_at(&self, tracker: &str, series: &str, link: SourceLink, chapter: &Chapter, previous_group: Option<&str>) -> Result<ChapterLookup> {
        if let Some(id) = self.store.chapter_match(tracker, series, &link, &chapter.id)? {
            let chapters = self.fetch_source_chapters(link.clone(), false).await?;
            if let Some(index) = chapters.iter().position(|c| c.id == id) {
                return Ok(ChapterLookup { result: ChapterMatch::Found { index: index as u32 }, chapters });
            }
        }
        let choices = self.store.chapter_matches(tracker, series, &link)?;
        let rules = self.store.group_rules(tracker, Some(series))?;
        let chapter_offset = self.chapter_offset(tracker, series)?;
        let mut chapters = self.fetch_source_chapters(link.clone(), false).await?;
        let mut result = match_chapter(chapter, &chapters, &choices, &rules, previous_group, chapter_offset);
        if matches!(result, ChapterMatch::Unmatched { .. }) {
            // The chapter may have been released after the list was fetched.
            chapters = self.fetch_source_chapters(link, true).await?;
            result = match_chapter(chapter, &chapters, &choices, &rules, previous_group, chapter_offset);
        }
        Ok(ChapterLookup { result, chapters })
    }
    pub(crate) async fn search_source(&self, backend: SourceBackend, source: String, query: String, page: u32) -> Result<SourceResults> {
        self.provider(backend)?.search(&source, &query, page).await
    }

    pub(crate) fn device_extensions(&self) -> Result<DeviceExtensions> {
        let runtime = self.runtime.clone().ok_or_else(|| CoreError::plugin(t::sources::THIS_VERSION_OF_VENDETTA_CANT_RUN.get()))?;
        Ok(DeviceExtensions { platform: self.platform.clone(), store: self.store.clone(), runtime, folder: self.extensions_dir.clone() })
    }

    pub(crate) fn provider(&self, backend: SourceBackend) -> Result<Arc<dyn SourceProvider>> {
        let provider = self.unmonitored_provider(backend)?;
        Ok(Arc::new(problems::MonitoredProvider { provider, backend, store: self.store.clone(), platform: self.platform.clone() }))
    }
    fn unmonitored_provider(&self, backend: SourceBackend) -> Result<Arc<dyn SourceProvider>> {
        if self.demo && matches!(backend, SourceBackend::Server | SourceBackend::Device) {
            return Ok(Arc::new(demo::sources::DemoSources(self.store.clone())));
        }
        match backend {
            SourceBackend::Device => Ok(Arc::new(self.device_extensions()?)),
            SourceBackend::LocalFiles => Ok(Arc::new(self.files())),
            SourceBackend::Server | SourceBackend::MediaServer => self.server_provider(backend),
        }
    }
}

/// How similar a name is to the best matching title, from 0 to 1000.
pub(crate) fn title_similarity(name: &str, titles: &[String]) -> u32 {
    let words = |text: &str| -> std::collections::HashSet<String> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
    };
    let name_words = words(name);
    let similarity = |title: &String| {
        if comparison_key(title) == comparison_key(name) {
            return 1000;
        }
        let title_words = words(title);
        let shared = name_words.intersection(&title_words).count();
        (999 * shared / name_words.union(&title_words).count().max(1)) as u32
    };
    titles.iter().map(similarity).max().unwrap_or(0)
}

/// The volume number in names such as "Vol.3 Ch.12" and "Volume 3 Chapter 12".
pub(crate) fn parse_volume(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let start = lower.find("vol").filter(|i| !lower[..*i].ends_with(|c: char| c.is_alphanumeric()))?;
    let rest = lower[start + 3..].trim_start_matches("ume").trim_start_matches(['.', ' ']);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let digits = digits.trim_end_matches('.');
    (!digits.is_empty()).then(|| digits.to_owned())
}

/// Removes the placeholder "%s" for the current value, which the app shows anyway.
pub(crate) fn clean_summary(text: Option<String>) -> Option<String> {
    text.map(|t| t.replace("%s", "").trim().to_owned()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_come_from_names() {
        assert_eq!(parse_volume("Vol.3 Ch.12 - Rain").as_deref(), Some("3"));
        assert_eq!(parse_volume("Volume 03 Chapter 1").as_deref(), Some("03"));
        assert_eq!(parse_volume("Chapter 5: Revolver 2"), None);
        assert_eq!(parse_volume("Volcano"), None);
    }

    #[test]
    fn the_same_title_wins_over_a_longer_one() {
        let titles = ["Solo Leveling".to_owned(), "Only I Level Up".to_owned()];
        assert_eq!(title_similarity("Only I level up!", &titles), 1000);
        assert!(title_similarity("Solo Leveling: Ragnarok", &titles) < 1000);
        assert!(title_similarity("Solo Leveling: Ragnarok", &titles) > title_similarity("Solo Farming", &titles));
    }
}
