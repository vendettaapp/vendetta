//! The sources of a Suwayomi server, which runs Mihon extensions. Uses version 2 of its GraphQL API.

use std::collections::HashMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{CoreError, Result, SourceFault};
use crate::library::text_search::NameKey;
use crate::series::chapter_numbers::round_chapter_number;
use crate::sources::*;
use crate::sources::catalog::{FilterChange, FilterState, SourceListing, SourceFilter, SourceDetails, split_names, status_name};
use crate::sources::extensions::index_url_candidates;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::progress::RemoteProgress;
use crate::sources::servers::{ServerAccess, check_response};
use crate::t;

pub(crate) struct Suwayomi(pub ServerAccess);

#[derive(Deserialize)]
struct GraphqlResponse<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphqlError>,
}
#[derive(Deserialize)]
struct GraphqlError {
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

/// The fragments use aliases, because GraphQL doesn't allow fields with the same name but different types.
const SETTINGS: &str = "preferences { type: __typename
    ... on SwitchPreference { title summary visible enabled on: currentValue onDefault: default }
    ... on CheckBoxPreference { title summary visible enabled on: currentValue onDefault: default }
    ... on EditTextPreference { title summary visible enabled value: currentValue valueDefault: default dialogMessage }
    ... on ListPreference { title summary visible enabled value: currentValue valueDefault: default entries entryValues }
    ... on MultiSelectListPreference { title summary visible enabled values: currentValue valuesDefault: default entries entryValues }
}";

impl Suwayomi {
    async fn query<T: DeserializeOwned>(&self, query: &str, variables: Value) -> Result<T> {
        let body = json!({ "query": query, "variables": variables });
        match self.send_query(&body).await {
            // The token has expired, or there is none yet.
            Err(CoreError::Source { fault: SourceFault::ServerLoginFailed, .. }) if self.0.fetch_token().await? => self.send_query(&body).await,
            other => other,
        }
    }
    async fn send_query<T: DeserializeOwned>(&self, body: &Value) -> Result<T> {
        // The timeout is long because the server waits for the website of the source.
        let response = self.0.send("/api/graphql", Some(body), 90).await?;
        // A wrong login leads to "404 Not Found" with a header that asks for a login.
        if matches!(response.status, 401 | 403) || response.headers.contains_key("www-authenticate") {
            return Err(self.0.login_error());
        }
        let response = match check_response(response) {
            Err(CoreError::Http { status: 404 }) => return Err(CoreError::plugin(t::sources::THERE_IS_NO_SUWAYOMI_SERVER_AT.get())),
            other => other?,
        };
        let parsed: GraphqlResponse<T> = serde_json::from_slice(&response.body)
            .map_err(|e| CoreError::plugin(format!("This isn't a Suwayomi server that Vendetta knows: {e}")))?;
        match (parsed.data, parsed.errors.first()) {
            (Some(data), None) => Ok(data),
            (_, Some(e)) if e.message.to_lowercase().contains("unauthorized") => Err(self.0.login_error()),
            (_, Some(e)) => Err(crate::failures::parse_error_message(&first_error_line(&e.message))),
            (None, None) => Err(CoreError::plugin(t::sources::THE_SERVER_SENT_AN_EMPTY_ANSWER.get())),
        }
    }

    fn image_url(&self, path: String) -> String {
        if path.starts_with('/') { self.0.image_url(&path) } else { path }
    }
}

