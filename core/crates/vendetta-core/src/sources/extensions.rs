//! Runs Mihon extensions on this device. The core keeps repositories, files and what is installed; the extensions
//! themselves are Java, and run in whatever the app brings as `ExtensionRuntime`.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use prost::Message;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::awaited::is_awaited;
use crate::error::{CoreError, Result, SourceFault};
use crate::library::text_search::NameKey;
use crate::log::{LogArea, LogOption, is_recording, write_log_detail};
use crate::net::{HttpRequest, Platform};
use crate::series::chapter_numbers::round_chapter_number;
use crate::sources::*;
use crate::sources::catalog::{FilterChange, FilterState, SourceListing, SourceFilter, SourceDetails, split_names, status_name};
use crate::sources::chapter_matching::SourceChapter;
use crate::store::{Store, StoredExtensionRepository, is_within, now};
use crate::t;

/// Runs extensions. The requests and responses are described in `runtime/host`.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ExtensionRuntime: Send + Sync {
    /// `request` is JSON, and so is the response unless it is an image. A site check may only be shown if the user is waiting for the result
    /// (`is_awaited`).
    async fn call(&self, request: String, is_awaited: bool) -> Result<Vec<u8>, CoreError>;
}

/// The index of a repository. The tags are defined by the format.
#[derive(Clone, PartialEq, Message)]
struct ExtensionIndex {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "3")]
    signing_key: String,
    #[prost(message, optional, tag = "101")]
    list: Option<ExtensionList>,
    /// The url of the list if it is a separate file.
    #[prost(string, optional, tag = "102")]
    list_url: Option<String>,
}
#[derive(Clone, PartialEq, Message)]
struct ExtensionList {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<AvailableExtension>,
}
#[derive(Clone, PartialEq, Message)]
struct AvailableExtension {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    package: String,
    #[prost(message, optional, tag = "3")]
    files: Option<ExtensionFiles>,
    #[prost(string, tag = "4")]
    lib: String,
    #[prost(uint64, tag = "5")]
    code: u64,
    #[prost(string, tag = "6")]
    version: String,
    #[prost(int32, tag = "7")]
    warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<AvailableSource>,
}
#[derive(Clone, PartialEq, Message)]
struct ExtensionFiles {
    #[prost(string, tag = "1")]
    apk: String,
    #[prost(string, tag = "2")]
    icon: String,
    #[prost(string, tag = "501")]
    jar: String,
}
impl ExtensionFiles {
    /// The url of the file that this device can run: the package on Android, the jar elsewhere.
    fn url_for_platform(&self) -> &str {
        if cfg!(target_os = "android") { &self.apk } else { &self.jar }
    }
}
#[derive(Clone, PartialEq, Message)]
struct AvailableSource {
    /// 0 in indexes that an old version has stored, because it didn't read the id.
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(string, tag = "3")]
    language: String,
    #[prost(string, tag = "4")]
    base_url: String,
    #[prost(string, repeated, tag = "5")]
    other_base_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledExtension {
    pub package: String,
    name: String,
    version: String,
    code: u64,
    language: String,
    icon: Option<String>,
    mature: bool,
    pub file: String,
    class: String,
    sources: Vec<InstalledSource>,
    /// Missing in old data until `find_origins` has compared the file with the keys of the repositories.
    #[serde(default)]
    pub origin: Option<ExtensionOrigin>,
}
/// The repository that an extension was installed from, and the key that signed it. Updates come only from this repository or with this key, so
/// that a repository that is added later can't replace what is installed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionOrigin {
    pub repository: String,
    pub key: String,
}
impl ExtensionOrigin {
    fn includes(&self, other: &Self) -> bool {
        self.repository == other.repository || self.key.eq_ignore_ascii_case(&other.key)
    }
}
impl InstalledExtension {
    pub fn has_source(&self, source: &str) -> bool {
        self.sources.iter().any(|s| s.id == source)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledSource {
    id: String,
    name: String,
    language: String,
    settings: bool,
    /// Missing in old data. If the source has no latest updates after all, listing them returns an error.
    #[serde(default = "default_true")]
    latest: bool,
}

/// The scheme of the urls of pages and covers from extensions. A normal url isn't enough, because extensions add headers and descramble
/// images.
pub const SCHEME: &str = "extension";
const MAX_INDEX_BYTES: usize = 20 << 20;
const MAX_JAR_BYTES: usize = 50 << 20;
/// The versions of the extension interface that the runtime supports.
const SUPPORTED_LIB_VERSIONS: [&str; 3] = ["1.4", "1.5", "1.6"];
const INDEX_MAX_AGE_SECONDS: i64 = 24 * 3600;

#[derive(Deserialize)]
struct InspectResponse {
    package: String,
    class: String,
}

pub struct DeviceExtensions {
    pub platform: Arc<dyn Platform>,
    pub store: Arc<Store>,
    pub runtime: Arc<dyn ExtensionRuntime>,
    pub folder: PathBuf,
}

/// All available extensions by package. If several repositories offer one, the one that was added first comes first.
type Offers = HashMap<String, Vec<(AvailableExtension, ExtensionOrigin)>>;

/// What a new installation uses.
fn first_offers(offers: Offers) -> impl Iterator<Item = AvailableExtension> {
    offers.into_values().filter_map(|offers| offers.into_iter().next()).map(|(offer, _)| offer)
}

impl DeviceExtensions {
    async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(CoreError::plugin(t::sources::REPOSITORIES_NEED_AN_ADDRESS_THAT_STARTS.get()));
        }
        let request = HttpRequest {
            // File hosts redirect downloads to other hosts. The file is verified with the key of the repository.
            allowed_hosts: vec!["*".into()],
            timeout_seconds: 60,
            max_bytes: limit as u64,
            ..HttpRequest::get(url)
        };
        let body = self.platform.http(request).await?.check(url)?.body;
        if body.len() > limit { Err(CoreError::plugin(t::sources::THE_FILE_IS_TOO_LARGE.get())) } else { Ok(body) }
    }

