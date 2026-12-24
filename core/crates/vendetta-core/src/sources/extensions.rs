//! Runs Mihon extensions on this device. The core keeps repositories, files and what is installed; the extensions
//! themselves are Java, and run in whatever the app brings as `ExtensionRuntime`.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use prost::Message;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, Platform};
use crate::sources::*;
use crate::sources::catalogue::{FilterChange, FilterState, Listing, RawFilter, SourceDetails, people, status};
use crate::sources::matching::SourceChapter;
use crate::store::{Store, StoredExtensions, now};
use crate::t;

/// Runs extensions. See `runtime/host` for the requests and answers.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ExtensionRuntime: Send + Sync {
    /// `request` is JSON, and so is the answer unless it is an image.
    async fn call(&self, request: String) -> Result<Vec<u8>, CoreError>;
}

/// A repository's index. The numbers are the format's own.
#[derive(Clone, PartialEq, Message)]
struct Index {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "3")]
    signing_key: String,
    #[prost(message, optional, tag = "101")]
    list: Option<Extensions>,
    /// The list can be a file of its own.
    #[prost(string, optional, tag = "102")]
    list_url: Option<String>,
}
#[derive(Clone, PartialEq, Message)]
struct Extensions {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<Offer>,
}
#[derive(Clone, PartialEq, Message)]
struct Offer {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    package: String,
    #[prost(message, optional, tag = "3")]
    files: Option<Files>,
    #[prost(string, tag = "4")]
    lib: String,
    #[prost(uint64, tag = "5")]
    code: u64,
    #[prost(string, tag = "6")]
    version: String,
    #[prost(int32, tag = "7")]
    warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<OfferedSource>,
}
#[derive(Clone, PartialEq, Message)]
struct Files {
    #[prost(string, tag = "1")]
    apk: String,
    #[prost(string, tag = "2")]
    icon: String,
    #[prost(string, tag = "501")]
    jar: String,
}
impl Files {
    /// The one this device can run. Android runs the package itself.
    fn program(&self) -> &str {
        if cfg!(target_os = "android") { &self.apk } else { &self.jar }
    }
}
#[derive(Clone, PartialEq, Message)]
struct OfferedSource {
    #[prost(string, tag = "3")]
    language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub package: String,
    name: String,
    version: String,
    code: u64,
    language: String,
    icon: Option<String>,
    mature: bool,
    file: String,
    class: String,
    sources: Vec<InstalledSource>,
}
impl Installed {
    pub fn has(&self, source: &str) -> bool {
        self.sources.iter().any(|s| s.id == source)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstalledSource {
    id: String,
    name: String,
    language: String,
    settings: bool,
    /// Extensions from before this was kept say so when asked.
    #[serde(default = "yes")]
    latest: bool,
}

/// Where page images and covers come from: extensions add headers and undo scrambling, so no plain address does.
pub const SCHEME: &str = "extension";
const INDEX_LIMIT: usize = 20 << 20;
const JAR_LIMIT: usize = 50 << 20;
/// Extensions are written against a numbered interface. These are the ones the runtime has.
const LIBS: [&str; 3] = ["1.4", "1.5", "1.6"];
const LIST_AGE: i64 = 24 * 3600;

pub struct DeviceSources {
    pub platform: Arc<dyn Platform>,
    pub store: Arc<Store>,
    pub runtime: Arc<dyn ExtensionRuntime>,
    pub folder: PathBuf,
}

impl DeviceSources {
    async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(CoreError::plugin(t::sources::REPOSITORIES_NEED_AN_ADDRESS_THAT_STARTS.get()));
        }
        let request = HttpRequest {
            url: url.to_owned(),
            method: "GET".into(),
            headers: HashMap::new(),
            body: None,
            // File hosts send downloads elsewhere. What arrives is checked against the repository's key.
            allowed_hosts: vec!["*".into()],
            cookies: false,
            timeout_seconds: 60,
        };
        let body = self.platform.http(request).await?.check(url)?.body;
        if body.len() > limit { Err(CoreError::plugin(t::sources::THE_FILE_IS_TOO_LARGE.get())) } else { Ok(body) }
    }

