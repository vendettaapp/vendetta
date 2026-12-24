//! Reads through a Suwayomi server, which runs Mihon extensions. Uses its GraphQL API, version 2.

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, Platform};
use crate::sources::*;
use crate::sources::catalogue::{FilterChange, FilterState, Listing, RawFilter, SourceDetails, people, status};
use crate::sources::matching::SourceChapter;
use crate::t;

pub struct Suwayomi {
    platform: Arc<dyn Platform>,
    url: String,
    pub authorization: Option<String>,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<Failure>,
}
#[derive(Deserialize)]
struct Failure {
    message: String,
}
#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawManga {
    id: i64,
    title: String,
    thumbnail_url: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawChapter {
    id: i64,
    name: String,
    chapter_number: f64,
    scanlator: Option<String>,
    source_order: i64,
    upload_date: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSource {
    id: String,
    name: String,
    lang: String,
    icon_url: Option<String>,
    is_configurable: bool,
    is_nsfw: bool,
    supports_latest: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawExtension {
    pkg_name: String,
    name: String,
    lang: String,
    version_name: String,
    icon_url: Option<String>,
    is_installed: bool,
    has_update: bool,
    is_obsolete: bool,
    is_nsfw: bool,
}

/// The fragments name fields apart, because GraphQL forbids one name with several types.
const SETTINGS: &str = "preferences { type: __typename
    ... on SwitchPreference { title summary visible enabled on: currentValue onDefault: default }
    ... on CheckBoxPreference { title summary visible enabled on: currentValue onDefault: default }
    ... on EditTextPreference { title summary visible enabled value: currentValue valueDefault: default dialogMessage }
    ... on ListPreference { title summary visible enabled value: currentValue valueDefault: default entries entryValues }
    ... on MultiSelectListPreference { title summary visible enabled values: currentValue valuesDefault: default entries entryValues }
}";

impl Suwayomi {
    pub fn new(platform: Arc<dyn Platform>, server: &SourceServer, password: Option<&str>) -> Self {
        let login = server.user.as_ref().map(|user| format!("{user}:{}", password.unwrap_or_default()));
        Self {
            platform,
            url: server.url.clone(),
            authorization: login.map(|l| format!("Basic {}", BASE64_STANDARD.encode(l))),
        }
    }

    async fn ask<T: DeserializeOwned>(&self, query: &str, variables: Value) -> Result<T> {
        let mut headers = HashMap::from([("content-type".to_owned(), "application/json".to_owned())]);
        headers.extend(self.authorization.iter().map(|a| ("authorization".to_owned(), a.clone())));
        let url = format!("{}/api/graphql", self.url);
        let request = HttpRequest {
            url: url.clone(),
            method: "POST".into(),
            headers,
            body: Some(json!({ "query": query, "variables": variables }).to_string().into_bytes()),
            allowed_hosts: vec![],
            cookies: false,
            // It answers once the website behind the source has.
            timeout_seconds: 90,
        };
        let response = self.platform.http(request).await?;
        // It answers "404 Not Found" to a wrong login, but still asks for one.
        if matches!(response.status, 401 | 403) || response.headers.contains_key("www-authenticate") {
            return Err(CoreError::plugin(match &self.authorization {
                Some(_) => t::sources::THE_SERVER_REFUSED_THE_USER_NAME.get(),
                None => t::sources::THE_SERVER_WANTS_A_USER_NAME.get(),
            }));
        }
        let response = match response.check(&url) {
            Err(CoreError::Http { status: 404 }) => return Err(CoreError::plugin(t::sources::THERE_IS_NO_SUWAYOMI_SERVER_AT.get())),
            other => other?,
        };
        let answer: Answer<T> = serde_json::from_slice(&response.body)
            .map_err(|e| CoreError::plugin(format!("This isn't a Suwayomi server that Vendetta knows: {e}")))?;
        match (answer.data, answer.errors.first()) {
            (Some(data), None) => Ok(data),
            (_, Some(e)) => Err(CoreError::plugin(plain_message(&e.message))),
            (None, None) => Err(CoreError::plugin(t::sources::THE_SERVER_SENT_AN_EMPTY_ANSWER.get())),
        }
    }

    fn absolute(&self, path: String) -> String {
        if path.starts_with('/') { format!("{}{path}", self.url) } else { path }
    }
}

#[async_trait::async_trait]
impl SourceProvider for Suwayomi {
    async fn check(&self) -> Result<()> {
        // Needs the login, unlike the version number.
        self.ask::<Value>("{ sources { totalCount } }", json!({})).await.map(drop)
    }

    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        #[derive(Deserialize)]
        struct Data {
            sources: Nodes<RawSource>,
        }
        let data: Data = self.ask("{ sources { nodes { id name lang iconUrl isConfigurable isNsfw supportsLatest } } }", json!({})).await?;
        let mut sources: Vec<_> = data
            .sources
            .nodes
            .into_iter()
            // Files on the server's own disk.
            .filter(|s| s.lang != "localsourcelang")
            .map(|s| ReadingSource {
                place: SourcePlace::Server,
                id: s.id,
                name: s.name,
                language: s.lang,
                icon: s.icon_url.map(|i| self.absolute(i)),
                has_settings: s.is_configurable,
                mature: s.is_nsfw,
                has_latest: s.supports_latest,
            })
            .collect();
        sources.sort_by_key(|s| (s.name.to_lowercase(), s.language.clone()));
        Ok(sources)
    }

    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        const FIELDS: &str = "pkgName name lang versionName iconUrl isInstalled hasUpdate isObsolete isNsfw";
        #[derive(Deserialize)]
        struct Known {
            extensions: Nodes<RawExtension>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Fetched {
            fetch_extensions: List,
        }
        #[derive(Deserialize)]
        struct List {
            extensions: Vec<RawExtension>,
        }
        let list = if refresh {
            let query = format!("mutation {{ fetchExtensions(input: {{}}) {{ extensions {{ {FIELDS} }} }} }}");
            self.ask::<Fetched>(&query, json!({})).await?.fetch_extensions.extensions
        } else {
            self.ask::<Known>(&format!("{{ extensions {{ nodes {{ {FIELDS} }} }} }}"), json!({})).await?.extensions.nodes
        };
        let mut list: Vec<_> = list
            .into_iter()
            .filter(|e| e.lang != "localsourcelang")
            .map(|e| Extension {
                id: e.pkg_name,
                name: e.name,
                language: e.lang,
                version: e.version_name,
                icon: e.icon_url.map(|i| self.absolute(i)),
                installed: e.is_installed,
                has_update: e.has_update,
                obsolete: e.is_obsolete,
                mature: e.is_nsfw,
            })
            .collect();
        list.sort_by_key(|e| e.name.to_lowercase());
        Ok(list)
    }

    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()> {
        let patch = match change {
            ExtensionChange::Install => json!({ "install": true }),
            ExtensionChange::Update => json!({ "update": true }),
            ExtensionChange::Uninstall => json!({ "uninstall": true }),
        };
        let query = "mutation($id: String!, $patch: UpdateExtensionPatchInput!) {
            updateExtension(input: { id: $id, patch: $patch }) { extension { isInstalled } } }";
        self.ask::<Value>(query, json!({ "id": id, "patch": patch })).await.map(drop)
    }

    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            extension_stores: Nodes<Store>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Store {
            name: String,
            index_url: String,
        }
        let data: Data = self.ask("{ extensionStores { nodes { name indexUrl } } }", json!({})).await?;
        Ok(data.extension_stores.nodes.into_iter().map(|s| ExtensionRepository { url: s.index_url, name: s.name }).collect())
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        let query = "mutation($url: String!) { addExtensionStore(input: { indexUrl: $url }) { extensionStore { name } } }";
        self.ask::<Value>(query, json!({ "url": url })).await.map(drop)
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        let query = "mutation($url: String!) { removeExtensionStore(input: { indexUrl: $url }) { extensionStore { name } } }";
        self.ask::<Value>(query, json!({ "url": url })).await.map(drop)
    }

    async fn settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        #[derive(Deserialize)]
        struct Data {
            source: Settings,
        }
        let query = format!("query($id: LongString!) {{ source(id: $id) {{ {SETTINGS} }} }}");
        Ok(settings(self.ask::<Data>(&query, json!({ "id": source })).await?.source))
    }

    async fn change_setting(&self, source: &str, position: u32, value: SettingValue) -> Result<Vec<SourceSetting>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            update_source_preference: Settings,
        }
        // The server wants a differently named field for each kind.
        let kinds: HashMap<u32, SettingKind> = self.settings(source).await?.into_iter().map(|s| (s.position, s.kind)).collect();
        let mut change = json!({ "position": position });
        match (value, kinds.get(&position)) {
            (SettingValue::Toggle { on }, Some(SettingKind::Toggle { .. })) => {
                let raw = self.raw_kind(source, position).await?;
                change[if raw == "CheckBoxPreference" { "checkBoxState" } else { "switchState" }] = json!(on);
            }
            (SettingValue::Text { value }, Some(SettingKind::Text { .. })) => change["editTextState"] = json!(value),
            (SettingValue::Text { value }, Some(SettingKind::Choice { .. })) => change["listState"] = json!(value),
            (SettingValue::Choices { values }, Some(SettingKind::Choices { .. })) => change["multiSelectState"] = json!(values),
            _ => return Err(CoreError::plugin(t::sources::THE_SOURCES_SETTINGS_CHANGED_OPEN_THEM.get())),
        }
        let query = format!(
            "mutation($source: LongString!, $change: SourcePreferenceChangeInput!) {{
                updateSourcePreference(input: {{ source: $source, change: $change }}) {{ {SETTINGS} }} }}"
        );
        let data: Data = self.ask(&query, json!({ "source": source, "change": change })).await?;
        Ok(settings(data.update_source_preference))
    }

    async fn find(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let changes: Vec<_> = filters.iter().map(change).collect();
        self.results(json!({ "source": source, "type": "SEARCH", "page": page, "query": query, "filters": changes })).await
    }
    async fn list(&self, source: &str, listing: Listing, page: u32) -> Result<SourceResults> {
        self.results(json!({ "source": source, "type": if listing == Listing::Popular { "POPULAR" } else { "LATEST" }, "page": page })).await
    }

    async fn filters(&self, source: &str) -> Result<Vec<RawFilter>> {
        // The fragments name fields apart, because GraphQL forbids one name with several types.
        const ONE: &str = "type: __typename
            ... on HeaderFilter { name } ... on TextFilter { name } ... on TriStateFilter { name }
            ... on CheckBoxFilter { name on: default } ... on SelectFilter { name values index: default }
            ... on SortFilter { name values sort: default { index ascending } }";
        let query = format!("query($id: LongString!) {{ source(id: $id) {{ filters {{ {ONE} ... on GroupFilter {{ name filters {{ {ONE} }} }} }} }} }}");
        let mut data: Value = self.ask(&query, json!({ "id": source })).await?;
        let mut filters = data["source"]["filters"].take();
        tidy(&mut filters);
        serde_json::from_value(filters).map_err(CoreError::internal)
    }

    async fn details(&self, link: &SourceLink) -> Result<SourceDetails> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            fetch_manga_and_chapters: One,
        }
        #[derive(Deserialize)]
        struct One {
            manga: Details,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Details {
            title: String,
            thumbnail_url: Option<String>,
            author: Option<String>,
            artist: Option<String>,
            description: Option<String>,
            genre: Vec<String>,
            status: String,
            real_url: Option<String>,
        }
        let mutation = "mutation($id: Int!) {
            fetchMangaAndChapters(input: { id: $id, fetchManga: true, fetchChapters: false }) {
                manga { title thumbnailUrl author artist description genre status realUrl } } }";
        let manga = self.ask::<Data>(mutation, json!({ "id": number(&link.manga)? })).await?.fetch_manga_and_chapters.manga;
        let statuses = ["UNKNOWN", "ONGOING", "COMPLETED", "LICENSED", "PUBLISHING_FINISHED", "CANCELLED", "ON_HIATUS"];
        Ok(SourceDetails {
            link: SourceLink { title: manga.title, cover: manga.thumbnail_url.map(|t| self.absolute(t)).or(link.cover.clone()), ..link.clone() },
            authors: people([manga.author, manga.artist]),
            description: manga.description.filter(|d| !d.trim().is_empty()),
            genres: manga.genre,
            status: statuses.iter().position(|s| *s == manga.status).and_then(|i| status(i as i64)),
            url: manga.real_url,
        })
    }

    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            fetch_manga_and_chapters: List,
        }
        #[derive(Deserialize)]
        struct List {
            chapters: Vec<RawChapter>,
        }
        let mutation = "mutation($id: Int!) {
            fetchMangaAndChapters(input: { id: $id, fetchManga: false, fetchChapters: true }) {
                chapters { id name chapterNumber scanlator sourceOrder uploadDate } } }";
        let mut list = match self.ask::<Data>(mutation, json!({ "id": number(&link.manga)? })).await {
            Ok(d) => d.fetch_manga_and_chapters.chapters,
            Err(CoreError::Plugin { reason }) if reason == "No chapters found" => vec![],
            Err(e) => return Err(e),
        };
        list.sort_by_key(|c| std::cmp::Reverse(c.source_order));
        Ok(list
            .into_iter()
            .map(|c| SourceChapter {
                detail: None,
                id: c.id.to_string(),
                volume: volume(&c.name),
                name: c.name,
                // Below zero when the extension couldn't tell.
                number: (c.chapter_number >= 0.0).then(|| c.chapter_number.to_string()),
                group: c.scanlator.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown")),
                released_at: c.upload_date.and_then(|d| d.parse::<i64>().ok()).filter(|d| *d > 0).map(|d| d / 1000),
            })
            .collect())
    }

    async fn pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            fetch_chapter_pages: Pages,
        }
        #[derive(Deserialize)]
        struct Pages {
            pages: Vec<String>,
        }
        let mutation = "mutation($id: Int!) { fetchChapterPages(input: { chapterId: $id }) { pages } }";
        let data: Data = self.ask(mutation, json!({ "id": number(&chapter.id)? })).await?;
        Ok(data.fetch_chapter_pages.pages.into_iter().map(|p| self.absolute(p)).collect())
    }

    async fn site(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Data {
            chapter: Found,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Found {
            real_url: Option<String>,
            manga: Series,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Series {
            real_url: Option<String>,
        }
        let query = "query($id: Int!) { chapter(id: $id) { realUrl manga { realUrl } } }";
        let found = self.ask::<Data>(query, json!({ "id": number(&chapter.id)? })).await?.chapter;
        Ok(found.real_url.or(found.manga.real_url))
    }
}

/// Groups are never in groups.
fn change(f: &FilterChange) -> Value {
    let state = match &f.state {
        FilterState::Select(i) => json!({ "selectState": i }),
        FilterState::Text(t) => json!({ "textState": t }),
        FilterState::CheckBox(on) => json!({ "checkBoxState": on }),
        FilterState::TriState(i) => {
            let name = ["IGNORE", "INCLUDE", "EXCLUDE"][usize::from(*i).min(2)];
            json!({ "triState": name })
        },
        FilterState::Sort(s) => json!({ "sortState": { "index": s.index, "ascending": s.ascending } }),
    };
    f.path.iter().rev().fold(Value::Null, |inner, position| {
        let mut one = if inner.is_null() { state.clone() } else { json!({ "groupChange": inner }) };
        one["position"] = json!(position);
        one
    })
}
/// Into what the device's host answers.
fn tidy(filters: &mut Value) {
    for f in filters.as_array_mut().into_iter().flatten() {
        let kind = f["type"].as_str().unwrap_or_default().trim_end_matches("Filter").to_owned();
        f["type"] = json!(kind);
        for name in ["on", "index", "sort"] {
            if let Some(state) = f.as_object_mut().and_then(|f| f.remove(name)) {
                f["state"] = state;
            }
        }
        tidy(&mut f["filters"]);
    }
}

impl Suwayomi {
    async fn results(&self, input: Value) -> Result<SourceResults> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            fetch_source_manga: Page,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            has_next_page: bool,
            mangas: Vec<RawManga>,
        }
        let mutation = "mutation($input: FetchSourceMangaInput!) { fetchSourceManga(input: $input) { hasNextPage mangas { id title thumbnailUrl } } }";
        let found = self.ask::<Data>(mutation, json!({ "input": input })).await?.fetch_source_manga;
        let items = found.mangas.into_iter().map(|m| SourceManga {
            id: m.id.to_string(),
            title: m.title,
            detail: None,
            cover: m.thumbnail_url.map(|t| self.absolute(t)),
        });
        Ok(SourceResults { items: items.collect(), has_more: found.has_next_page })
    }

    async fn raw_kind(&self, source: &str, position: u32) -> Result<String> {
        let query = "query($id: LongString!) { source(id: $id) { preferences { type: __typename } } }";
        let data: Value = self.ask(query, json!({ "id": source })).await?;
        Ok(data["source"]["preferences"][position as usize]["type"].as_str().unwrap_or_default().to_owned())
    }
}