#[async_trait::async_trait]
impl SourceProvider for Suwayomi {
    async fn check_connection(&self) -> Result<()> {
        // Needs the login, unlike the query for the version.
        self.query::<Value>("{ sources { totalCount } }", json!({})).await.map(drop)
    }

    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        #[derive(Deserialize)]
        struct SourcesData {
            sources: Nodes<RawSource>,
        }
        let data: SourcesData = self.query("{ sources { nodes { id name lang iconUrl isConfigurable isNsfw supportsLatest } } }", json!({})).await?;
        let mut sources: Vec<_> = data
            .sources
            .nodes
            .into_iter()
            // The source for files on the server's disk.
            .filter(|s| s.lang != "localsourcelang")
            .map(|s| ReadingSource {
                backend: SourceBackend::Server,
                id: s.id,
                name: s.name,
                language: s.lang,
                icon: s.icon_url.map(|i| self.image_url(i)),
                has_settings: s.is_configurable,
                is_mature: s.is_nsfw,
                has_latest: s.supports_latest,
            })
            .collect();
        sources.sort_by_cached_key(|s| (NameKey::new(&s.name), s.language.clone()));
        Ok(sources)
    }

    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        const FIELDS: &str = "pkgName name lang versionName iconUrl isInstalled hasUpdate isObsolete isNsfw";
        #[derive(Deserialize)]
        struct ExtensionsData {
            extensions: Nodes<RawExtension>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct FetchExtensionsData {
            fetch_extensions: ExtensionList,
        }
        #[derive(Deserialize)]
        struct ExtensionList {
            extensions: Vec<RawExtension>,
        }
        let list = if refresh {
            let query = format!("mutation {{ fetchExtensions(input: {{}}) {{ extensions {{ {FIELDS} }} }} }}");
            self.query::<FetchExtensionsData>(&query, json!({})).await?.fetch_extensions.extensions
        } else {
            self.query::<ExtensionsData>(&format!("{{ extensions {{ nodes {{ {FIELDS} }} }} }}"), json!({})).await?.extensions.nodes
        };
        let mut list: Vec<_> = list
            .into_iter()
            .filter(|e| e.lang != "localsourcelang")
            .map(|e| Extension {
                id: e.pkg_name,
                name: e.name,
                language: e.lang,
                version: e.version_name,
                icon: e.icon_url.map(|i| self.image_url(i)),
                is_installed: e.is_installed,
                has_update: e.has_update,
                is_obsolete: e.is_obsolete,
                is_mature: e.is_nsfw,
            })
            .collect();
        list.sort_by_cached_key(|e| NameKey::new(&e.name));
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
        self.query::<Value>(query, json!({ "id": id, "patch": patch })).await.map(drop)
    }

    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RepositoriesData {
            extension_stores: Nodes<ExtensionStore>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ExtensionStore {
            name: String,
            index_url: String,
        }
        let data: RepositoriesData = self.query("{ extensionStores { nodes { name indexUrl } } }", json!({})).await?;
        Ok(data.extension_stores.nodes.into_iter().map(|s| ExtensionRepository { url: s.index_url, name: s.name }).collect())
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        let query = "mutation($url: String!) { addExtensionStore(input: { indexUrl: $url }) { extensionStore { name } } }";
        let mut first_error = None;
        // Tries the url as typed last, for older servers that need another index format.
        for candidate in index_url_candidates(url).into_iter().chain([url.to_owned()]) {
            match self.query::<Value>(query, json!({ "url": candidate })).await {
                Ok(_) => return Ok(()),
                Err(e @ (CoreError::Network { .. } | CoreError::Source { .. })) => return Err(e),
                Err(e) => first_error = first_error.or(Some(e)),
            }
        }
        first_error.map_or(Ok(()), Err)
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        let query = "mutation($url: String!) { removeExtensionStore(input: { indexUrl: $url }) { extensionStore { name } } }";
        self.query::<Value>(query, json!({ "url": url })).await.map(drop)
    }

    async fn fetch_settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        #[derive(Deserialize)]
        struct SettingsData {
            source: Preferences,
        }
        let query = format!("query($id: LongString!) {{ source(id: $id) {{ {SETTINGS} }} }}");
        Ok(to_source_settings(self.query::<SettingsData>(&query, json!({ "id": source })).await?.source))
    }

    async fn change_setting(&self, source: &str, position: u32, value: SourceSettingValue) -> Result<Vec<SourceSetting>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SettingsData {
            update_source_preference: Preferences,
        }
        // The API has a different field for each kind of setting.
        let kinds: HashMap<u32, SourceSettingKind> = self.fetch_settings(source).await?.into_iter().map(|s| (s.position, s.kind)).collect();
        let mut change = json!({ "position": position });
        match (value, kinds.get(&position)) {
            (SourceSettingValue::Toggle { is_on: on }, Some(SourceSettingKind::Toggle { .. })) => {
                let preference_type = self.preference_type(source, position).await?;
                change[if preference_type == "CheckBoxPreference" { "checkBoxState" } else { "switchState" }] = json!(on);
            }
            (SourceSettingValue::Text { value }, Some(SourceSettingKind::Text { .. })) => change["editTextState"] = json!(value),
            (SourceSettingValue::Text { value }, Some(SourceSettingKind::Choice { .. })) => change["listState"] = json!(value),
            (SourceSettingValue::MultiChoice { values }, Some(SourceSettingKind::MultiChoice { .. })) => change["multiSelectState"] = json!(values),
            _ => return Err(CoreError::plugin(t::sources::THE_SOURCES_SETTINGS_CHANGED_OPEN_THEM.get())),
        }
        let query = format!(
            "mutation($source: LongString!, $change: SourcePreferenceChangeInput!) {{
                updateSourcePreference(input: {{ source: $source, change: $change }}) {{ {SETTINGS} }} }}"
        );
        let data: SettingsData = self.query(&query, json!({ "source": source, "change": change })).await?;
        Ok(to_source_settings(data.update_source_preference))
    }

    async fn search_with_filters(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let changes: Vec<_> = filters.iter().map(filter_change_json).collect();
        self.fetch_results(json!({ "source": source, "type": "SEARCH", "page": page, "query": query, "filters": changes })).await
    }
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        self.fetch_results(json!({ "source": source, "type": if listing == SourceListing::Popular { "POPULAR" } else { "LATEST" }, "page": page })).await
    }

    async fn fetch_filters(&self, source: &str) -> Result<Vec<SourceFilter>> {
        // The fragments use aliases, because GraphQL doesn't allow fields with the same name but different types.
        const FILTER_FIELDS: &str = "type: __typename
            ... on HeaderFilter { name } ... on TextFilter { name } ... on TriStateFilter { name }
            ... on CheckBoxFilter { name on: default } ... on SelectFilter { name values index: default }
            ... on SortFilter { name values sort: default { index ascending } }";
        let query = format!("query($id: LongString!) {{ source(id: $id) {{ filters {{ {FILTER_FIELDS} ... on GroupFilter {{ name filters {{ {FILTER_FIELDS} }} }} }} }} }}");
        let mut data: Value = self.query(&query, json!({ "id": source })).await?;
        let mut filters = data["source"]["filters"].take();
        normalize_filters(&mut filters);
        serde_json::from_value(filters).map_err(CoreError::internal)
    }

    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct DetailsData {
            fetch_manga_and_chapters: DetailsPayload,
        }
        #[derive(Deserialize)]
        struct DetailsPayload {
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
        let manga = self.query::<DetailsData>(mutation, json!({ "id": parse_id(&link.manga)? })).await?.fetch_manga_and_chapters.manga;
        let statuses = ["UNKNOWN", "ONGOING", "COMPLETED", "LICENSED", "PUBLISHING_FINISHED", "CANCELLED", "ON_HIATUS"];
        Ok(SourceDetails {
            link: SourceLink { title: manga.title, cover: manga.thumbnail_url.map(|t| self.image_url(t)).or(link.cover.clone()), ..link.clone() },
            authors: split_names([manga.author, manga.artist]),
            description: manga.description.filter(|d| !d.trim().is_empty()),
            genres: manga.genre,
            status: statuses.iter().position(|s| *s == manga.status).and_then(|i| status_name(i as i64)),
            url: manga.real_url,
            links: vec![],
            direction: None,
        })
    }

    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ChaptersData {
            fetch_manga_and_chapters: ChaptersPayload,
        }
        #[derive(Deserialize)]
        struct ChaptersPayload {
            chapters: Vec<RawChapter>,
        }
        let mutation = "mutation($id: Int!) {
            fetchMangaAndChapters(input: { id: $id, fetchManga: false, fetchChapters: true }) {
                chapters { id name chapterNumber scanlator sourceOrder uploadDate } } }";
        let mut list = match self.query::<ChaptersData>(mutation, json!({ "id": parse_id(&link.manga)? })).await {
            Ok(d) => d.fetch_manga_and_chapters.chapters,
            Err(CoreError::Source { reason: Some(reason), .. }) if reason == "No chapters found" => vec![],
            Err(e) => return Err(e),
        };
        list.sort_by_key(|c| std::cmp::Reverse(c.source_order));
        Ok(list
            .into_iter()
            .map(|c| SourceChapter {
                detail: None,
                id: c.id.to_string(),
                volume: parse_volume(&c.name),
                name: c.name,
                // Negative if the extension couldn't find a number.
                number: (c.chapter_number >= 0.0).then(|| round_chapter_number(c.chapter_number).to_string()),
                group: c.scanlator.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown")),
                released_at: c.upload_date.and_then(|d| d.parse::<i64>().ok()).filter(|d| *d > 0).map(|d| d / 1000),
            })
            .collect())
    }

    async fn fetch_pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PagesData {
            fetch_chapter_pages: Pages,
        }
        #[derive(Deserialize)]
        struct Pages {
            pages: Vec<String>,
        }
        let mutation = "mutation($id: Int!) { fetchChapterPages(input: { chapterId: $id }) { pages } }";
        let data: PagesData = self.query(mutation, json!({ "id": parse_id(&chapter.id)? })).await?;
        Ok(data.fetch_chapter_pages.pages.into_iter().map(|p| self.image_url(p)).collect())
    }

    async fn chapter_url(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct ChapterData {
            chapter: ChapterUrl,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ChapterUrl {
            real_url: Option<String>,
            manga: SeriesUrl,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SeriesUrl {
            real_url: Option<String>,
        }
        let query = "query($id: Int!) { chapter(id: $id) { realUrl manga { realUrl } } }";
        let chapter_data = self.query::<ChapterData>(query, json!({ "id": parse_id(&chapter.id)? })).await?.chapter;
        Ok(chapter_data.real_url.or(chapter_data.manga.real_url))
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        #[derive(Deserialize)]
        struct ProgressData {
            chapters: Nodes<ChapterProgress>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ChapterProgress {
            id: i64,
            is_read: bool,
            last_page_read: u32,
            /// Seconds since 1970, as a string.
            last_read_at: Option<String>,
            /// Negative until the chapter was opened once.
            page_count: i64,
        }
        let query = "query($id: Int!) { chapters(condition: { mangaId: $id }) { nodes { id isRead lastPageRead lastReadAt pageCount } } }";
        let chapters = self.query::<ProgressData>(query, json!({ "id": parse_id(&link.manga)? })).await?.chapters.nodes;
        Ok(chapters.into_iter().filter(|c| c.is_read || c.last_page_read > 0).map(|c| {
            let at = c.last_read_at.and_then(|t| t.parse().ok()).unwrap_or(0);
            (c.id.to_string(), RemoteProgress { page: c.last_page_read, page_count: c.page_count.max(0) as u32, is_finished: c.is_read, read_at: at })
        }).collect())
    }
    async fn save_progress(&self, _: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        let mutation = "mutation($id: Int!, $page: Int!, $isRead: Boolean!) { updateChapter(input: { id: $id, patch: { lastPageRead: $page, isRead: $isRead } }) { chapter { id } } }";
        self.query::<Value>(mutation, json!({ "id": parse_id(&chapter.id)?, "page": progress.page, "isRead": progress.is_finished })).await.map(drop)
    }
    async fn mark_chapters(&self, _: &SourceLink, chapters: &[&SourceChapter], is_read: bool) -> Result<()> {
        let ids = chapters.iter().map(|c| parse_id(&c.id)).collect::<Result<Vec<_>>>()?;
        let mutation = "mutation($ids: [Int!]!, $isRead: Boolean!) { updateChapters(input: { ids: $ids, patch: { lastPageRead: 0, isRead: $isRead } }) { chapters { id } } }";
        self.query::<Value>(mutation, json!({ "ids": ids, "isRead": is_read })).await.map(drop)
    }
}

/// The API's format of a changed filter. Groups never contain other groups.
fn filter_change_json(filter: &FilterChange) -> Value {
    let state = match &filter.state {
        FilterState::Select(i) => json!({ "selectState": i }),
        FilterState::Text(t) => json!({ "textState": t }),
        FilterState::CheckBox(on) => json!({ "checkBoxState": on }),
        FilterState::TriState(i) => {
            let name = ["IGNORE", "INCLUDE", "EXCLUDE"][usize::from(*i).min(2)];
            json!({ "triState": name })
        },
        FilterState::Sort(s) => json!({ "sortState": { "index": s.index, "ascending": s.ascending } }),
    };
    filter.path.iter().rev().fold(Value::Null, |inner, position| {
        let mut change = if inner.is_null() { state.clone() } else { json!({ "groupChange": inner }) };
        change["position"] = json!(position);
        change
    })
}
/// Converts filters to the format that extensions on the device return.
fn normalize_filters(filters: &mut Value) {
    for f in filters.as_array_mut().into_iter().flatten() {
        let kind = f["type"].as_str().unwrap_or_default().trim_end_matches("Filter").to_owned();
        f["type"] = json!(kind);
        for name in ["on", "index", "sort"] {
            if let Some(state) = f.as_object_mut().and_then(|f| f.remove(name)) {
                f["state"] = state;
            }
        }
        normalize_filters(&mut f["filters"]);
    }
}

impl Suwayomi {
    async fn fetch_results(&self, input: Value) -> Result<SourceResults> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SeriesData {
            fetch_source_manga: SeriesPage,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SeriesPage {
            has_next_page: bool,
            mangas: Vec<RawManga>,
        }
        let mutation = "mutation($input: FetchSourceMangaInput!) { fetchSourceManga(input: $input) { hasNextPage mangas { id title thumbnailUrl } } }";
        let series = self.query::<SeriesData>(mutation, json!({ "input": input })).await?.fetch_source_manga;
        let items = series.mangas.into_iter().map(|m| SourceManga {
            id: m.id.to_string(),
            title: m.title,
            detail: None,
            cover: m.thumbnail_url.map(|t| self.image_url(t)),
        });
        Ok(SourceResults { items: items.collect(), has_more: series.has_next_page })
    }

    async fn preference_type(&self, source: &str, position: u32) -> Result<String> {
        let query = "query($id: LongString!) { source(id: $id) { preferences { type: __typename } } }";
        let data: Value = self.query(query, json!({ "id": source })).await?;
        Ok(data["source"]["preferences"][position as usize]["type"].as_str().unwrap_or_default().to_owned())
    }
}

#[derive(Deserialize)]
struct Preferences {
    preferences: Vec<RawPreference>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPreference {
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

fn to_source_settings(raw: Preferences) -> Vec<SourceSetting> {
    let convert = |(position, s): (usize, RawPreference)| {
        let options = || s.entry_values.iter().zip(&s.entries).map(|(v, t)| SourceSettingOption { value: v.clone(), title: t.clone() }).collect();
        let value = s.value.clone().or(s.value_default.clone());
        let kind = match s.r#type.as_str() {
            "SwitchPreference" | "CheckBoxPreference" => SourceSettingKind::Toggle { is_on: s.on.or(s.on_default).unwrap_or(false) },
            "EditTextPreference" => SourceSettingKind::Text { value: value.unwrap_or_default(), hint: s.dialog_message.clone() },
            "ListPreference" => SourceSettingKind::Choice { value, options: options() },
            "MultiSelectListPreference" => {
                SourceSettingKind::MultiChoice { values: s.values.clone().or(s.values_default.clone()).unwrap_or_default(), options: options() }
            }
            _ => return None,
        };
        let summary = clean_summary(s.summary);
        s.visible.then(|| SourceSetting { position: position as u32, title: s.title.unwrap_or_default(), summary, is_enabled: s.enabled, kind })
    };
    raw.preferences.into_iter().enumerate().filter_map(convert).collect()
}

fn parse_id(id: &str) -> Result<i64> {
    id.parse().map_err(|_| CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_ANOTHER_KIND.get()))
}

/// The first line of an error message. The server includes the whole stack trace of Java exceptions.
fn first_error_line(message: &str) -> String {
    let message = message.split_once(" : ").filter(|(start, _)| start.starts_with("Exception while")).map_or(message, |(_, rest)| rest);
    let line = message.lines().next().unwrap_or_default().trim();
    if line.is_empty() || line == "null" { t::sources::THE_SOURCE_FAILED_WITHOUT_SAYING_WHY.get().into() } else { line.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_convert_in_both_directions() {
        let mut raw = json!([{ "type": "SelectFilter", "name": "A", "values": ["x"], "index": 0 }, { "type": "GroupFilter", "name": "G", "filters": [{ "type": "CheckBoxFilter", "name": "B", "on": true }] }]);
        normalize_filters(&mut raw);
        let raw: Vec<SourceFilter> = serde_json::from_value(raw).unwrap();
        assert!(matches!(&raw[1], SourceFilter::Group { filters, .. } if matches!(filters[0], SourceFilter::CheckBox { state: true, .. })));
        let nested = filter_change_json(&FilterChange { path: vec![1, 0], state: FilterState::CheckBox(false) });
        assert_eq!(nested, json!({ "position": 1, "groupChange": { "position": 0, "checkBoxState": false } }));
    }

    #[test]
    fn java_traces_are_shortened() {
        let raw = "Exception while fetching data (/fetchSourceManga) : HTTP error 403\r\n\r\njava.io.IOException: HTTP error 403\n\tat a.b";
        assert_eq!(first_error_line(raw), "HTTP error 403");
        assert_eq!(first_error_line("No chapters found"), "No chapters found");
    }
}
