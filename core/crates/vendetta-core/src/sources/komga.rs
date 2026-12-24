//! Reads from a Komga server, which keeps the reader's own comics. Uses its REST API as of version 1.19.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::net::{HttpRequest, Platform};
use crate::sources::catalogue::{FilterChange, FilterState, Listing, RawFilter, SortState, SourceDetails};
use crate::sources::matching::SourceChapter;
use crate::sources::names::{label, named};
use crate::{dates, t};
use super::*;

/// The source's id. There is only one server.
const KOMGA: &str = "komga";
const PER_PAGE: u32 = 40;

const STATUSES: [&str; 4] = ["ONGOING", "ENDED", "HIATUS", "ABANDONED"];
fn statuses() -> [&'static str; 4] {
    [t::filters::ONGOING.get(), t::filters::COMPLETED.get(), t::filters::ON_HIATUS.get(), t::filters::CANCELLED.get()]
}
const ORDERS: [&str; 3] = ["metadata.titleSort", "lastModified", "created"];

pub struct Komga {
    platform: Arc<dyn Platform>,
    url: String,
    authorization: Option<String>,
}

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
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookPage {
    number: u32,
    media_type: String,
}

impl Komga {
    pub fn new(platform: Arc<dyn Platform>, server: &SourceServer, password: Option<&str>) -> Self {
        Self { platform, url: server.url.clone(), authorization: server.authorization(password) }
    }

    /// With a `body`, it is sent.
    async fn ask<T: DeserializeOwned>(&self, path: &str, body: Option<Value>) -> Result<T> {
        let mut headers = HashMap::from([("content-type".to_owned(), "application/json".to_owned()), ("accept".to_owned(), "application/json".to_owned())]);
        headers.extend(self.authorization.iter().map(|a| ("authorization".to_owned(), a.clone())));
        let url = format!("{}/api/{path}", self.url);
        let request = HttpRequest {
            url: url.clone(),
            method: if body.is_some() { "POST" } else { "GET" }.into(),
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            allowed_hosts: vec![],
            cookies: false,
            timeout_seconds: 30,
        };
        let response = self.platform.http(request).await?;
        if matches!(response.status, 401 | 403) {
            return Err(refused(self.authorization.is_some()));
        }
        serde_json::from_slice(&response.check(&url)?.body).map_err(|e| CoreError::plugin(t::servers::odd_answer(e)))
    }
    async fn series(&self, condition: Vec<Value>, query: &str, order: &str, page: u32) -> Result<SourceResults> {
        let all: Vec<_> = condition.into_iter().chain([json!({ "deleted": { "operator": "isFalse" } })]).collect();
        let mut search = json!({ "condition": { "allOf": all } });
        // Without an order, what fits best comes first.
        let sort = if query.is_empty() { format!("&sort={order}") } else { String::new() };
        if !query.is_empty() {
            search["fullTextSearch"] = json!(query);
        }
        let found: Page<Series> = self.ask(&format!("v1/series/list?page={}&size={PER_PAGE}{sort}", page.max(1) - 1), Some(search)).await?;
        let items = found.content.into_iter().map(|s| SourceManga { cover: Some(self.cover(&s.id)), id: s.id, title: s.metadata.title, detail: None }).collect();
        Ok(SourceResults { items, has_more: !found.last })
    }
    fn cover(&self, series: &str) -> String {
        format!("{}/api/v1/series/{series}/thumbnail", self.url)
    }
}

/// Ids become part of addresses, and links can come from anywhere.
fn checked(id: &str) -> Result<&str> {
    let is_id = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if is_id { Ok(id) } else { Err(CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_ANOTHER_KIND.get())) }
}

fn chapter(b: Book) -> SourceChapter {
    let file = named(&b.name);
    // Komga counts the files, so a volume would look like a chapter.
    let is_volume = file.volume.is_some() && file.number.is_none();
    let number = Some(b.metadata.number).filter(|n| !is_volume && n.parse::<f64>().is_ok()).map(|n| crate::series::chapters::plain_number(&n));
    let title = if b.metadata.title == b.name { file.title } else { b.metadata.title };
    let name = label(file.volume.as_deref(), number.as_deref(), &title);
    let day = b.metadata.release_date.as_deref().or(b.created.get(..10)).and_then(dates::read_day);
    SourceChapter {
        id: b.id,
        name: if name.is_empty() { b.name } else { name },
        number,
        volume: file.volume,
        group: None,
        released_at: day.map(|d| d * 24 * 3600),
        detail: None,
    }
}

#[async_trait::async_trait]
impl SourceProvider for Komga {
    async fn check(&self) -> Result<()> {
        // Needs the login, and the way of asking that everything else here uses.
        match self.series(vec![], "", ORDERS[0], 1).await {
            Err(CoreError::Http { status: 404 | 405 }) => Err(CoreError::plugin(t::servers::NO_KOMGA.get())),
            other => other.map(drop),
        }
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        Ok(vec![ReadingSource {
            place: SourcePlace::Komga, id: KOMGA.into(), name: t::servers::KOMGA.get().into(), language: "all".into(),
            icon: Some(format!("{}/apple-touch-icon.png", self.url)), has_settings: false, mature: false, has_latest: true,
        }])
    }