#[derive(Deserialize)]
struct Settings {
    preferences: Vec<RawSetting>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSetting {
    r#type: String,
    title: Option<String>,
    summary: Option<String>,
    visible: bool,
    enabled: bool,
    on: Option<bool>,
    on_default: Option<bool>,
    value: Option<String>,
    value_default: Option<String>,
    values: Option<Vec<String>>,
    values_default: Option<Vec<String>>,
    dialog_message: Option<String>,
    #[serde(default)]
    entries: Vec<String>,
    #[serde(default)]
    entry_values: Vec<String>,
}

fn settings(raw: Settings) -> Vec<SourceSetting> {
    let one = |(position, s): (usize, RawSetting)| {
        let options = || s.entry_values.iter().zip(&s.entries).map(|(v, t)| SettingOption { value: v.clone(), title: t.clone() }).collect();
        let value = s.value.clone().or(s.value_default.clone());
        let kind = match s.r#type.as_str() {
            "SwitchPreference" | "CheckBoxPreference" => SettingKind::Toggle { on: s.on.or(s.on_default).unwrap_or(false) },
            "EditTextPreference" => SettingKind::Text { value: value.unwrap_or_default(), hint: s.dialog_message.clone() },
            "ListPreference" => SettingKind::Choice { value, options: options() },
            "MultiSelectListPreference" => {
                SettingKind::Choices { values: s.values.clone().or(s.values_default.clone()).unwrap_or_default(), options: options() }
            }
            _ => return None,
        };
        let summary = plain_summary(s.summary);
        s.visible.then(|| SourceSetting { position: position as u32, title: s.title.unwrap_or_default(), summary, enabled: s.enabled, kind })
    };
    raw.preferences.into_iter().enumerate().filter_map(one).collect()
}

