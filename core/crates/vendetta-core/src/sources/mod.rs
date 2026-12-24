//! Reading sources. They are optional, and linked to a series one by one; browsing never touches them.

pub(crate) mod catalogue;
pub(crate) mod extensions;
pub(crate) mod matching;
pub(crate) mod moving;
pub(crate) mod problems;
pub(crate) mod suwayomi;
pub(crate) mod updates;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::series::chapters::Chapter;
use crate::sources::catalogue::{FilterChange, Listing, RawFilter, SourceDetails};
use crate::sources::extensions::DeviceSources;
use crate::sources::matching::{ChapterChoice, ChapterMatch, SourceChapter, match_chapter};
use crate::sources::suwayomi::Suwayomi;
use crate::store::now;
use crate::t;
use crate::{Vendetta, matching::words};

/// Whatever runs the extensions.
#[async_trait::async_trait]
pub trait SourceProvider: Send + Sync {
    async fn check(&self) -> Result<()>;
    async fn sources(&self) -> Result<Vec<ReadingSource>>;
    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>>;
    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()>;
    async fn repositories(&self) -> Result<Vec<ExtensionRepository>>;
    async fn add_repository(&self, url: &str) -> Result<()>;
    async fn remove_repository(&self, url: &str) -> Result<()>;
    async fn settings(&self, source: &str) -> Result<Vec<SourceSetting>>;
    async fn change_setting(&self, source: &str, position: u32, value: SettingValue) -> Result<Vec<SourceSetting>>;
    /// From 1. `query` may be empty when `filters` aren't.
    async fn find(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults>;
    async fn list(&self, source: &str, listing: Listing, page: u32) -> Result<SourceResults>;
    async fn filters(&self, source: &str) -> Result<Vec<RawFilter>>;
    async fn details(&self, link: &SourceLink) -> Result<SourceDetails>;
    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>>;

    /// Without a query, what is popular.
    async fn search(&self, source: &str, query: &str, page: u32) -> Result<SourceResults> {
        if query.trim().is_empty() { self.list(source, Listing::Popular, page).await } else { self.find(source, query.trim(), &[], page).await }
    }
    /// Addresses of the page images, in reading order.
    async fn pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>>;
    /// Where the chapter is on the source's website, or at least its series.
    async fn site(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SourcePlace {
    Device,
    /// A Suwayomi server.
    #[default]
    Server,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SourceServer {
    pub url: String,
    pub user: Option<String>,
}

/// Sent with every request to addresses that start with `url`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerLogin {
    pub url: String,
    pub authorization: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingSource {
    pub place: SourcePlace,
    pub id: String,
    pub name: String,
    /// BCP 47, or `all`.
    pub language: String,
    pub icon: Option<String>,
    pub has_settings: bool,
    pub mature: bool,
    /// Whether it lists what came out last.
    pub has_latest: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub language: String,
    pub version: String,
    pub icon: Option<String>,
    pub installed: bool,
    pub has_update: bool,
    /// Its repository no longer offers it.
    pub obsolete: bool,
    pub mature: bool,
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

/// One of a source's own settings, as its extension describes it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceSetting {
    pub position: u32,
    pub title: String,
    pub summary: Option<String>,
    pub enabled: bool,
    pub kind: SettingKind,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SettingKind {
    Toggle { on: bool },
    Text { value: String, hint: Option<String> },
    Choice { value: Option<String>, options: Vec<SettingOption> },
    Choices { values: Vec<String>, options: Vec<SettingOption> },
}

#[derive(Debug, Clone, PartialEq, Deserialize, uniffi::Record)]
pub struct SettingOption {
    pub value: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SettingValue {
    Toggle { on: bool },
    Text { value: String },
    Choices { values: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceManga {
    pub id: String,
    pub title: String,
    /// `https`, or an address for `extension_image`.
    pub cover: Option<String>,
    /// What its provider wants back to find it again. Goes into the link.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceResults {
    pub items: Vec<SourceManga>,
    pub has_more: bool,
}

/// A series as one source has it, joined to a tracker's series by the reader.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SourceLink {
    /// Links from before there was a choice belong to a server.
    #[serde(default)]
    pub place: SourcePlace,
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
    /// Everything the source has, newest first.
    pub chapters: Vec<SourceChapter>,
}

const SERVER: &str = "source-server";
/// A source's list is asked for again after this, or whenever a chapter isn't in it.
const FRESH_SECONDS: i64 = 30 * 60;

#[uniffi::export]
impl Vendetta {
    pub fn source_server(&self) -> Result<Option<SourceServer>> {
        let Some(text) = self.store.setting(SERVER)? else { return Ok(None) };
        Ok(serde_json::from_str(&text).ok())
    }

    /// Checks that the server answers before keeping it.
    pub async fn connect_source_server(&self, address: String, user: String, password: String) -> Result<SourceServer> {
        let server = SourceServer { url: server_url(&address)?, user: (!user.trim().is_empty()).then(|| user.trim().to_owned()) };
        let password = server.user.is_some().then_some(password);
        Suwayomi::new(self.platform.clone(), &server, password.as_deref()).check().await?;
        self.platform.set_secret(SERVER.into(), password)?;
        self.store.set_setting(SERVER, Some(&serde_json::to_string(&server).map_err(CoreError::internal)?))?;
        Ok(server)
    }

    /// Links stay, for when the same server comes back.
    pub fn disconnect_source_server(&self) -> Result<()> {
        self.platform.set_secret(SERVER.into(), None)?;
        self.store.set_setting(SERVER, None)
    }

    /// For loading covers and pages.
    pub fn source_server_login(&self) -> Result<Option<ServerLogin>> {
        let Some(server) = self.source_server()? else { return Ok(None) };
        let password = self.platform.secret(SERVER.into());
        let authorization = Suwayomi::new(self.platform.clone(), &server, password.as_deref()).authorization;
        Ok(authorization.map(|authorization| ServerLogin { url: format!("{}/", server.url), authorization }))
    }

    pub async fn reading_sources(&self, place: SourcePlace) -> Result<Vec<ReadingSource>> {
        self.provider(place)?.sources().await
    }
    pub async fn extensions(&self, place: SourcePlace, refresh: bool) -> Result<Vec<Extension>> {
        self.provider(place)?.extensions(refresh).await
    }
    pub async fn change_extension(&self, place: SourcePlace, id: String, change: ExtensionChange) -> Result<()> {
        self.provider(place)?.change_extension(&id, change).await
    }
    pub async fn extension_repositories(&self, place: SourcePlace) -> Result<Vec<ExtensionRepository>> {
        self.provider(place)?.repositories().await
    }
    pub async fn add_extension_repository(&self, place: SourcePlace, url: String) -> Result<()> {
        self.provider(place)?.add_repository(url.trim()).await
    }
    pub async fn remove_extension_repository(&self, place: SourcePlace, url: String) -> Result<()> {
        self.provider(place)?.remove_repository(&url).await
    }
    pub async fn source_settings(&self, place: SourcePlace, source: String) -> Result<Vec<SourceSetting>> {
        self.provider(place)?.settings(&source).await
    }
    /// Returns all settings, because one can change others.
    pub async fn change_source_setting(
        &self,
        place: SourcePlace,
        source: String,
        position: u32,
        value: SettingValue,
    ) -> Result<Vec<SourceSetting>> {
        self.provider(place)?.change_setting(&source, position, value).await
    }
    pub async fn search_source(&self, place: SourcePlace, source: String, query: String, page: u32) -> Result<SourceResults> {
        self.provider(place)?.search(&source, &query, page).await
    }

    /// Looks for a series under its titles, best guess first. The reader still has to confirm it.
    pub async fn suggest_source_manga(&self, place: SourcePlace, source: String, titles: Vec<String>) -> Result<Vec<SourceManga>> {
        let provider = self.provider(place)?;
        let mut found: Vec<SourceManga> = vec![];
        let mut failure = None;
        // Sources rarely search in other scripts, and three attempts are enough to wait for.
        let tries = titles.iter().enumerate().filter(|(i, t)| *i == 0 || t.is_ascii()).take(3);
        for (_, title) in tries {
            match provider.search(&source, title, 1).await {
                Ok(r) => found.extend(r.items.into_iter().filter(|m| !found.iter().any(|f| f.id == m.id)).collect::<Vec<_>>()),
                Err(e) => failure = Some(e),
            }
            if found.iter().any(|m| likeness(&m.title, &titles) == 1000) {
                break;
            }
        }
        if let (true, Some(e)) = (found.is_empty(), failure) {
            return Err(e);
        }
        found.sort_by_key(|m| std::cmp::Reverse(likeness(&m.title, &titles)));
        Ok(found)
    }

    // Links

    /// The preferred one comes first.
    pub fn source_links(&self, tracker: String, series: String) -> Result<Vec<SourceLink>> {
        let (owner, own) = self.real(tracker.clone(), series.clone());
        let mut links = self.store.links(&owner, &own)?;
        if links.is_empty() && owner == BUILT_IN {
            links.push(self.own_link(&own)?);
        }
        // In a list that goes across trackers, another place that has the series may know one.
        if links.is_empty() && tracker == BUILT_IN {
            let also = self.everything()?.into_iter().find(|e| e.item.id == series).map(|e| e.also);
            for id in also.into_iter().flatten() {
                let (owner, own) = self.real(tracker.clone(), id);
                links.extend(self.store.links(&owner, &own)?);
            }
        }
        Ok(links)
    }
    /// Adds a link, or makes an existing one the preferred one.
    pub fn link_source(&self, tracker: String, series: String, link: SourceLink) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        // The place it was found at stays one of its sources.
        if tracker == BUILT_IN && self.store.links(&tracker, &series)?.is_empty() {
            self.store.link(&tracker, &series, &self.own_link(&series)?)?;
        }
        self.store.link(&tracker, &series, &link)
    }
    pub fn unlink_source(&self, tracker: String, series: String, link: SourceLink) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        self.store.unlink(&tracker, &series, &link)
    }

    /// Newest first.
    pub async fn source_chapters(&self, link: SourceLink, refresh: bool) -> Result<Vec<SourceChapter>> {
        // Sources can have the same id on a server and here, and are asked in different ways.
        let place = if link.place == SourcePlace::Device { "device " } else { "" };
        let key = format!("{place}{} {}", link.source, link.manga);
        if let Some((text, age)) = self.store.page_cached(SERVER, &key)?
            && age < if refresh { 60 } else { FRESH_SECONDS }
            && let Ok(chapters) = serde_json::from_str(&text)
        {
            return Ok(chapters);
        }
        let chapters = self.provider(link.place)?.chapters(&link).await?;
        self.store.cache_page(SERVER, &key, &serde_json::to_string(&chapters).map_err(CoreError::internal)?)?;
        Ok(chapters)
    }

    /// Remembers which of the source's chapters the reader picked.
    pub fn choose_source_chapter(
        &self,
        tracker: String,
        series: String,
        link: SourceLink,
        chapter: Chapter,
        picked: SourceChapter,
    ) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        let numbers = chapter.number.zip(picked.number).map(|(tracker, source)| ChapterChoice { tracker, source });
        self.store.choose(&tracker, &series, &link, &chapter.id, &picked.id, numbers, now())
    }

    /// Addresses of the page images: `http(s)`, or for `extension_image`.
    pub async fn chapter_pages(&self, link: SourceLink, chapter: SourceChapter) -> Result<Vec<String>> {
        let pages = self.provider(link.place)?.pages(&link.source, &chapter).await?;
        if pages.is_empty() { Err(CoreError::plugin(t::reader::no_pages(&link.source_name))) } else { Ok(pages) }
    }

    /// The website of a chapter that is open: where it is read from, and the tracker's when the source has none. `found` is the source's chapter.
    pub async fn chapter_website(&self, chapter: Chapter, link: Option<SourceLink>, found: Option<SourceChapter>) -> Option<String> {
        if let (Some(link), Some(found)) = (link, found)
            && let Ok(provider) = self.provider(link.place)
            && let Ok(Some(site)) = provider.site(&link, &found).await
            && site.starts_with("http")
        {
            return Some(site);
        }
        chapter.uploads.into_iter().find_map(|u| u.url)
    }

    /// Loads a cover or page whose address starts with `extension:`.
    pub async fn extension_image(&self, address: String) -> Result<Vec<u8>> {
        self.device_sources()?.image(&address).await
    }
}

impl Vendetta {
    /// Whether this app can run extensions itself.
    pub(crate) fn runs_extensions(&self) -> bool {
        self.runtime.is_some()
    }
    /// Finds the source's version of a tracker's chapter.
    pub(crate) async fn find_source_chapter(&self, tracker: String, series: String, link: SourceLink, chapter: Chapter) -> Result<ChapterLookup> {
        let (tracker, series) = self.real(tracker, series);
        if let Some(id) = self.store.chosen(&tracker, &series, &link, &chapter.id)? {
            let chapters = self.source_chapters(link.clone(), false).await?;
            if let Some(index) = chapters.iter().position(|c| c.id == id) {
                return Ok(ChapterLookup { result: ChapterMatch::Found { index: index as u32 }, chapters });
            }
        }
        let choices = self.store.choices(&tracker, &series, &link)?;
        let rules = self.store.group_rules(&tracker, Some(&series))?;
        let mut chapters = self.source_chapters(link.clone(), false).await?;
        let mut result = match_chapter(&chapter, &chapters, &choices, &rules);
        if matches!(result, ChapterMatch::Unsure { .. }) {
            // It may be out since the list was fetched.
            chapters = self.source_chapters(link, true).await?;
            result = match_chapter(&chapter, &chapters, &choices, &rules);
        }
        Ok(ChapterLookup { result, chapters })
    }
    fn device_sources(&self) -> Result<DeviceSources> {
        let runtime = self.runtime.clone().ok_or_else(|| CoreError::plugin(t::sources::THIS_VERSION_OF_VENDETTA_CANT_RUN.get()))?;
        Ok(DeviceSources { platform: self.platform.clone(), store: self.store.clone(), runtime, folder: self.extensions_dir.clone() })
    }

    pub(crate) fn provider(&self, place: SourcePlace) -> Result<Arc<dyn SourceProvider>> {
        Ok(Arc::new(problems::Watched { provider: self.bare_provider(place)?, place, store: self.store.clone() }))
    }
    fn bare_provider(&self, place: SourcePlace) -> Result<Arc<dyn SourceProvider>> {
        if place == SourcePlace::Device {
            return Ok(Arc::new(self.device_sources()?));
        }
        let server = self.source_server()?.ok_or_else(|| CoreError::plugin(t::sources::CONNECT_A_SUWAYOMI_SERVER_FIRST.get()))?;
        let password = self.platform.secret(SERVER.into());
        Ok(Arc::new(Suwayomi::new(self.platform.clone(), &server, password.as_deref())))
    }
}

/// Servers at home rarely have a certificate, so plain http is the default for bare addresses.
fn server_url(address: &str) -> Result<String> {
    let bad = || CoreError::plugin(t::sources::THIS_ISNT_A_SERVER_ADDRESS_IT.get());
    let address = address.trim();
    let address = if address.contains("://") { address.to_owned() } else { format!("http://{address}") };
    let url = url::Url::parse(&address).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() || !url.username().is_empty() {
        return Err(bad());
    }
    Ok(format!("{}{}", url.origin().ascii_serialization(), url.path().trim_end_matches('/')))
}

/// From 0 to 1000, against the best fitting title.
pub(crate) fn likeness(name: &str, titles: &[String]) -> u32 {
    let parts = |text: &str| -> std::collections::HashSet<String> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
    };
    let mine = parts(name);
    let one = |title: &String| {
        if words(title) == words(name) {
            return 1000;
        }
        let theirs = parts(title);
        let shared = mine.intersection(&theirs).count();
        (999 * shared / mine.union(&theirs).count().max(1)) as u32
    };
    titles.iter().map(one).max().unwrap_or(0)
}

/// From names like "Vol.3 Ch.12" and "Volume 3 Chapter 12".
pub(crate) fn volume(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let start = lower.find("vol").filter(|i| !lower[..*i].ends_with(|c: char| c.is_alphanumeric()))?;
    let rest = lower[start + 3..].trim_start_matches("ume").trim_start_matches(['.', ' ']);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let digits = digits.trim_end_matches('.');
    (!digits.is_empty()).then(|| digits.to_owned())
}

/// "%s" stands for the current choice, which is shown anyway.
pub(crate) fn plain_summary(text: Option<String>) -> Option<String> {
    text.map(|t| t.replace("%s", "").trim().to_owned()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_come_from_names() {
        assert_eq!(volume("Vol.3 Ch.12 - Rain").as_deref(), Some("3"));
        assert_eq!(volume("Volume 03 Chapter 1").as_deref(), Some("03"));
        assert_eq!(volume("Chapter 5: Revolver 2"), None);
        assert_eq!(volume("Volcano"), None);
    }

    #[test]
    fn server_addresses_are_completed() {
        assert_eq!(server_url(" 192.168.1.10:4567/ ").unwrap(), "http://192.168.1.10:4567");
        assert_eq!(server_url("https://home.example/manga/").unwrap(), "https://home.example/manga");
        for bad in ["", "ftp://x", "http://user:pass@host"] {
            assert!(server_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_same_title_wins_over_a_longer_one() {
        let titles = ["Solo Leveling".to_owned(), "Only I Level Up".to_owned()];
        assert_eq!(likeness("Only I level up!", &titles), 1000);
        assert!(likeness("Solo Leveling: Ragnarok", &titles) < 1000);
        assert!(likeness("Solo Leveling: Ragnarok", &titles) > likeness("Solo Farming", &titles));
    }
}