    async fn fetch_index(&self, url: &str) -> Result<ExtensionIndex> {
        let mut index: ExtensionIndex = decode_index(&self.download(url, MAX_INDEX_BYTES).await?)?;
        if index.name.is_empty() || index.signing_key.len() != 64 {
            return Err(invalid_index_error());
        }
        if let (None, Some(list_url)) = (&index.list, &index.list_url) {
            let list_url = Url::parse(url).and_then(|u| u.join(list_url)).map_err(CoreError::plugin)?;
            index.list = Some(decode_index(&self.download(list_url.as_str(), MAX_INDEX_BYTES).await?)?);
        }
        Ok(index)
    }

    fn save_index(&self, url: &str, index: &ExtensionIndex) -> Result<()> {
        self.store.save_extension_repository(&StoredExtensionRepository {
            url: url.to_owned(),
            name: index.name.clone(),
            key: index.signing_key.clone(),
            contents: index.encode_to_vec(),
            checked_at: now(),
        })
    }

    async fn refresh_repository(&self, repository: &StoredExtensionRepository) -> Result<()> {
        let index = self.fetch_index(&repository.url).await?;
        if !index.signing_key.eq_ignore_ascii_case(&repository.key) {
            return Err(CoreError::plugin(t::sources::changed_key(&repository.name)));
        }
        self.save_index(&repository.url, &index)
    }

    fn available_extensions(&self) -> Result<Offers> {
        let mut offers = Offers::new();
        for repository in self.store.extension_repositories()? {
            let index = ExtensionIndex::decode(repository.contents.as_slice()).map_err(CoreError::internal)?;
            for offer in index.list.unwrap_or_default().extensions {
                let has_file = offer.files.as_ref().is_some_and(|f| !f.url_for_platform().is_empty());
                if has_file && SUPPORTED_LIB_VERSIONS.contains(&offer.lib.as_str()) && is_valid_package_name(&offer.package) {
                    let origin = ExtensionOrigin { repository: repository.url.clone(), key: repository.key.clone() };
                    offers.entry(offer.package.clone()).or_default().push((offer, origin));
                }
            }
        }
        Ok(offers)
    }

    /// Finds out where extensions come from that an older version has installed: from the first repository whose key signed the file.
    async fn find_origins(&self) -> Result<()> {
        let installed: Vec<_> = self.store.extensions()?.into_iter().filter(|e| e.origin.is_none()).collect();
        if installed.is_empty() {
            return Ok(());
        }
        let mut offers = self.available_extensions()?;
        for extension in installed {
            for (_, origin) in offers.remove(&extension.package).unwrap_or_default() {
                if self.inspect(&extension.file, &origin.key).await.is_err() {
                    continue;
                }
                // It may have been updated or removed in the meantime.
                if let Some(current) = self.store.extensions()?.into_iter().find(|e| e.file == extension.file && e.origin.is_none()) {
                    self.store.save_extension(&InstalledExtension { origin: Some(origin), ..current })?;
                }
                break;
            }
        }
        Ok(())
    }