fn number(id: &str) -> Result<i64> {
    id.parse().map_err(|_| CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_ANOTHER_KIND.get()))
}

/// The server puts a Java exception with its whole trace in the message.
fn plain_message(message: &str) -> String {
    let message = message.split_once(" : ").filter(|(start, _)| start.starts_with("Exception while")).map_or(message, |(_, rest)| rest);
    let line = message.lines().next().unwrap_or_default().trim();
    if line.is_empty() || line == "null" { t::sources::THE_SOURCE_FAILED_WITHOUT_SAYING_WHY.get().into() } else { line.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_translate_both_ways() {
        let mut raw = json!([{ "type": "SelectFilter", "name": "A", "values": ["x"], "index": 0 }, { "type": "GroupFilter", "name": "G", "filters": [{ "type": "CheckBoxFilter", "name": "B", "on": true }] }]);
        tidy(&mut raw);
        let raw: Vec<RawFilter> = serde_json::from_value(raw).unwrap();
        assert!(matches!(&raw[1], RawFilter::Group { filters, .. } if matches!(filters[0], RawFilter::CheckBox { state: true, .. })));
        let nested = change(&FilterChange { path: vec![1, 0], state: FilterState::CheckBox(false) });
        assert_eq!(nested, json!({ "position": 1, "groupChange": { "position": 0, "checkBoxState": false } }));
    }

    #[test]
    fn java_traces_become_one_line() {
        let raw = "Exception while fetching data (/fetchSourceManga) : HTTP error 403\r\n\r\njava.io.IOException: HTTP error 403\n\tat a.b";
        assert_eq!(plain_message(raw), "HTTP error 403");
        assert_eq!(plain_message("No chapters found"), "No chapters found");
    }
}
