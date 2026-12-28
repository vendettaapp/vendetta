//! The source for a Kavita media server. Uses its REST API as of version 0.8.9, the first one with API keys.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::error::{CoreError, Result};
use crate::series::chapters::normalize_number;
use crate::sources::catalog::{FilterChange, FilterState, SourceListing, SourceFilter, SortState, SourceDetails};
use crate::sources::local_files::sort_newest_first_by;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::file_names::chapter_label;
use crate::sources::progress::RemoteProgress;
use crate::sources::servers::{ServerAccess, validate_id, server_filters};
use crate::{dates, t};
use super::*;

const PER_PAGE: usize = 40;
/// The number that Kavita uses if there is none, and the number of the volume with specials.
const NO_NUMBER: f64 = -100_000.0;
const SPECIALS_VOLUME: f64 = 100_000.0;
/// Dates that aren't set are in the year 1.
const UNSET_DATE_PREFIX: &str = "0001";
/// The file format of text books.
const EPUB_FORMAT: u32 = 3;

/// The fields that Kavita can filter by, as in its API.
mod field {
    pub const NAME: u32 = 1;
    pub const STATUS: u32 = 2;
    pub const GENRE: u32 = 18;
    pub const LIBRARY: u32 = 19;
}
/// The comparisons of filters, as in Kavita's API.
mod comparison {
    pub const EQUAL: u32 = 0;
    pub const CONTAINS: u32 = 5;
    pub const MATCHES: u32 = 7;
    pub const NOT_CONTAINS: u32 = 8;
}
/// The sort fields for name, newest chapter and date added.
const SORT_FIELDS: [u32; 3] = [1, 4, 2];
/// In the order of the numbers in Kavita's API.
fn status_names() -> [&'static str; 5] {
    [t::filters::ONGOING.get(), t::filters::ON_HIATUS.get(), t::filters::COMPLETED.get(), t::filters::CANCELED.get(), t::servers::ENDED.get()]
}