    /// Whether a restored extension would come from one of several repositories with different keys, and the backup doesn't say from which.
    pub fn has_several_origins(&self, package: &str) -> Result<bool> {
        let offers = self.available_extensions()?.remove(package).unwrap_or_default();
        Ok(offers.iter().any(|(_, origin)| !origin.key.eq_ignore_ascii_case(&offers[0].1.key)))
    }

    /// The ids of the installed sources for a website, according to their repository.
    pub fn sources_for_url(&self, url: &Url) -> Result<Vec<String>> {
        let Some(host) = site_host(url) else { return Ok(vec![]) };
        let installed = self.store.extensions()?;
        let available = first_offers(self.available_extensions()?).flat_map(|offer| offer.sources);
        let matching = available.filter(|s| s.other_base_urls.iter().chain([&s.base_url]).any(|home| Url::parse(home).is_ok_and(|home| self::site_host(&home) == Some(host))));
        Ok(matching.map(|s| s.id.to_string()).filter(|id| installed.iter().any(|e| e.has_source(id))).collect())
    }

    async fn call(&self, request: Value) -> Result<Vec<u8>> {
        let started_at = Instant::now();
        let result = self.runtime.call(request.to_string(), is_awaited()).await;
        if is_recording(LogOption::Sources) {
            let outcome = result.as_ref().map_or_else(CoreError::log_text, |answer| format!("{} bytes", answer.len()));
            let message = format!("Source call {} took {} ms: {outcome}", request["do"].as_str().unwrap_or_default(), started_at.elapsed().as_millis());
            // A setting of a source can be a password.
            let details = (request["do"] != "change").then(|| format!("\n{request}"));
            write_log_detail(LogOption::Sources, LogArea::Sources, message, details);
        }
        result
    }
    async fn call_json<T: DeserializeOwned>(&self, request: Value) -> Result<T> {
        serde_json::from_slice(&self.call(request).await?).map_err(CoreError::internal)
    }

    /// A request for a source with the fields of `details`.
    fn source_request(&self, source: &str, command: &str, details: Value) -> Result<Value> {
        let extensions = self.store.extensions()?;
        let owner = extensions.iter().find(|e| e.has_source(source));
        let owner = owner.ok_or_else(|| CoreError::source_fault(SourceFault::NotInstalled))?;
        let mut request = json!({ "do": command, "jar": self.file_path(&owner.file), "class": owner.class, "source": source });
        for (name, value) in details.as_object().into_iter().flatten() {
            request[name] = value.clone();
        }
        Ok(request)
    }

    fn file_path(&self, file: &str) -> String {
        self.folder.join(file).to_string_lossy().into_owned()
    }

    /// Installs or updates an extension. `origin` is where a new one must come from, if that is known.
    pub async fn install(&self, package: &str, origin: Option<&ExtensionOrigin>) -> Result<()> {
        self.find_origins().await?;
        let previous = self.store.extensions()?.into_iter().find(|e| e.package == package);
        let mut offers = self.available_extensions()?.remove(package).unwrap_or_default();
        match &previous {
            Some(previous) => offers.retain(|(_, offered)| previous.origin.as_ref().is_some_and(|o| o.includes(offered))),
            None => offers.retain(|(_, offered)| origin.is_none_or(|o| o.includes(offered))),
        }
        let (offer, origin) = offers.into_iter().next().ok_or_else(|| CoreError::plugin(t::sources::NO_REPOSITORY_OFFERS_THIS_SOURCE.get()))?;
        let files = offer.files.clone().unwrap_or_default();
        let bytes = self.download(files.url_for_platform(), MAX_JAR_BYTES).await?;
        fs::create_dir_all(&self.folder)?;
        let file = format!("{package}-{}.jar", offer.code);
        let path = self.file_path(&file);
        // A failed attempt may have left the same file, and the runtime may still have it loaded.
        self.unload_file(&path).await;
        // Android only runs read-only files, which can't be overwritten.
        let _ = fs::remove_file(&path);
        fs::write(&path, bytes)?;
        // An error in the file is no error of a source.
        let verified = self.verify_extension(&offer, origin, file).await.map_err(|e| match e {
            CoreError::Source { reason: Some(reason), .. } => CoreError::Plugin { reason },
            other => other,
        });
        let result = verified.and_then(|extension| self.store.save_extension(&extension));
        if let Err(e) = result {
            if previous.as_ref().is_none_or(|o| self.file_path(&o.file) != path) {
                self.unload_file(&path).await;
                let _ = fs::remove_file(&path);
            }
            return Err(e);
        }
        if let Some(previous_path) = previous.map(|o| self.file_path(&o.file)).filter(|o| *o != path) {
            self.unload_file(&previous_path).await;
            let _ = fs::remove_file(previous_path);
        }
        Ok(())
    }