    async fn index(&self, url: &str) -> Result<Index> {
        let mut index: Index = decode(&self.download(url, INDEX_LIMIT).await?)?;
        if index.name.is_empty() || index.signing_key.len() != 64 {
            return Err(not_an_index());
        }
        if let (None, Some(list)) = (&index.list, &index.list_url) {
            let list = Url::parse(url).and_then(|u| u.join(list)).map_err(CoreError::plugin)?;
            index.list = Some(decode(&self.download(list.as_str(), INDEX_LIMIT).await?)?);
        }
        Ok(index)
    }

    fn keep(&self, url: &str, index: &Index) -> Result<()> {
        self.store.save_extension_repository(&StoredExtensions {
            url: url.to_owned(),
            name: index.name.clone(),
            key: index.signing_key.clone(),
            contents: index.encode_to_vec(),
            checked_at: now(),
        })
    }

    async fn refresh(&self, repository: &StoredExtensions) -> Result<()> {
        let index = self.index(&repository.url).await?;
        if !index.signing_key.eq_ignore_ascii_case(&repository.key) {
            return Err(CoreError::plugin(t::sources::changed_key(&repository.name)));
        }
        self.keep(&repository.url, &index)
    }

    /// Everything on offer, with the key it must be signed with. A repository that was added earlier goes first.
    fn offers(&self) -> Result<HashMap<String, (Offer, String)>> {
        let mut offers = HashMap::new();
        for repository in self.store.extension_repositories()? {
            let index = Index::decode(repository.contents.as_slice()).map_err(CoreError::internal)?;
            for offer in index.list.unwrap_or_default().extensions {
                let has_file = offer.files.as_ref().is_some_and(|f| !f.program().is_empty());
                if has_file && LIBS.contains(&offer.lib.as_str()) && is_package(&offer.package) {
                    offers.entry(offer.package.clone()).or_insert((offer, repository.key.clone()));
                }
            }
        }
        Ok(offers)
    }

    async fn call(&self, request: Value) -> Result<Vec<u8>> {
        self.runtime.call(request.to_string()).await
    }
    async fn ask<T: DeserializeOwned>(&self, request: Value) -> Result<T> {
        serde_json::from_slice(&self.call(request).await?).map_err(CoreError::internal)
    }

    /// A request about a source, ready for more fields.
    fn request(&self, source: &str, what: &str, details: Value) -> Result<Value> {
        let all = self.store.extensions()?;
        let owner = all.iter().find(|e| e.has(source));
        let owner = owner.ok_or_else(|| CoreError::plugin(t::sources::THIS_SOURCE_ISNT_INSTALLED.get()))?;
        let mut request = json!({ "do": what, "jar": self.path(&owner.file), "class": owner.class, "source": source });
        for (name, value) in details.as_object().into_iter().flatten() {
            request[name] = value.clone();
        }
        Ok(request)
    }

    fn path(&self, file: &str) -> String {
        self.folder.join(file).to_string_lossy().into_owned()
    }

