//! The source for a Komga media server. Uses its REST API as of version 1.19.

use std::collections::HashMap;

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::series::chapters::normalize_number;
use crate::sources::catalog::{FilterChange, FilterState, SourceListing, SourceFilter, SortState, SourceDetails};
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::file_names::{chapter_label, parse_file_name};
use crate::sources::local_files::sort_newest_first_by;
use crate::sources::progress::RemoteProgress;
use crate::sources::servers::{CONVERT_TO_JPEG, ServerAccess, validate_id, server_filters};
use crate::{dates, t};
use super::*;

const PER_PAGE: u32 = 40;
/// Concurrent requests that mark chapters.
const MAX_UPDATES: usize = 4;

const STATUSES: [&str; 4] = ["ONGOING", "ENDED", "HIATUS", "ABANDONED"];
fn status_names() -> [&'static str; 4] {
    [t::filters::ONGOING.get(), t::filters::COMPLETED.get(), t::filters::ON_HIATUS.get(), t::filters::CANCELED.get()]
}
const SORT_FIELDS: [&str; 3] = ["metadata.titleSort", "lastModified", "created"];

pub(crate) struct Komga(pub ServerAccess);

#[derive(Deserialize)]
struct Page<T> {
    content: Vec<T>,
    last: bool,
}
#[derive(Deserialize)]
struct Library {
    id: String,
    name: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Series {
    id: String,
    metadata: SeriesData,
    books_metadata: BooksData,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeriesData {
    title: String,
    status: String,
    summary: String,
    reading_direction: String,
    genres: Vec<String>,
    #[serde(default)]
    links: Vec<Link>,
}
#[derive(Deserialize)]
struct Link {
    label: String,
    url: String,
}
#[derive(Deserialize)]
struct BooksData {
    authors: Vec<Author>,
    summary: String,
}
#[derive(Deserialize)]
struct Author {
    name: String,
    role: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Book {
    id: String,
    name: String,
    /// Not every server that speaks this language sends it.
    #[serde(default)]
    series_title: String,
    /// The position in the series, from 1.
    number: u32,
    created: String,
    media: Media,
    metadata: BookData,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Media {
    media_profile: Option<String>,
    #[serde(default)]
    epub_divina_compatible: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookData {
    title: String,
    number: String,
    /// Whether the user has typed the number.
    #[serde(default)]
    number_lock: bool,
    release_date: Option<String>,
}
/// A book with its reading progress.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookProgress {
    id: String,
    media: PageCount,
    read_progress: Option<Progress>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageCount {
    pages_count: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// Starts at 1.
    page: u32,
    completed: bool,
    read_date: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookPage {
    number: u32,
    media_type: String,
}

impl Komga {
    async fn search_series(&self, condition: Vec<Value>, query: &str, order: &str, page: u32) -> Result<SourceResults> {
        let conditions: Vec<_> = condition.into_iter().chain([json!({ "deleted": { "operator": "isFalse" } })]).collect();
        let mut search = json!({ "condition": { "allOf": conditions } });
        // Without a sort order, the best matches come first.
        let sort = if query.is_empty() { format!("&sort={order}") } else { String::new() };
        if !query.is_empty() {
            search["fullTextSearch"] = json!(query);
        }
        let found: Page<Series> = self.0.fetch_json(&format!("/api/v1/series/list?page={}&size={PER_PAGE}{sort}", page.max(1) - 1), Some(search)).await?;
        let items = found.content.into_iter().map(|s| SourceManga { cover: Some(self.cover_url(&s.id)), id: s.id, title: s.metadata.title, detail: None }).collect();
        Ok(SourceResults { items, has_more: !found.last })
    }
    fn cover_url(&self, series: &str) -> String {
        self.0.image_url(&format!("/api/v1/series/{series}/thumbnail"))
    }
}

fn to_source_chapters(books: Vec<Book>) -> Vec<SourceChapter> {
    let parsed: Vec<_> = books.iter().map(|b| parse_file_name(without_series_title(&b.name, &b.series_title))).collect();
    // Without better information, Komga numbers all files of a series from 1, whatever numbers are in their names.
    let has_own_number = |b: &Book| b.metadata.number_lock || b.metadata.number != b.number.to_string();
    let are_names_numbered = parsed.iter().any(|f| f.number.is_some() || f.volume.is_some());
    let is_in_order = !are_names_numbered || books.iter().all(has_own_number);
    let chapters = books.into_iter().zip(parsed).map(|(b, file)| {
        let number = match (&file.number, &file.volume) {
            // A whole volume would look like a chapter.
            (None, Some(_)) => None,
            (Some(number), _) if !has_own_number(&b) => Some(number.clone()),
            // Such as an extra between numbered files.
            (None, None) if are_names_numbered && !has_own_number(&b) => None,
            _ => Some(&b.metadata.number).filter(|n| n.parse::<f64>().is_ok()).map(|n| normalize_number(n)),
        };
        // Without numbers, the whole name is the title.
        let own_title = if file.number.is_none() && file.volume.is_none() { file.series } else { file.title };
        let title = if b.metadata.title == b.name { own_title } else { b.metadata.title };
        let name = chapter_label(file.volume.as_deref(), number.as_deref(), &title);
        let release_day = b.metadata.release_date.as_deref().and_then(dates::parse_day);
        SourceChapter {
            id: b.id,
            name: if name.is_empty() { b.name } else { name },
            number,
            volume: file.volume,
            group: None,
            released_at: release_day.map(|d| d * 24 * 3600).or_else(|| dates::parse_timestamp(&b.created)),
            detail: None,
        }
    }).collect();
    // The server sorts by its own numbers.
    if is_in_order { chapters } else { sort_newest_first_by(chapters, |c| (&c.volume, &c.number, &c.name)) }
}
/// The rest of a file name that starts with the title of the series, which can have numbers itself.
fn without_series_title<'a>(name: &'a str, title: &str) -> &'a str {
    let length: usize = name.chars().take(title.chars().count()).map(char::len_utf8).sum();
    let (start, rest) = name.split_at(length);
    if start.to_lowercase() == title.to_lowercase() && !rest.starts_with(char::is_alphanumeric) { rest } else { name }
}

#[async_trait::async_trait]
impl SourceProvider for Komga {
    async fn check_connection(&self) -> Result<()> {
        // Uses the login and the request that all other functions depend on.
        match self.search_series(vec![], "", SORT_FIELDS[0], 1).await {
            Err(CoreError::Http { status: 404 | 405 }) => Err(CoreError::plugin(t::servers::NO_KOMGA.get())),
            other => other.map(drop),
        }
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        Ok(vec![ReadingSource {
            backend: SourceBackend::MediaServer, id: self.0.server.id.clone(), name: self.0.server.name.clone(), language: "all".into(),
            icon: Some(self.0.image_url("/apple-touch-icon.png")), has_settings: false, is_mature: false, has_latest: true,
        }])
    }

    async fn search_with_filters(&self, _: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let equals = |what: &str, value: &str| json!({ what: { "operator": "is", "value": value } });
        let (mut condition, mut order) = (vec![], format!("{},asc", SORT_FIELDS[0]));
        for f in filters {
            match (f.path.as_slice(), &f.state) {
                ([0], FilterState::Sort(SortState { index, ascending })) => {
                    order = format!("{},{}", SORT_FIELDS.get(*index).unwrap_or(&SORT_FIELDS[0]), if *ascending { "asc" } else { "desc" });
                }
                ([1], FilterState::Select(i)) if *i > 0 => condition.extend(STATUSES.get(i - 1).map(|s| equals("seriesStatus", s))),
                ([2], FilterState::Select(i)) if *i > 0 => condition.extend(self.fetch_libraries().await?.get(i - 1).map(|l| equals("libraryId", &l.id))),
                ([3, i], FilterState::TriState(state)) if *state > 0 => {
                    let genre = self.fetch_genres().await?.into_iter().nth(*i);
                    condition.extend(genre.map(|g| json!({ "genre": { "operator": if *state == 1 { "is" } else { "isNot" }, "value": g } })));
                }
                _ => {}
            }
        }
        self.search_series(condition, query, &order, page).await
    }
    async fn fetch_listing(&self, _: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        let order = if listing == SourceListing::Latest { "lastModified,desc" } else { "metadata.titleSort,asc" };
        self.search_series(vec![], "", order, page).await
    }
    async fn fetch_filters(&self, _: &str) -> Result<Vec<SourceFilter>> {
        let (libraries, genres) = (self.fetch_libraries().await?, self.fetch_genres().await?);
        Ok(server_filters(&status_names(), libraries.into_iter().map(|l| l.name).collect(), genres))
    }

    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let s: Series = self.0.fetch_json(&format!("/api/v1/series/{}", validate_id(&link.manga)?), None).await?;
        let mut authors: Vec<String> = vec![];
        for a in s.books_metadata.authors.into_iter().filter(|a| matches!(a.role.as_str(), "writer" | "penciller")) {
            if !authors.contains(&a.name) {
                authors.push(a.name);
            }
        }
        Ok(SourceDetails {
            link: SourceLink { title: s.metadata.title, cover: Some(self.cover_url(&s.id)), ..link.clone() },
            authors,
            description: [s.metadata.summary, s.books_metadata.summary].into_iter().find(|d| !d.trim().is_empty()),
            genres: s.metadata.genres,
            status: STATUSES.iter().position(|x| *x == s.metadata.status).map(|i| status_names()[i]),
            url: Some(format!("{}/series/{}", self.0.server.url, s.id)),
            links: s.metadata.links.into_iter().map(|l| (l.label, l.url)).collect(),
            direction: match s.metadata.reading_direction.as_str() {
                "RIGHT_TO_LEFT" => Some(ReadingDirection::RightToLeft),
                "LEFT_TO_RIGHT" => Some(ReadingDirection::LeftToRight),
                "VERTICAL" | "WEBTOON" => Some(ReadingDirection::Vertical),
                _ => None,
            },
        })
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let condition = json!({ "allOf": [
            { "seriesId": { "operator": "is", "value": validate_id(&link.manga)? } }, { "deleted": { "operator": "isFalse" } }, { "mediaStatus": { "operator": "is", "value": "READY" } },
        ] });
        let books: Page<Book> = self.0.fetch_json("/api/v1/books/list?unpaged=true&sort=metadata.numberSort,desc", Some(json!({ "condition": condition }))).await?;
        // Text books have no page images.
        Ok(to_source_chapters(books.content.into_iter().filter(|b| b.media.media_profile.as_deref() != Some("EPUB") || b.media.epub_divina_compatible).collect()))
    }
    async fn fetch_pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let id = validate_id(&chapter.id)?;
        let pages: Vec<BookPage> = self.0.fetch_json(&format!("/api/v1/books/{id}/pages"), None).await?;
        Ok(pages.into_iter().map(|p| {
            // Not every phone supports other formats. Without `contentNegotiation`, a request that accepts everything gets pages of a PDF as PDF.
            let convert = if matches!(p.media_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif") { "" } else { CONVERT_TO_JPEG };
            self.0.image_url(&format!("/api/v1/books/{id}/pages/{}?contentNegotiation=false{convert}", p.number))
        }).collect())
    }
    async fn chapter_url(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(Some(format!("{}/book/{}", self.0.server.url, validate_id(&chapter.id)?)))
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        let condition = json!({ "allOf": [{ "seriesId": { "operator": "is", "value": validate_id(&link.manga)? } }, { "readStatus": { "operator": "isNot", "value": "UNREAD" } }] });
        let books: Page<BookProgress> = self.0.fetch_json("/api/v1/books/list?unpaged=true", Some(json!({ "condition": condition }))).await?;
        Ok(books.content.into_iter().filter_map(|b| Some((b.id.clone(), b.progress()?))).collect())
    }
    async fn fetch_chapter_progress(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<RemoteProgress>> {
        Ok(self.0.fetch_json::<BookProgress>(&format!("/api/v1/books/{}", validate_id(&chapter.id)?), None).await?.progress())
    }
    async fn save_progress(&self, _: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        let body = if progress.is_finished { json!({ "completed": true }) } else { json!({ "page": progress.page + 1, "completed": false }) };
        self.0.send_update("PATCH", &progress_path(chapter)?, body).await
    }
    async fn mark_chapters(&self, _: &SourceLink, chapters: &[&SourceChapter], is_read: bool) -> Result<()> {
        // Komga only has a request for a whole series.
        let paths = chapters.iter().map(|c| progress_path(c)).collect::<Result<Vec<_>>>()?;
        stream::iter(paths).map(|path| async move {
            let sent = if is_read { self.0.send_update("PATCH", &path, json!({ "completed": true })).await } else { self.0.send_update("DELETE", &path, Value::Null).await };
            match sent {
                Err(CoreError::Http { status: 404 }) => Ok(()),
                other => other,
            }
        }).buffer_unordered(MAX_UPDATES).try_collect().await
    }
}

fn progress_path(chapter: &SourceChapter) -> Result<String> {
    Ok(format!("/api/v1/books/{}/read-progress", validate_id(&chapter.id)?))
}
impl BookProgress {
    fn progress(self) -> Option<RemoteProgress> {
        let p = self.read_progress?;
        Some(RemoteProgress { page: p.page.max(1) - 1, page_count: self.media.pages_count, is_finished: p.completed, read_at: dates::parse_timestamp(&p.read_date).unwrap_or(0) })
    }
}
impl Komga {
    async fn fetch_libraries(&self) -> Result<Vec<Library>> {
        self.0.fetch_json("/api/v1/libraries", None).await
    }
    async fn fetch_genres(&self) -> Result<Vec<String>> {
        Ok(self.0.fetch_json::<Page<String>>("/api/v2/genres?unpaged=true", None).await?.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names, volumes and numbers of the chapters. The books have a name, a title and a number; their position is that in the list.
    fn convert(series: &str, books: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
        let books = books.iter().enumerate().map(|(i, (name, title, number))| serde_json::from_value(json!({
            "id": i.to_string(), "name": name, "seriesTitle": series, "number": i + 1, "created": "2026-12-24T18:01:04Z", "media": { "mediaProfile": "DIVINA" },
            "metadata": { "title": title, "number": number, "numberLock": false, "releaseDate": null },
        })).unwrap()).collect();
        to_source_chapters(books).into_iter().map(|c| (c.name, c.volume.unwrap_or_default(), c.number.unwrap_or_default())).collect()
    }
    fn names(series: &str, files: &[&str]) -> Vec<String> {
        let numbers: Vec<_> = (1..=files.len()).map(|n| n.to_string()).collect();
        convert(series, &files.iter().zip(&numbers).map(|(f, n)| (*f, *f, n.as_str())).collect::<Vec<_>>()).into_iter().map(|c| c.0).collect()
    }

    #[test]
    fn books_become_chapters() {
        let chapter = |name: &str, volume: &str, number: &str| (name.to_owned(), volume.to_owned(), number.to_owned());
        assert_eq!(convert("The Lamp", &[("The Lamp v02 (2003)", "The Lamp v02 (2003)", "1")]), [chapter("Vol.2", "2", "")]);
        assert_eq!(convert("Paper Boats", &[("Paper Boats c005", "Rain", "1")]), [chapter("Ch.5 - Rain", "", "5")]);
        assert_eq!(convert("Paper Boats", &[("Paper Boats", "Paper Boats", "1")]), [chapter("Ch.1", "", "1")]);
        // A number from ComicInfo or from the user.
        assert_eq!(convert("Paper Boats", &[("pb 5", "Rain", "7.5")]), [chapter("Ch.7.5 - Rain", "", "7.5")]);
        assert!(validate_id("../../users").is_err());
    }

    #[test]
    fn numbers_come_from_file_names() {
        // The server numbers these files 1, 2, 3 and so on.
        assert_eq!(names("Paper Boats", &["Paper Boats c000", "Paper Boats c001", "Paper Boats c010", "Paper Boats c010.5", "Paper Boats c012"]), ["Ch.12", "Ch.10.5", "Ch.10", "Ch.1", "Ch.0"]);
        assert_eq!(names("Extra Hours", &["Extra Hours c001", "Extra Hours c002", "Extra Hours SP02 - Beach Day"]), ["Ch.2", "Ch.1", "SP02 - Beach Day"]);
        // It also sorts them by name.
        assert_eq!(names("Stone & Sea #1 50% off", &["Stone & Sea #1 50% off c007", "Stone & Sea #1 50% off v01 c001", "Stone & Sea #1 50% off v02 c004"]), ["Ch.7", "Vol.2 Ch.4", "Vol.1 Ch.1"]);
        assert_eq!(names("7 Seeds", &["7 Seeds 03", "7 seeds 04"]), ["Ch.4", "Ch.3"]);
        // Without any numbers, the order of the server is the best there is. It lists the newest first.
        assert_eq!(names("Boat", &["Boathouse", "Rain"]), ["Ch.1 - Boathouse", "Ch.2 - Rain"]);
    }

    #[test]
    fn books_need_no_series_title() {
        let books = ["Paper Boats c000", "Paper Boats v02 c010.5", "Paper Boats 012"].iter().enumerate().map(|(i, name)| serde_json::from_value(json!({
            "id": i.to_string(), "name": name, "number": i + 1, "created": "2026-12-24T18:01:04Z", "media": {}, "metadata": { "title": name, "number": (i + 1).to_string() },
        })).unwrap()).collect();
        let numbers: Vec<_> = to_source_chapters(books).into_iter().map(|c| c.number.unwrap_or_default()).collect();
        assert_eq!(numbers, ["12", "10.5", "0"]);
    }

    /// Komga 1.30. Version 1.23 answers in the same way.
    #[test]
    fn recorded_books_become_chapters() {
        let recorded = include_str!("../tests/recorded/komga-books.json");
        let books: Page<Book> = serde_json::from_str(recorded).unwrap();
        let chapters = to_source_chapters(books.content);
        assert_eq!(chapters.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Ch.11", "Ch.10.5", "Ch.1", "Ch.0"]);
        assert_eq!(chapters[0].released_at, dates::parse_timestamp("2026-12-29T13:45:59Z"));
        let progress: Page<BookProgress> = serde_json::from_str(recorded).unwrap();
        let progress: Vec<_> = progress.content.into_iter().filter_map(BookProgress::progress).map(|p| (p.page, p.page_count, p.is_finished)).collect();
        assert_eq!(progress, [(2, 5, false)]);
    }
}