    /// Reads a file without running its code. Fails if it isn't signed with the key.
    async fn inspect(&self, file: &str, key: &str) -> Result<InspectResponse> {
        self.call_json(json!({ "do": "inspect", "jar": self.file_path(file), "key": key })).await
    }

    /// Checks the signature before any code of the file runs.
    async fn verify_extension(&self, available: &AvailableExtension, origin: ExtensionOrigin, file: String) -> Result<InstalledExtension> {
        let inspected = self.inspect(&file, &origin.key).await?;
        if inspected.package != available.package {
            return Err(CoreError::plugin(t::sources::THE_REPOSITORY_SENT_ANOTHER_SOURCE_THAN.get()));
        }
        let sources = self.call_json(json!({ "do": "sources", "jar": self.file_path(&file), "class": inspected.class })).await?;
        Ok(InstalledExtension {
            package: inspected.package,
            name: available.name.clone(),
            version: available.version.clone(),
            code: available.code,
            language: extension_language(available),
            icon: extension_icon(available),
            mature: is_mature(available),
            file,
            class: inspected.class,
            sources,
            origin: Some(origin),
        })
    }

    async fn unload_file(&self, path: &str) {
        if fs::exists(path).unwrap_or(false)
            && let Err(e) = self.call(json!({ "do": "forget", "jar": path })).await
        {
            self.platform.log_warning(LogArea::Sources, format!("A source couldn't be unloaded: {}", e.log_text()));
        }
    }

    fn image_url(source: &str, kind: &str, details: &str) -> String {
        let mut url = Url::parse(&format!("{SCHEME}://{source}/{kind}")).expect("source ids are numbers");
        url.query_pairs_mut().append_pair("of", details);
        url.into()
    }

    /// Loads the image of a url that `image_url` has made.
    pub async fn fetch_image(&self, url: &str) -> Result<Vec<u8>> {
        let parsed = Url::parse(url).map_err(CoreError::internal)?;
        let source = parsed.host_str().unwrap_or_default();
        let details = parsed.query_pairs().find(|(k, _)| k == "of").map(|(_, v)| v.into_owned()).unwrap_or_default();
        let request = match parsed.path() {
            "/cover" => self.source_request(source, "cover", json!({ "url": details }))?,
            _ => self.source_request(source, "page", json!({ "page": serde_json::from_str::<Value>(&details).map_err(CoreError::internal)? }))?,
        };
        self.call(request).await
    }
}