    async fn find(&self, _: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let is = |what: &str, value: &str| json!({ what: { "operator": "is", "value": value } });
        let (mut condition, mut order) = (vec![], format!("{},asc", ORDERS[0]));
        for f in filters {
            match (f.path.as_slice(), &f.state) {
                ([0], FilterState::Sort(SortState { index, ascending })) => {
                    order = format!("{},{}", ORDERS.get(*index).unwrap_or(&ORDERS[0]), if *ascending { "asc" } else { "desc" });
                }
                ([1], FilterState::Select(i)) if *i > 0 => condition.extend(STATUSES.get(i - 1).map(|s| is("seriesStatus", s))),
                ([2], FilterState::Select(i)) if *i > 0 => condition.extend(self.libraries().await?.get(i - 1).map(|l| is("libraryId", &l.id))),
                ([3, i], FilterState::TriState(way)) if *way > 0 => {
                    let genre = self.genres().await?.into_iter().nth(*i);
                    condition.extend(genre.map(|g| json!({ "genre": { "operator": if *way == 1 { "is" } else { "isNot" }, "value": g } })));
                }
                _ => {}
            }
        }
        self.series(condition, query, &order, page).await
    }
    async fn list(&self, _: &str, listing: Listing, page: u32) -> Result<SourceResults> {
        let order = if listing == Listing::Latest { "lastModified,desc" } else { "metadata.titleSort,asc" };
        self.series(vec![], "", order, page).await
    }
    async fn filters(&self, _: &str) -> Result<Vec<RawFilter>> {
        let (libraries, genres) = (self.libraries().await?, self.genres().await?);
        let any = |values: Vec<String>| [t::filters::ANY.get().to_owned()].into_iter().chain(values).collect::<Vec<_>>();
        let mut filters = vec![
            RawFilter::Sort {
                name: t::library::SORT_BY.get().into(),
                values: [t::library_sort::TITLE, t::library_sort::UPDATED, t::library_sort::ADDED].map(|x| x.get().to_owned()).into(),
                state: Some(SortState { index: 0, ascending: true }),
            },
            RawFilter::Select { name: t::everything::STATUS.get().into(), values: any(statuses().map(str::to_owned).into()), state: 0 },
            RawFilter::Select { name: t::servers::LIBRARY.get().into(), values: any(libraries.into_iter().map(|l| l.name).collect()), state: 0 },
        ];
        if !genres.is_empty() {
            filters.push(RawFilter::Group { name: t::library::GENRES.get().into(), filters: genres.into_iter().map(|name| RawFilter::TriState { name }).collect() });
        }
        Ok(filters)
    }

    async fn details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let s: Series = self.ask(&format!("v1/series/{}", checked(&link.manga)?), None).await?;
        let mut authors: Vec<String> = vec![];
        for a in s.books_metadata.authors.into_iter().filter(|a| matches!(a.role.as_str(), "writer" | "penciller")) {
            if !authors.contains(&a.name) {
                authors.push(a.name);
            }
        }
        Ok(SourceDetails {
            link: SourceLink { title: s.metadata.title, cover: Some(self.cover(&s.id)), ..link.clone() },
            authors,
            description: [s.metadata.summary, s.books_metadata.summary].into_iter().find(|d| !d.trim().is_empty()),
            genres: s.metadata.genres,
            status: STATUSES.iter().position(|x| *x == s.metadata.status).map(|i| statuses()[i]),
            url: Some(format!("{}/series/{}", self.url, s.id)),
            direction: match s.metadata.reading_direction.as_str() {
                "RIGHT_TO_LEFT" => Some(ReadingDirection::RightToLeft),
                "LEFT_TO_RIGHT" => Some(ReadingDirection::LeftToRight),
                "VERTICAL" | "WEBTOON" => Some(ReadingDirection::Vertical),
                _ => None,
            },
        })
    }
    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let condition = json!({ "allOf": [
            { "seriesId": { "operator": "is", "value": checked(&link.manga)? } }, { "deleted": { "operator": "isFalse" } }, { "mediaStatus": { "operator": "is", "value": "READY" } },
        ] });
        let books: Page<Book> = self.ask("v1/books/list?unpaged=true&sort=metadata.numberSort,desc", Some(json!({ "condition": condition }))).await?;
        // Books of text have no pages here.
        Ok(books.content.into_iter().filter(|b| b.media.media_profile.as_deref() != Some("EPUB") || b.media.epub_divina_compatible).map(chapter).collect())
    }
    async fn pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let id = checked(&chapter.id)?;
        let pages: Vec<BookPage> = self.ask(&format!("v1/books/{id}/pages"), None).await?;
        Ok(pages.into_iter().map(|p| {
            // Not every phone knows the others.
            let convert = if matches!(p.media_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif") { "" } else { "?convert=jpeg" };
            format!("{}/api/v1/books/{id}/pages/{}{convert}", self.url, p.number)
        }).collect())
    }
    async fn site(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(Some(format!("{}/book/{}", self.url, checked(&chapter.id)?)))
    }
}

impl Komga {
    async fn libraries(&self) -> Result<Vec<Library>> {
        self.ask("v1/libraries", None).await
    }
    async fn genres(&self) -> Result<Vec<String>> {
        Ok(self.ask::<Page<String>>("v2/genres?unpaged=true", None).await?.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn books_become_chapters() {
        let one = |name: &str, title: &str, number: &str| {
            let book = json!({ "id": "a", "name": name, "created": "2026-12-24T18:01:04Z", "media": { "mediaProfile": "DIVINA" }, "metadata": { "title": title, "number": number, "releaseDate": null } });
            let c = chapter(serde_json::from_value(book).unwrap());
            (c.name, c.volume.unwrap_or_default(), c.number.unwrap_or_default())
        };
        assert_eq!(one("The Lamp v02 (2003)", "The Lamp v02 (2003)", "2"), ("Vol.2".into(), "2".into(), "".into()));
        assert_eq!(one("Paper Boats c005", "Rain", "5"), ("Ch.5 - Rain".into(), "".into(), "5".into()));
        assert_eq!(one("Paper Boats", "Paper Boats", "1"), ("Ch.1".into(), "".into(), "1".into()));
        assert!(checked("../../users").is_err());
    }
}