    async fn install(&self, package: &str) -> Result<()> {
        let (offer, key) = self.offers()?.remove(package).ok_or_else(|| CoreError::plugin(t::sources::NO_REPOSITORY_OFFERS_THIS_SOURCE.get()))?;
        let files = offer.files.clone().unwrap_or_default();
        let bytes = self.download(files.program(), JAR_LIMIT).await?;
        fs::create_dir_all(&self.folder)?;
        let file = format!("{package}-{}.jar", offer.code);
        let path = self.path(&file);
        let old = self.store.extensions()?.into_iter().find(|e| e.package == package);
        // The same version can come again after a failed attempt, and the runtime may still hold that file.
        self.forget(&path).await;
        // Android only runs files that can't be written to.
        let _ = fs::remove_file(&path);
        fs::write(&path, bytes)?;
        let result = self.examine(&offer, &key, file).await.and_then(|new| self.store.save_extension(&new));
        if let Err(e) = result {
            if old.as_ref().is_none_or(|o| self.path(&o.file) != path) {
                self.forget(&path).await;
                let _ = fs::remove_file(&path);
            }
            return Err(e);
        }
        if let Some(old) = old.map(|o| self.path(&o.file)).filter(|o| *o != path) {
            self.forget(&old).await;
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    /// Nothing in the file runs before its signature has been checked.
    async fn examine(&self, offer: &Offer, key: &str, file: String) -> Result<Installed> {
        #[derive(Deserialize)]
        struct Found {
            package: String,
            class: String,
        }
        let jar = self.path(&file);
        let found: Found = self.ask(json!({ "do": "inspect", "jar": jar, "key": key })).await?;
        if found.package != offer.package {
            return Err(CoreError::plugin(t::sources::THE_REPOSITORY_SENT_ANOTHER_SOURCE_THAN.get()));
        }
        let sources = self.ask(json!({ "do": "sources", "jar": jar, "class": found.class })).await?;
        Ok(Installed {
            package: found.package,
            name: offer.name.clone(),
            version: offer.version.clone(),
            code: offer.code,
            language: language(offer),
            icon: icon(offer),
            mature: is_mature(offer),
            file,
            class: found.class,
            sources,
        })
    }

    async fn forget(&self, path: &str) {
        if fs::exists(path).unwrap_or(false)
            && let Err(e) = self.call(json!({ "do": "forget", "jar": path })).await
        {
            self.platform.log(format!("couldn't let go of {path}: {e}"));
        }
    }

    fn address(source: &str, kind: &str, details: &str) -> String {
        let mut url = Url::parse(&format!("{SCHEME}://{source}/{kind}")).expect("source ids are numbers");
        url.query_pairs_mut().append_pair("of", details);
        url.into()
    }

    /// Loads what `address` made.
    pub async fn image(&self, address: &str) -> Result<Vec<u8>> {
        let url = Url::parse(address).map_err(CoreError::internal)?;
        let source = url.host_str().unwrap_or_default();
        let of = url.query_pairs().find(|(k, _)| k == "of").map(|(_, v)| v.into_owned()).unwrap_or_default();
        let request = match url.path() {
            "/cover" => self.request(source, "cover", json!({ "url": of }))?,
            _ => self.request(source, "page", json!({ "page": serde_json::from_str::<Value>(&of).map_err(CoreError::internal)? }))?,
        };
        self.call(request).await
    }
}

#[async_trait::async_trait]
impl SourceProvider for DeviceSources {
    async fn check(&self) -> Result<()> {
        Ok(())
    }

    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        let mut sources = vec![];
        for e in self.store.extensions()? {
            sources.extend(e.sources.into_iter().map(|s| ReadingSource {
                place: SourcePlace::Device,
                id: s.id,
                name: s.name,
                language: s.language,
                icon: e.icon.clone(),
                has_settings: s.settings,
                mature: e.mature,
                has_latest: s.latest,
            }));
        }
        sources.sort_by_key(|s| (s.name.to_lowercase(), s.language.clone()));
        Ok(sources)
    }

    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        let mut failure = None;
        for repository in self.store.extension_repositories()? {
            if !refresh && now() - repository.checked_at < LIST_AGE {
                continue;
            }
            match self.refresh(&repository).await {
                Err(e) if refresh => failure = Some(e),
                Err(e) => self.platform.log(format!("couldn't refresh {}: {e}", repository.url)),
                Ok(()) => {}
            }
        }
        if let Some(e) = failure {
            return Err(e);
        }
        let mut offers = self.offers()?;
        let mut list: Vec<_> = self
            .store
            .extensions()?
            .into_iter()
            .map(|e| {
                let offer = offers.remove(&e.package);
                Extension {
                    id: e.package,
                    name: e.name,
                    language: e.language,
                    version: e.version,
                    icon: e.icon,
                    installed: true,
                    has_update: offer.as_ref().is_some_and(|(o, _)| o.code > e.code),
                    obsolete: offer.is_none(),
                    mature: e.mature,
                }
            })
            .collect();
        list.extend(offers.into_values().map(|(o, _)| Extension {
            language: language(&o),
            icon: icon(&o),
            mature: is_mature(&o),
            id: o.package,
            name: o.name,
            version: o.version,
            installed: false,
            has_update: false,
            obsolete: false,
        }));
        list.sort_by_key(|e| (e.name.to_lowercase(), e.language.clone()));
        Ok(list)
    }

    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()> {
        if change != ExtensionChange::Uninstall {
            return self.install(id).await;
        }
        if let Some(e) = self.store.extensions()?.into_iter().find(|e| e.package == id) {
            self.store.remove_extension(id)?;
            let path = self.path(&e.file);
            self.forget(&path).await;
            fs::remove_file(path)?;
        }
        Ok(())
    }

    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        let all = self.store.extension_repositories()?;
        Ok(all.into_iter().map(|r| ExtensionRepository { url: r.url, name: r.name }).collect())
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        // The older kind of index only lists Android packages. Repositories that moved on keep the new one beside it.
        let old = ["index.min.json", "index.json", "repo.json"].iter().find_map(|name| url.strip_suffix(name));
        let url = old.map_or(url.to_owned(), |folder| format!("{folder}index.pb"));
        let index = match self.index(&url).await {
            Err(CoreError::Http { status: 404 }) if old.is_some() => {
                return Err(CoreError::plugin(
                    t::sources::THIS_REPOSITORY_ONLY_HAS_THE_OLDER.get(),
                ));
            }
            other => other?,
        };
        let mut offers = index.list.iter().flat_map(|l| &l.extensions);
        if !offers.any(|o| o.files.as_ref().is_some_and(|f| !f.program().is_empty())) {
            return Err(CoreError::plugin(t::sources::THIS_REPOSITORY_HAS_NO_SOURCES_THAT.get()));
        }
        self.keep(&url, &index)
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        self.store.remove_extension_repository(url)
    }

    async fn settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        let raw: Vec<RawSetting> = self.ask(self.request(source, "settings", json!({}))?).await?;
        Ok(raw.into_iter().filter_map(RawSetting::read).collect())
    }
    async fn change_setting(&self, source: &str, position: u32, value: SettingValue) -> Result<Vec<SourceSetting>> {
        let value = match value {
            SettingValue::Toggle { on } => json!(on),
            SettingValue::Text { value } => json!(value),
            SettingValue::Choices { values } => json!(values),
        };
        let raw: Vec<RawSetting> = self.ask(self.request(source, "change", json!({ "position": position, "value": value }))?).await?;
        Ok(raw.into_iter().filter_map(RawSetting::read).collect())
    }

    async fn find(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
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
        self.results(source, "search", json!({ "query": query, "page": page, "filters": changes })).await
    }
    async fn list(&self, source: &str, listing: Listing, page: u32) -> Result<SourceResults> {
        self.results(source, if listing == Listing::Popular { "popular" } else { "latest" }, json!({ "page": page })).await
    }
    async fn filters(&self, source: &str) -> Result<Vec<RawFilter>> {
        self.ask(self.request(source, "filters", json!({}))?).await
    }
    async fn details(&self, link: &SourceLink) -> Result<SourceDetails> {
        #[derive(Deserialize)]
        struct Found {
            manga: Value,
            author: Option<String>,
            artist: Option<String>,
            description: Option<String>,
            #[serde(default)]
            genres: Vec<String>,
            status: i64,
            site: Option<String>,
        }
        let manga = detail(&link.detail)?;
        let found: Found = self.ask(self.request(&link.source, "details", json!({ "manga": manga }))?).await?;
        let manga = read_manga(&link.source, found.manga);
        let some = |text: Option<String>| text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        Ok(SourceDetails {
            // Links go by the first address, even when the extension answers with another.
            link: SourceLink {
                title: if manga.title.is_empty() { link.title.clone() } else { manga.title },
                cover: manga.cover.or(link.cover.clone()),
                detail: manga.detail,
                ..link.clone()
            },
            authors: people([found.author, found.artist]),
            description: some(found.description),
            genres: found.genres.into_iter().filter_map(|g| some(Some(g))).collect(),
            status: status(found.status),
            url: some(found.site),
            direction: None,
        })
    }

    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let manga = detail(&link.detail)?;
        let chapters: Vec<Value> = self.ask(self.request(&link.source, "chapters", json!({ "manga": manga }))?).await?;
        Ok(chapters
            .into_iter()
            .map(|c| {
                let name = field(&c, "name");
                SourceChapter {
                    id: field(&c, "url"),
                    volume: volume(&name),
                    name,
                    // Below zero when nobody could tell.
                    number: c["known"].as_f64().filter(|n| *n >= 0.0).map(|n| n.to_string()),
                    group: Some(field(&c, "group")).filter(|g| !g.is_empty() && !g.eq_ignore_ascii_case("unknown")),
                    released_at: c["date"].as_i64().filter(|d| *d > 0).map(|d| d / 1000),
                    detail: Some(c.to_string()),
                }
            })
            .collect())
    }

    async fn pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let request = self.request(source, "pages", json!({ "chapter": detail(&chapter.detail)? }))?;
        let pages: Vec<Value> = self.ask(request).await?;
        Ok(pages.into_iter().map(|p| Self::address(source, "page", &p.to_string())).collect())
    }
    async fn site(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        self.ask(self.request(&link.source, "site", json!({ "chapter": detail(&chapter.detail)?, "manga": detail(&link.detail)? }))?).await
    }
}