pub(crate) struct Kavita(pub ServerAccess);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Series {
    id: u32,
    name: String,
    library_id: u32,
    #[serde(default)]
    format: Option<u32>,
}
#[derive(Deserialize)]
struct Library {
    id: u32,
    name: String,
}
#[derive(Deserialize)]
struct Genre {
    id: u32,
    title: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct SeriesMetadata {
    summary: Option<String>,
    genres: Vec<Named>,
    writers: Vec<Named>,
    pencillers: Vec<Named>,
    publication_status: Option<usize>,
    /// Separated by commas.
    web_links: Option<String>,
}
#[derive(Deserialize)]
struct Named {
    #[serde(alias = "title")]
    name: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Volume {
    min_number: f64,
    chapters: Vec<Chapter>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Chapter {
    id: u32,
    range: Option<String>,
    min_number: f64,
    #[serde(default)]
    is_special: bool,
    title: Option<String>,
    title_name: Option<String>,
    release_date: Option<String>,
    created_utc: Option<String>,
    #[serde(default)]
    files: Vec<File>,
    #[serde(default)]
    volume_id: u32,
    #[serde(default)]
    pages: u32,
    #[serde(default)]
    pages_read: u32,
    last_reading_progress_utc: Option<String>,
}
#[derive(Deserialize)]
struct File {
    #[serde(default)]
    format: u32,
}
#[derive(Deserialize)]
struct ChapterInfo {
    pages: u32,
}

impl Kavita {
    async fn search_series(&self, statements: Vec<Value>, order: SortState, page: u32) -> Result<SourceResults> {
        let search = json!({
            "id": 0, "name": "", "entityType": 0, "limitTo": 0, "statements": statements,
            // All statements have to match.
            "combination": 1,
            "sortOptions": { "sortField": SORT_FIELDS.get(order.index).unwrap_or(&SORT_FIELDS[0]), "isAscending": order.ascending },
        });
        let found: Vec<Series> = self.0.fetch_json(&format!("/api/Series/v2?PageNumber={}&PageSize={PER_PAGE}", page.max(1)), Some(search)).await?;
        let has_more = found.len() == PER_PAGE;
        let items = found.into_iter().filter(|s| s.format != Some(EPUB_FORMAT)).map(|s| SourceManga {
            cover: Some(self.cover_url(s.id)), id: s.id.to_string(), title: s.name,
            // The library id is part of the url of a series.
            detail: Some(s.library_id.to_string()),
        }).collect();
        Ok(SourceResults { items, has_more })
    }
    fn cover_url(&self, series: u32) -> String {
        self.0.image_url(&format!("/api/Image/series-cover?seriesId={series}"))
    }
    fn series_url(&self, link: &SourceLink) -> Option<String> {
        let library = validate_id(link.detail.as_deref()?).ok()?;
        Some(format!("{}/library/{library}/series/{}", self.0.server.url, validate_id(&link.manga).ok()?))
    }
    async fn fetch_libraries(&self) -> Result<Vec<Library>> {
        self.0.fetch_json("/api/Library/libraries", None).await
    }
    async fn fetch_genres(&self) -> Result<Vec<Genre>> {
        self.0.fetch_json("/api/Metadata/genres", None).await
    }
}

fn format_number(n: f64) -> Option<String> {
    (n > NO_NUMBER && n < SPECIALS_VOLUME).then(|| normalize_number(&n.to_string()))
}
fn to_source_chapters(volumes: Vec<Volume>) -> Vec<SourceChapter> {
    let mut chapters = vec![];
    for v in volumes {
        let volume = format_number(v.min_number);
        for c in v.chapters {
            // Text books have no page images.
            if !c.files.is_empty() && c.files.iter().all(|f| f.format == EPUB_FORMAT) {
                continue;
            }
            let number = format_number(c.min_number).filter(|_| !c.is_special);
            let title = [c.title_name, c.is_special.then_some(c.title).flatten()].into_iter().flatten().find(|t| !t.trim().is_empty()).unwrap_or_default();
            let name = chapter_label(volume.as_deref(), number.as_deref(), &title);
            let date = [c.release_date, c.created_utc].into_iter().flatten().find(|d| !d.starts_with(UNSET_DATE_PREFIX));
            chapters.push(SourceChapter {
                id: c.id.to_string(),
                name: if name.is_empty() { c.range.unwrap_or_default() } else { name },
                number, volume: volume.clone(), group: None,
                released_at: date.as_deref().and_then(dates::parse_day).map(|d| d * 24 * 3600),
                // The volume id is needed to save the reading progress.
                detail: Some(c.volume_id.to_string()),
            });
        }
    }
    sort_newest_first_by(chapters, |c| (&c.volume, &c.number, &c.name))
}

#[async_trait::async_trait]
impl SourceProvider for Kavita {
    async fn check_connection(&self) -> Result<()> {
        match self.search_series(vec![], SortState { index: 0, ascending: true }, 1).await {
            Err(CoreError::Http { status: 404 | 405 }) => Err(CoreError::plugin(t::servers::NO_KAVITA.get())),
            other => other.map(drop),
        }
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        Ok(vec![ReadingSource {
            backend: SourceBackend::MediaServer, id: self.0.server.id.clone(), name: self.0.server.name.clone(), language: "all".into(),
            icon: Some(self.0.image_url("/assets/icons/apple-touch-icon.png")), has_settings: false, is_mature: false, has_latest: true,
        }])
    }

    async fn search_with_filters(&self, _: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let statement = |field: u32, comparison: u32, value: String| json!({ "field": field, "comparison": comparison, "value": value });
        let (mut statements, mut order) = (vec![], SortState { index: 0, ascending: true });
        if !query.is_empty() {
            statements.push(statement(field::NAME, comparison::MATCHES, query.to_owned()));
        }
        for f in filters {
            match (f.path.as_slice(), &f.state) {
                ([0], FilterState::Sort(state)) => order = state.clone(),
                ([1], FilterState::Select(i)) if *i > 0 => statements.push(statement(field::STATUS, comparison::EQUAL, (i - 1).to_string())),
                ([2], FilterState::Select(i)) if *i > 0 => statements.extend(self.fetch_libraries().await?.get(i - 1).map(|l| statement(field::LIBRARY, comparison::EQUAL, l.id.to_string()))),
                ([3, i], FilterState::TriState(state)) if *state > 0 => {
                    let comparison = if *state == 1 { comparison::CONTAINS } else { comparison::NOT_CONTAINS };
                    statements.extend(self.fetch_genres().await?.get(*i).map(|g| statement(field::GENRE, comparison, g.id.to_string())));
                }
                _ => {}
            }
        }
        self.search_series(statements, order, page).await
    }
    async fn fetch_listing(&self, _: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        let is_latest = listing == SourceListing::Latest;
        self.search_series(vec![], SortState { index: usize::from(is_latest), ascending: !is_latest }, page).await
    }
    async fn fetch_filters(&self, _: &str) -> Result<Vec<SourceFilter>> {
        let (libraries, genres) = (self.fetch_libraries().await?, self.fetch_genres().await?);
        Ok(server_filters(&status_names(), libraries.into_iter().map(|l| l.name).collect(), genres.into_iter().map(|g| g.title).collect()))
    }

    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let id = validate_id(&link.manga)?;
        let s: Series = self.0.fetch_json(&format!("/api/Series/{id}"), None).await?;
        let metadata: SeriesMetadata = self.0.fetch_json(&format!("/api/Series/metadata?seriesId={id}"), None).await?;
        let mut authors: Vec<String> = vec![];
        for a in metadata.writers.into_iter().chain(metadata.pencillers) {
            if !authors.contains(&a.name) {
                authors.push(a.name);
            }
        }
        let link = SourceLink { title: s.name, cover: Some(self.cover_url(s.id)), detail: Some(s.library_id.to_string()), ..link.clone() };
        Ok(SourceDetails {
            url: self.series_url(&link),
            links: metadata.web_links.unwrap_or_default().split(',').filter_map(|l| {
                let url = Url::parse(l.trim()).ok()?;
                Some((url.host_str()?.trim_start_matches("www.").to_owned(), url.into()))
            }).collect(),
            link, authors,
            description: metadata.summary.filter(|d| !d.trim().is_empty()),
            genres: metadata.genres.into_iter().map(|g| g.name).collect(),
            status: metadata.publication_status.and_then(|i| status_names().get(i).copied()),
            direction: None,
        })
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        Ok(to_source_chapters(self.0.fetch_json(&format!("/api/Series/volumes?seriesId={}", validate_id(&link.manga)?), None).await?))
    }
    async fn fetch_pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let id = validate_id(&chapter.id)?;
        // The server prepares the pages for this request. PDFs are only converted to images if requested.
        let info: ChapterInfo = self.0.fetch_json(&format!("/api/Reader/chapter-info?chapterId={id}&extractPdf=true"), None).await?;
        Ok((0..info.pages).map(|page| self.0.image_url(&format!("/api/Reader/image?chapterId={id}&page={page}&extractPdf=true"))).collect())
    }
    async fn chapter_url(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(self.series_url(link).map(|site| format!("{site}/chapter/{}", chapter.id)))
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        let volumes: Vec<Volume> = self.0.fetch_json(&format!("/api/Series/volumes?seriesId={}", validate_id(&link.manga)?), None).await?;
        Ok(volumes.into_iter().flat_map(|v| v.chapters).filter(|c| c.pages_read > 0).map(|c| {
            let at = c.last_reading_progress_utc.filter(|d| !d.starts_with(UNSET_DATE_PREFIX)).and_then(|d| dates::parse_timestamp(&d));
            // Kavita counts the pages read, so this is the index of the open page, unless all pages are read.
            (c.id.to_string(), RemoteProgress { page: c.pages_read.min(c.pages.max(1) - 1), page_count: c.pages, is_finished: c.pages_read >= c.pages, read_at: at.unwrap_or(0) })
        }).collect())
    }
    async fn save_progress(&self, link: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        let parse_id = |text: Option<&String>| text.and_then(|t| t.parse::<u32>().ok()).ok_or_else(|| CoreError::internal("the server's own id is missing"));
        let body = json!({
            "seriesId": parse_id(Some(&link.manga))?, "libraryId": parse_id(link.detail.as_ref())?, "volumeId": parse_id(chapter.detail.as_ref())?, "chapterId": parse_id(Some(&chapter.id))?,
            "pageNum": if progress.is_finished { progress.page_count } else { progress.page },
        });
        self.0.send_update("POST", "/api/Reader/progress", body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_become_chapters() {
        let chapter = |id: u32, min: f64, special: bool, title: &str, format: u32| json!({
            "id": id, "range": "x", "minNumber": min, "isSpecial": special, "title": title, "titleName": null, "releaseDate": "0001-01-01T00:00:00",
            "createdUtc": "2026-12-24T18:01:04", "files": [{ "id": 1, "format": format }],
        });
        let volumes = json!([
            { "minNumber": NO_NUMBER, "chapters": [chapter(1, 21.0, false, "21", 1), chapter(2, 22.5, false, "22.5", 1)] },
            { "minNumber": 1.0, "chapters": [chapter(3, NO_NUMBER, false, "Volume 1", 1)] },
            { "minNumber": 2.0, "chapters": [chapter(4, 11.0, false, "11", 4)] },
            { "minNumber": 3.0, "chapters": [chapter(5, NO_NUMBER, false, "Volume 3", 3)] },
            { "minNumber": SPECIALS_VOLUME, "chapters": [chapter(6, NO_NUMBER, true, "A Day Off", 1)] },
        ]);
        let converted = to_source_chapters(serde_json::from_value(volumes).unwrap());
        assert_eq!(converted.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Ch.22.5", "Ch.21", "Vol.2 Ch.11", "Vol.1", "A Day Off"]);
        assert_eq!(converted[0].released_at, dates::parse_day("2026-12-24").map(|d| d * 86_400));
    }
}