#[async_trait::async_trait]
impl SourceProvider for DeviceExtensions {
    async fn check_connection(&self) -> Result<()> {
        Ok(())
    }

    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        let mut sources = vec![];
        for e in self.store.extensions()? {
            sources.extend(e.sources.into_iter().map(|s| ReadingSource {
                backend: SourceBackend::Device,
                id: s.id,
                name: s.name,
                language: s.language,
                icon: e.icon.clone(),
                has_settings: s.settings,
                is_mature: e.mature,
                has_latest: s.latest,
            }));
        }
        sources.sort_by_cached_key(|s| (NameKey::new(&s.name), s.language.clone()));
        Ok(sources)
    }

    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        let mut last_error = None;
        for repository in self.store.extension_repositories()? {
            if !refresh && is_within(repository.checked_at, INDEX_MAX_AGE_SECONDS) {
                continue;
            }
            match self.refresh_repository(&repository).await {
                Err(e) if refresh => last_error = Some(e),
                Err(e) => self.platform.log_warning(LogArea::Sources, format!("The repository {} couldn't be refreshed: {}", repository.url, e.log_text())),
                Ok(()) => {}
            }
        }
        if let Some(e) = last_error {
            return Err(e);
        }
        self.find_origins().await?;
        let mut offers = self.available_extensions()?;
        let mut list: Vec<_> = self
            .store
            .extensions()?
            .into_iter()
            .map(|e| {
                let own_offer = |(_, offered): &(_, ExtensionOrigin)| e.origin.as_ref().is_some_and(|o| o.includes(offered));
                let offer = offers.remove(&e.package).unwrap_or_default().into_iter().find(own_offer);
                Extension {
                    id: e.package,
                    name: e.name,
                    language: e.language,
                    version: e.version,
                    icon: e.icon,
                    is_installed: true,
                    has_update: offer.as_ref().is_some_and(|(o, _)| o.code > e.code),
                    is_obsolete: offer.is_none(),
                    is_mature: e.mature,
                }
            })
            .collect();
        list.extend(first_offers(offers).map(|o| Extension {
            language: extension_language(&o),
            icon: extension_icon(&o),
            is_mature: is_mature(&o),
            id: o.package,
            name: o.name,
            version: o.version,
            is_installed: false,
            has_update: false,
            is_obsolete: false,
        }));
        list.sort_by_cached_key(|e| (NameKey::new(&e.name), e.language.clone()));
        Ok(list)
    }

    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()> {
        if change != ExtensionChange::Uninstall {
            return self.install(id, None).await;
        }
        if let Some(e) = self.store.extensions()?.into_iter().find(|e| e.package == id) {
            self.store.remove_extension(id)?;
            let path = self.file_path(&e.file);
            self.unload_file(&path).await;
            fs::remove_file(path)?;
        }
        Ok(())
    }

    fn extension_providing(&self, source: &str) -> Result<Option<String>> {
        Ok(first_offers(self.available_extensions()?).find(|o| o.sources.iter().any(|s| s.id != 0 && s.id.to_string() == source)).map(|o| o.package))
    }

    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        let all = self.store.extension_repositories()?;
        Ok(all.into_iter().map(|r| ExtensionRepository { url: r.url, name: r.name }).collect())
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        let mut first_error = None;
        let mut repository = None;
        for candidate in index_url_candidates(url) {
            match self.fetch_index(&candidate).await {
                Ok(index) => {
                    repository = Some((candidate, index));
                    break;
                }
                Err(e @ CoreError::Network { .. }) => return Err(e),
                // The error of the first url, which is closest to what the user has typed, is the most helpful one.
                Err(e) => first_error = first_error.or(Some(e)),
            }
        }
        let Some((url, index)) = repository else {
            let is_legacy = LEGACY_INDEX_FILES.iter().any(|name| url.ends_with(name));
            return Err(match first_error {
                Some(CoreError::Http { status: 404 }) if is_legacy => CoreError::plugin(t::sources::THIS_REPOSITORY_ONLY_HAS_THE_OLDER.get()),
                Some(CoreError::Http { status: 404 }) | None => invalid_index_error(),
                Some(e) => e,
            });
        };
        let mut offers = index.list.iter().flat_map(|l| &l.extensions);
        if !offers.any(|o| o.files.as_ref().is_some_and(|f| !f.url_for_platform().is_empty())) {
            return Err(CoreError::plugin(t::sources::THIS_REPOSITORY_HAS_NO_SOURCES_THAT.get()));
        }
        self.save_index(&url, &index)
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        self.store.remove_extension_repository(url)
    }

    async fn fetch_settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        let raw: Vec<RawSetting> = self.call_json(self.source_request(source, "settings", json!({}))?).await?;
        Ok(raw.into_iter().filter_map(RawSetting::into_setting).collect())
    }
    async fn change_setting(&self, source: &str, position: u32, value: SourceSettingValue) -> Result<Vec<SourceSetting>> {
        let value = match value {
            SourceSettingValue::Toggle { is_on: on } => json!(on),
            SourceSettingValue::Text { value } => json!(value),
            SourceSettingValue::MultiChoice { values } => json!(values),
        };
        let raw: Vec<RawSetting> = self.call_json(self.source_request(source, "change", json!({ "position": position, "value": value }))?).await?;
        Ok(raw.into_iter().filter_map(RawSetting::into_setting).collect())
    }

    async fn search_with_filters(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let changes: Vec<_> = filters.iter().map(|f| {
            let state = match &f.state {
                FilterState::Select(i) => json!(i),
                FilterState::Text(t) => json!(t),
                FilterState::CheckBox(on) => json!(on),
                FilterState::TriState(i) => json!(i),
                FilterState::Sort(s) => json!({ "index": s.index, "ascending": s.ascending }),
            };
            json!({ "path": f.path, "state": state })
        }).collect();
        self.fetch_results(source, "search", json!({ "query": query, "page": page, "filters": changes })).await
    }
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        self.fetch_results(source, if listing == SourceListing::Popular { "popular" } else { "latest" }, json!({ "page": page })).await
    }
    async fn fetch_filters(&self, source: &str) -> Result<Vec<SourceFilter>> {
        self.call_json(self.source_request(source, "filters", json!({}))?).await
    }
    async fn website_url(&self, source: &str) -> Result<Option<String>> {
        self.call_json(self.source_request(source, "home", json!({}))?).await
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        #[derive(Deserialize)]
        struct DetailsResponse {
            manga: Value,
            author: Option<String>,
            artist: Option<String>,
            description: Option<String>,
            #[serde(default)]
            genres: Vec<String>,
            status: i64,
            site: Option<String>,
        }
        let manga = parse_detail(&link.detail)?;
        let response: DetailsResponse = self.call_json(self.source_request(&link.source, "details", json!({ "manga": manga }))?).await?;
        let manga = parse_manga(&link.source, response.manga);
        let non_empty = |text: Option<String>| text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        Ok(SourceDetails {
            // The id in the link stays, even if the extension returns another one.
            link: SourceLink {
                title: if manga.title.is_empty() { link.title.clone() } else { manga.title },
                cover: manga.cover.or(link.cover.clone()),
                detail: manga.detail,
                ..link.clone()
            },
            authors: split_names([response.author, response.artist]),
            description: non_empty(response.description),
            genres: response.genres.into_iter().filter_map(|g| non_empty(Some(g))).collect(),
            status: status_name(response.status),
            url: non_empty(response.site),
            links: vec![],
            direction: None,
        })
    }

    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let manga = parse_detail(&link.detail)?;
        let chapters: Vec<Value> = self.call_json(self.source_request(&link.source, "chapters", json!({ "manga": manga }))?).await?;
        Ok(chapters
            .into_iter()
            .map(|c| {
                let name = text_field(&c, "name");
                SourceChapter {
                    id: text_field(&c, "url"),
                    volume: parse_volume(&name),
                    name,
                    // The number is negative if it is unknown.
                    number: c["known"].as_f64().filter(|n| *n >= 0.0).map(|n| round_chapter_number(n).to_string()),
                    group: Some(text_field(&c, "group")).filter(|g| !g.is_empty() && !g.eq_ignore_ascii_case("unknown")),
                    released_at: c["date"].as_i64().filter(|d| *d > 0).map(|d| d / 1000),
                    detail: Some(c.to_string()),
                }
            })
            .collect())
    }

    async fn fetch_pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let request = self.source_request(source, "pages", json!({ "chapter": parse_detail(&chapter.detail)? }))?;
        let pages: Vec<Value> = self.call_json(request).await?;
        Ok(pages.into_iter().map(|p| Self::image_url(source, "page", &p.to_string())).collect())
    }
    async fn chapter_url(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        self.call_json(self.source_request(&link.source, "site", json!({ "chapter": parse_detail(&chapter.detail)?, "manga": parse_detail(&link.detail)? }))?).await
    }
}