impl DeviceSources {
    async fn results(&self, source: &str, what: &str, details: Value) -> Result<SourceResults> {
        #[derive(Deserialize)]
        struct Found {
            more: bool,
            items: Vec<Value>,
        }
        let found: Found = self.ask(self.request(source, what, details)?).await?;
        Ok(SourceResults { items: found.items.into_iter().map(|m| read_manga(source, m)).collect(), has_more: found.more })
    }
}

fn read_manga(source: &str, mut m: Value) -> SourceManga {
    // The cover's address can change, and the extension doesn't need it back.
    let cover = m.as_object_mut().and_then(|m| m.remove("cover"));
    SourceManga {
        id: field(&m, "url"),
        title: field(&m, "title"),
        cover: cover.and_then(|c| c.as_str().filter(|c| !c.is_empty()).map(|c| DeviceSources::address(source, "cover", c))),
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
    options: Option<Vec<SettingOption>>,
}

impl RawSetting {
    fn read(self) -> Option<SourceSetting> {
        let kind = match (self.on, self.text, self.choices, self.options) {
            (Some(on), ..) => SettingKind::Toggle { on },
            (_, Some(value), ..) => SettingKind::Text { value, hint: self.hint },
            (_, _, Some(values), Some(options)) => SettingKind::Choices { values, options },
            (.., Some(options)) => SettingKind::Choice { value: self.choice, options },
            _ => return None,
        };
        let (title, summary) = (self.title.unwrap_or_default(), plain_summary(self.summary));
        Some(SourceSetting { position: self.position, title, summary, enabled: self.enabled, kind })
    }
}

fn yes() -> bool {
    true
}

fn decode<T: Message + Default>(bytes: &[u8]) -> Result<T> {
    let mut unpacked = vec![];
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(bytes).take(4 * INDEX_LIMIT as u64).read_to_end(&mut unpacked).map_err(CoreError::plugin)?;
        &unpacked
    } else {
        bytes
    };
    T::decode(bytes).map_err(|_| not_an_index())
}

fn not_an_index() -> CoreError {
    CoreError::plugin(t::sources::THIS_ISNT_A_SOURCE_REPOSITORY_ITS.get())
}

/// Becomes a file name, so nothing else may be in it.
fn is_package(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn language(offer: &Offer) -> String {
    let mut all: Vec<_> = offer.sources.iter().map(|s| s.language.as_str()).collect();
    all.sort_unstable();
    all.dedup();
    if let [one] = all[..] { one.to_owned() } else { "all".into() }
}
fn icon(offer: &Offer) -> Option<String> {
    offer.files.as_ref().map(|f| f.icon.clone()).filter(|i| !i.is_empty())
}
/// 2 says that there is some among other things, which goes for nearly every large site.
fn is_mature(offer: &Offer) -> bool {
    offer.warning == 3
}

fn field(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}
fn detail(text: &Option<String>) -> Result<Value> {
    let missing = || CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_A_SERVER.get());
    serde_json::from_str(text.as_deref().ok_or_else(missing)?).map_err(CoreError::internal)
}
