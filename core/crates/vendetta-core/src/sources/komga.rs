//! The source for a Komga media server. Uses its REST API as of version 1.19.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::sources::catalog::{FilterChange, FilterState, SourceListing, SourceFilter, SortState, SourceDetails};
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::file_names::{chapter_label, parse_file_name};
use crate::sources::progress::RemoteProgress;
use crate::sources::servers::{ServerAccess, validate_id, server_filters};
use crate::{dates, t};
use super::*;

const PER_PAGE: u32 = 40;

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

fn to_source_chapter(b: Book) -> SourceChapter {
    let file = parse_file_name(&b.name);
    // Komga numbers all files, so a volume would look like a chapter.
    let is_volume = file.volume.is_some() && file.number.is_none();
    let number = Some(b.metadata.number).filter(|n| !is_volume && n.parse::<f64>().is_ok()).map(|n| crate::series::chapters::normalize_number(&n));
    let title = if b.metadata.title == b.name { file.title } else { b.metadata.title };
    let name = chapter_label(file.volume.as_deref(), number.as_deref(), &title);
    let release_day = b.metadata.release_date.as_deref().or(b.created.get(..10)).and_then(dates::parse_day);
    SourceChapter {
        id: b.id,
        name: if name.is_empty() { b.name } else { name },
        number,
        volume: file.volume,
        group: None,
        released_at: release_day.map(|d| d * 24 * 3600),
        detail: None,
    }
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
        Ok(books.content.into_iter().filter(|b| b.media.media_profile.as_deref() != Some("EPUB") || b.media.epub_divina_compatible).map(to_source_chapter).collect())
    }
    async fn fetch_pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let id = validate_id(&chapter.id)?;
        let pages: Vec<BookPage> = self.0.fetch_json(&format!("/api/v1/books/{id}/pages"), None).await?;
        Ok(pages.into_iter().map(|p| {
            // Not every phone supports other formats.
            let convert = if matches!(p.media_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif") { "" } else { "?convert=jpeg" };
            self.0.image_url(&format!("/api/v1/books/{id}/pages/{}{convert}", p.number))
        }).collect())
    }
    async fn chapter_url(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(Some(format!("{}/book/{}", self.0.server.url, validate_id(&chapter.id)?)))
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        let condition = json!({ "allOf": [{ "seriesId": { "operator": "is", "value": validate_id(&link.manga)? } }, { "readStatus": { "operator": "isNot", "value": "UNREAD" } }] });
        let books: Page<BookProgress> = self.0.fetch_json("/api/v1/books/list?unpaged=true", Some(json!({ "condition": condition }))).await?;
        Ok(books.content.into_iter().filter_map(|b| {
            let p = b.read_progress?;
            Some((b.id, RemoteProgress { page: p.page.max(1) - 1, page_count: b.media.pages_count, is_finished: p.completed, read_at: dates::parse_timestamp(&p.read_date).unwrap_or(0) }))
        }).collect())
    }
    async fn save_progress(&self, _: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        let body = if progress.is_finished { json!({ "completed": true }) } else { json!({ "page": progress.page + 1, "completed": false }) };
        self.0.send_update("PATCH", &format!("/api/v1/books/{}/read-progress", validate_id(&chapter.id)?), body).await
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

    #[test]
    fn books_become_chapters() {
        let convert = |name: &str, title: &str, number: &str| {
            let book = json!({ "id": "a", "name": name, "created": "2026-12-24T18:01:04Z", "media": { "mediaProfile": "DIVINA" }, "metadata": { "title": title, "number": number, "releaseDate": null } });
            let c = to_source_chapter(serde_json::from_value(book).unwrap());
            (c.name, c.volume.unwrap_or_default(), c.number.unwrap_or_default())
        };
        assert_eq!(convert("The Lamp v02 (2003)", "The Lamp v02 (2003)", "2"), ("Vol.2".into(), "2".into(), "".into()));
        assert_eq!(convert("Paper Boats c005", "Rain", "5"), ("Ch.5 - Rain".into(), "".into(), "5".into()));
        assert_eq!(convert("Paper Boats", "Paper Boats", "1"), ("Ch.1".into(), "".into(), "1".into()));
        assert!(validate_id("../../users").is_err());
    }
}