impl DeviceExtensions {
    async fn fetch_results(&self, source: &str, command: &str, details: Value) -> Result<SourceResults> {
        #[derive(Deserialize)]
        struct ResultsResponse {
            more: bool,
            items: Vec<Value>,
        }
        let response: ResultsResponse = self.call_json(self.source_request(source, command, details)?).await?;
        Ok(SourceResults { items: response.items.into_iter().map(|m| parse_manga(source, m)).collect(), has_more: response.more })
    }
}

fn parse_manga(source: &str, mut m: Value) -> SourceManga {
    // The url of the cover can change, and the extension doesn't need it in `detail`.
    let cover = m.as_object_mut().and_then(|m| m.remove("cover"));
    SourceManga {
        id: text_field(&m, "url"),
        title: text_field(&m, "title"),
        cover: cover.and_then(|c| c.as_str().filter(|c| !c.is_empty()).map(|c| DeviceExtensions::image_url(source, "cover", c))),
        detail: Some(m.to_string()),
    }
}

#[derive(Deserialize)]
struct RawSetting {
    position: u32,
    title: Option<String>,
    summary: Option<String>,
    enabled: bool,
    on: Option<bool>,
    text: Option<String>,
    hint: Option<String>,
    choice: Option<String>,
    choices: Option<Vec<String>>,
    options: Option<Vec<SourceSettingOption>>,
}

impl RawSetting {
    fn into_setting(self) -> Option<SourceSetting> {
        let kind = match (self.on, self.text, self.choices, self.options) {
            (Some(on), ..) => SourceSettingKind::Toggle { is_on: on },
            (_, Some(value), ..) => SourceSettingKind::Text { value, hint: self.hint },
            (_, _, Some(values), Some(options)) => SourceSettingKind::MultiChoice { values, options },
            (.., Some(options)) => SourceSettingKind::Choice { value: self.choice, options },
            _ => return None,
        };
        let (title, summary) = (self.title.unwrap_or_default(), clean_summary(self.summary));
        Some(SourceSetting { position: self.position, title, summary, is_enabled: self.enabled, kind })
    }
}

fn default_true() -> bool {
    true
}

fn decode_index<T: Message + Default>(bytes: &[u8]) -> Result<T> {
    let mut unpacked = vec![];
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(bytes).take(4 * MAX_INDEX_BYTES as u64).read_to_end(&mut unpacked).map_err(CoreError::plugin)?;
        &unpacked
    } else {
        bytes
    };
    T::decode(bytes).map_err(|_| invalid_index_error())
}

/// Indexes of the old format, which only list Android packages. The new index is often next to them.
const LEGACY_INDEX_FILES: [&str; 3] = ["index.min.json", "index.json", "repo.json"];

/// The urls at which the index of a repository can be. The link may lead to the file, its folder, the project's page, or be a link that adds
/// the repository to an app.
pub(crate) fn index_url_candidates(link: &str) -> Vec<String> {
    let link = link.trim();
    let link = if link.contains("://") { link.to_owned() } else { format!("https://{link}") };
    let Ok(url) = Url::parse(&link) else { return vec![link] };
    if let Some((_, inner)) = url.query_pairs().find(|(name, value)| name == "url" && value.starts_with("https://")) {
        return index_url_candidates(&inner);
    }
    let parts: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    if let (Some("github.com" | "www.github.com"), [owner, name, rest @ ..]) = (url.host_str(), &parts[..]) {
        let raw_url = |path: &str| format!("https://raw.githubusercontent.com/{owner}/{}/{path}", name.trim_end_matches(".git"));
        return match rest {
            ["blob" | "raw", file @ ..] => index_url_candidates(&raw_url(&file.join("/"))),
            ["tree", folder @ ..] => vec![raw_url(&format!("{}/index.pb", folder.join("/")))],
            // Most repositories have a branch called "repo".
            _ => ["repo", "HEAD", "HEAD/repo"].map(|folder| raw_url(&format!("{folder}/index.pb"))).into(),
        };
    }
    if let Some(folder) = LEGACY_INDEX_FILES.iter().find_map(|name| link.strip_suffix(name)) {
        return vec![format!("{folder}index.pb")];
    }
    if parts.last().is_some_and(|name| name.contains('.')) {
        return vec![link];
    }
    vec![format!("{}/index.pb", link.trim_end_matches('/')), link]
}

fn site_host(url: &Url) -> Option<&str> {
    url.host_str().map(|h| h.trim_start_matches("www."))
}

fn invalid_index_error() -> CoreError {
    CoreError::plugin(t::sources::THIS_ISNT_A_SOURCE_REPOSITORY_ITS.get())
}

/// Whether the name is safe to use as a file name.
fn is_valid_package_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn extension_language(offer: &AvailableExtension) -> String {
    let mut languages: Vec<_> = offer.sources.iter().map(|s| s.language.as_str()).collect();
    languages.sort_unstable();
    languages.dedup();
    if let [one] = languages[..] { one.to_owned() } else { "all".into() }
}
fn extension_icon(offer: &AvailableExtension) -> Option<String> {
    offer.files.as_ref().map(|f| f.icon.clone()).filter(|i| !i.is_empty())
}
/// 3 means that all content is mature. 2 means that some is, which is true for nearly every large site.
fn is_mature(offer: &AvailableExtension) -> bool {
    offer.warning == 3
}

fn text_field(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}
fn parse_detail(text: &Option<String>) -> Result<Value> {
    let missing = || CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_A_SERVER.get());
    serde_json::from_str(text.as_deref().ok_or_else(missing)?).map_err(CoreError::internal)
}
