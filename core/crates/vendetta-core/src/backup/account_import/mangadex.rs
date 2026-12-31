//! Loads the user's library from their account on MangaDex. MangaDex only lets apps in through an API client that the account itself owns, so
//! the user creates one.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::form_urlencoded::Serializer;

use super::{AccountImporter, AccountLoader, ImportLink, Login, SignInField, SignInFieldKind, SignedIn};
use crate::backup::other_apps::{ImportedLibrary, ImportedSeries, mangadex_url};
use crate::dates::parse_timestamp;
use crate::library::text_search::parse_number;
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::series::chapter_numbers::{CHAPTER_NUMBER_LIMIT, is_implausible_after};
use crate::store::now;
use crate::t;
use crate::{CoreError, Result, TrackingStatus};

const API: &str = "https://api.mangadex.org";
const TOKEN_URL: &str = "https://auth.mangadex.org/realms/mangadex/protocol/openid-connect/token";
const HISTORY: &str = "/user/history";
const PAGE_SIZE: usize = 100;
/// MangaDex doesn't answer beyond this position.
const MAX_OFFSET: usize = 10_000;
/// Read chapters and ratings are asked for so many series at a time.
const BATCH_SIZE: usize = 50;
/// Without them, MangaDex leaves out some series and chapters.
const CONTENT_RATINGS: &str = "&contentRating[]=safe&contentRating[]=suggestive&contentRating[]=erotica&contentRating[]=pornographic";

/// `Login::renewal` of MangaDex.
#[derive(Serialize, Deserialize)]
struct Renewal {
    client_id: String,
    client_secret: String,
    refresh_token: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Manga {
    id: String,
    /// The main title first.
    titles: Vec<String>,
    urls: Vec<String>,
    is_oneshot: bool,
}
#[derive(Serialize, Deserialize)]
struct MangaList {
    name: String,
    series: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Page<T> {
    items: Vec<T>,
    total: usize,
}
#[derive(Clone, Serialize, Deserialize)]
struct ReadChapter {
    id: String,
    number: Option<f64>,
    out_at: Option<i64>,
}

pub(super) struct MangaDex;

#[async_trait::async_trait]
impl AccountImporter for MangaDex {
    fn id(&self) -> &'static str {
        "mangadex"
    }
    fn name(&self) -> &'static str {
        "MangaDex"
    }
    fn steps(&self) -> Vec<String> {
        [t::import::MANGADEX_STEP_OPEN, t::import::MANGADEX_STEP_CREATE, t::import::MANGADEX_STEP_WAIT, t::import::MANGADEX_STEP_COPY]
            .map(|step| step.get().to_owned()).into()
    }
    fn link(&self) -> Option<ImportLink> {
        Some(ImportLink { label: t::import::open_settings_of(self.name()), url: "https://mangadex.org/settings".into() })
    }
    fn fields(&self) -> Vec<SignInField> {
        use SignInFieldKind::*;
        // The first two are MangaDex's own names, on a website that is only in English.
        [("Client ID", Text), ("Secret", Secret), (t::import::USERNAME.get(), Username), (t::library::PASSWORD.get(), Password)]
            .map(|(label, kind)| SignInField { label: label.to_owned(), kind }).into()
    }
    /// MangaDex allows about five requests per second, and blocks devices that keep asking for more.
    fn request_interval(&self) -> Duration {
        if cfg!(test) { Duration::ZERO } else { Duration::from_millis(400) }
    }
    /// MangaDex's own header has a time instead of a duration.
    fn retry_after(&self, response: &HttpResponse) -> Option<i64> {
        let header = |name: &str| response.headers.get(name).and_then(|v| v.trim().parse::<i64>().ok());
        header("retry-after").or_else(|| header("x-ratelimit-retry-after").map(|at| at - now()))
    }

    async fn sign_in(&self, platform: &dyn Platform, values: &[String]) -> Result<SignedIn> {
        let [client_id, client_secret, username, password] = values else { return Err(CoreError::internal("MangaDex needs four values")) };
        let response = request_token(platform, &[
            ("grant_type", "password"), ("username", username), ("password", password), ("client_id", client_id), ("client_secret", client_secret),
        ]).await?;
        if matches!(response.status, 400 | 401) {
            // The description isn't used, because servers can quote what was sent.
            let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
            let text = if body["error"] == "invalid_grant" { t::sign_in::THE_NAME_OR_THE_PASSWORD_IS } else { t::import::MANGADEX_CLIENT_REFUSED };
            return Err(CoreError::plugin(text.get()));
        }
        Ok(SignedIn { account: username.to_lowercase(), login: parse_login(&response.check(TOKEN_URL)?, client_id, client_secret, None)? })
    }
    async fn renew(&self, platform: &dyn Platform, login: Login) -> Result<Login> {
        let Ok(Renewal { client_id, client_secret, refresh_token }) = serde_json::from_value(login.renewal) else { return Err(CoreError::LoginRequired) };
        let response = request_token(platform, &[
            ("grant_type", "refresh_token"), ("refresh_token", &refresh_token), ("client_id", &client_id), ("client_secret", &client_secret),
        ]).await?;
        if matches!(response.status, 400 | 401) {
            return Err(CoreError::LoginRequired);
        }
        parse_login(&response.check(TOKEN_URL)?, &client_id, &client_secret, Some(refresh_token))
    }

    async fn load(&self, loader: &mut AccountLoader<'_>) -> Result<ImportedLibrary> {
        let statuses: HashMap<String, String> = loader.fetch(&get("/manga/status"), true, |body| {
            object(&body["statuses"]).filter_map(|(id, status)| Some((id.clone(), status.as_str()?.to_owned()))).collect()
        }).await?;
        let mut manga: HashMap<String, Manga> = HashMap::new();
        for m in all_pages(loader, "/user/follows/manga", parse_manga).await? {
            manga.insert(m.id.clone(), m);
        }
        let lists = all_pages(loader, "/user/list", parse_list).await?;
        // Sorted, so that the same series are asked for together when the import continues.
        let ids: Vec<String> = statuses.keys().chain(manga.keys()).cloned().collect::<BTreeSet<_>>().into_iter().collect();
        loader.advance(0, ids.len());
        let unknown: Vec<_> = ids.iter().filter(|id| !manga.contains_key(*id)).cloned().collect();
        for some in unknown.chunks(PAGE_SIZE) {
            let found: Vec<Manga> = loader.fetch(&get(&format!("/manga?limit={PAGE_SIZE}{CONTENT_RATINGS}{}", list_parameter("ids", some))), false, |body| parse_all(&body, parse_manga)).await?;
            manga.extend(found.into_iter().map(|m| (m.id.clone(), m)));
        }
        let read_dates = read_dates(loader).await?;

        let mut library = ImportedLibrary::default();
        for (index, some) in ids.chunks(BATCH_SIZE).enumerate() {
            let read: HashMap<String, Vec<String>> = loader.fetch(&get(&format!("/manga/read?grouped=true{}", list_parameter("ids", some))), true, |body| {
                // An empty answer is a list instead of an object.
                object(&body["data"]).map(|(id, chapters)| (id.clone(), texts(chapters))).collect()
            }).await?;
            let ratings: HashMap<String, f64> = loader.fetch(&get(&format!("/rating?{}", list_parameter("manga", some).trim_start_matches('&'))), true, |body| {
                object(&body["ratings"]).filter_map(|(id, rating)| Some((id.clone(), rating["rating"].as_f64()?))).collect()
            }).await?;
            let mut chapters: HashMap<String, ReadChapter> = HashMap::new();
            let chapter_ids: Vec<_> = some.iter().filter_map(|id| read.get(id)).flatten().cloned().collect();
            for some in chapter_ids.chunks(PAGE_SIZE) {
                let path = format!("/chapter?limit={PAGE_SIZE}&includeUnavailable=1{CONTENT_RATINGS}{}", list_parameter("ids", some));
                let found: Vec<ReadChapter> = loader.fetch(&get(&path), false, |body| parse_all(&body, parse_chapter)).await?;
                chapters.extend(found.into_iter().map(|c| (c.id.clone(), c)));
            }
            for id in some {
                // MangaDex deleted the series.
                let Some(manga) = manga.get(id).filter(|m| !m.titles.is_empty()) else {
                    library.left_out_count += 1;
                    continue;
                };
                let read = read.get(id).map_or(&[][..], Vec::as_slice);
                library.series.push(ImportedSeries {
                    status: statuses.get(id).and_then(|s| parse_status(s)),
                    score: ratings.get(id).copied().filter(|r| *r > 0.0),
                    categories: lists.iter().filter(|l| l.series.contains(id)).map(|l| l.name.clone()).collect(),
                    ..with_progress(manga, read, &chapters, &read_dates)
                });
            }
            loader.advance(index * BATCH_SIZE + some.len(), ids.len());
        }
        let mut seen = HashSet::new();
        let used = |l: &&MangaList| library.series.iter().any(|s| s.categories.contains(&l.name));
        library.categories = lists.iter().filter(used).map(|l| l.name.clone()).filter(|name| seen.insert(name.clone())).collect();
        Ok(library)
    }
}

async fn request_token(platform: &dyn Platform, fields: &[(&str, &str)]) -> Result<HttpResponse> {
    // On its own, because the serializer can't be held while waiting.
    let body = Serializer::new(String::new()).extend_pairs(fields).finish().into_bytes();
    platform.http(HttpRequest {
        method: "POST".into(),
        headers: [("content-type", "application/x-www-form-urlencoded"), ("accept", "application/json")].map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
        body: Some(body),
        timeout_seconds: 30,
        ..HttpRequest::get(TOKEN_URL)
    }).await
}

/// The parser's error isn't passed on, because it could quote the tokens.
fn parse_login(response: &HttpResponse, client_id: &str, client_secret: &str, previous_refresh: Option<String>) -> Result<Login> {
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let text = |key: &str| body[key].as_str().map(str::to_owned);
    match (text("access_token"), text("refresh_token").or(previous_refresh)) {
        (Some(access), Some(refresh_token)) => Ok(Login {
            access, expires_at: Some(now() + body["expires_in"].as_i64().unwrap_or(600)),
            renewal: json!(Renewal { client_id: client_id.to_owned(), client_secret: client_secret.to_owned(), refresh_token }),
        }),
        _ => Err(CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get())),
    }
}

fn get(path: &str) -> HttpRequest {
    HttpRequest::get(format!("{API}{path}"))
}

/// When chapters were read. MangaDex only has this for some, or for none.
async fn read_dates(loader: &mut AccountLoader<'_>) -> Result<HashMap<String, i64>> {
    let dates = loader.fetch(&get(HISTORY), true, |body| {
        let rows = body.as_object().into_iter().flat_map(|o| o.values()).filter_map(Value::as_array).flatten();
        rows.filter_map(|row| Some((row["chapterId"].as_str()?.to_owned(), parse_timestamp(row["readDate"].as_str()?)?))).collect()
    }).await;
    match dates {
        Err(CoreError::Http { status: 403 | 404 }) => {
            // Stored like an answer. Otherwise the review could only be opened again with the login, which is deleted by then.
            let none = HashMap::new();
            loader.keep(&get(HISTORY), &none)?;
            Ok(none)
        }
        dates => dates,
    }
}

async fn all_pages<T: Serialize + DeserializeOwned>(loader: &mut AccountLoader<'_>, path: &str, parse: fn(&Value) -> Option<T>) -> Result<Vec<T>> {
    let mut all = vec![];
    for offset in (0..MAX_OFFSET).step_by(PAGE_SIZE) {
        let page: Page<T> = loader.fetch(&get(&format!("{path}?limit={PAGE_SIZE}&offset={offset}")), true, |body| {
            Page { items: parse_all(&body, parse), total: body["total"].as_u64().unwrap_or_default() as usize }
        }).await?;
        all.extend(page.items);
        if offset + PAGE_SIZE >= page.total {
            break;
        }
    }
    Ok(all)
}

/// Such as `&ids[]=1&ids[]=2`.
fn list_parameter(name: &str, ids: &[String]) -> String {
    ids.iter().map(|id| format!("&{name}[]={id}")).collect()
}
fn object(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}
fn texts(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}
fn parse_all<T>(body: &Value, parse: fn(&Value) -> Option<T>) -> Vec<T> {
    body["data"].as_array().into_iter().flatten().filter_map(parse).collect()
}

fn parse_status(status: &str) -> Option<TrackingStatus> {
    Some(match status {
        "reading" => TrackingStatus::Reading,
        "re_reading" => TrackingStatus::Rereading,
        "completed" => TrackingStatus::Completed,
        "on_hold" => TrackingStatus::OnHold,
        "dropped" => TrackingStatus::Dropped,
        "plan_to_read" => TrackingStatus::Planned,
        _ => return None,
    })
}
fn parse_list(list: &Value) -> Option<MangaList> {
    let series = list["relationships"].as_array().into_iter().flatten().filter(|r| r["type"] == "manga");
    Some(MangaList { name: list["attributes"]["name"].as_str()?.trim().to_owned(), series: series.filter_map(|r| r["id"].as_str().map(str::to_owned)).collect() })
}
fn parse_chapter(chapter: &Value) -> Option<ReadChapter> {
    let a = &chapter["attributes"];
    let out_at = ["readableAt", "publishAt"].iter().find_map(|key| parse_timestamp(a[key].as_str()?));
    Some(ReadChapter { id: chapter["id"].as_str()?.to_owned(), number: parse_number(a["chapter"].as_str()), out_at })
}
fn parse_manga(manga: &Value) -> Option<Manga> {
    let (id, a) = (manga["id"].as_str()?.to_owned(), &manga["attributes"]);
    let original = a["originalLanguage"].as_str().unwrap_or_default();
    let title = &a["title"];
    let main = ["en", &format!("{original}-ro"), original].into_iter().find_map(|l| title[l].as_str()).or_else(|| object(title).find_map(|(_, t)| t.as_str()));
    let all = a["altTitles"].as_array().into_iter().flatten().chain([title]).flat_map(object).filter_map(|(_, t)| t.as_str());
    let mut titles: Vec<String> = vec![];
    for title in main.into_iter().chain(all) {
        if !title.trim().is_empty() && !titles.iter().any(|t| t == title) {
            titles.push(title.to_owned());
        }
    }
    let is_oneshot = a["tags"].as_array().into_iter().flatten().any(|tag| tag["attributes"]["name"]["en"] == "Oneshot");
    let urls = object(&a["links"]).filter_map(|(site, link)| site_url(site, link.as_str()?)).chain([mangadex_url(&id)]).collect();
    Some(Manga { id, titles, urls, is_oneshot })
}

/// The page of a series on another site. MangaDex only stores the ids of the usual ones.
fn site_url(site: &str, link: &str) -> Option<String> {
    let link = link.trim();
    Some(match site {
        _ if link.is_empty() => return None,
        "al" => format!("https://anilist.co/manga/{link}"),
        "mal" => format!("https://myanimelist.net/manga/{link}"),
        "kt" => format!("https://kitsu.app/manga/{link}"),
        "ap" => format!("https://www.anime-planet.com/manga/{link}"),
        "nu" => format!("https://www.novelupdates.com/series/{link}"),
        "bw" => format!("https://bookwalker.jp/{link}"),
        // The site has replaced its numbers with other ids, but still redirects the old addresses.
        "mu" if link.bytes().all(|b| b.is_ascii_digit()) => format!("https://www.mangaupdates.com/series.html?id={link}"),
        "mu" => format!("https://www.mangaupdates.com/series/{link}"),
        _ if link.starts_with("https://") || link.starts_with("http://") => link.to_owned(),
        _ => return None,
    })
}

fn with_progress(manga: &Manga, read: &[String], chapters: &HashMap<String, ReadChapter>, read_dates: &HashMap<String, i64>) -> ImportedSeries {
    let mut numbered: Vec<_> = read.iter().filter_map(|id| chapters.get(id)).filter_map(|c| Some((c.number?, c.out_at))).filter(|(number, _)| *number < CHAPTER_NUMBER_LIMIT).collect();
    // A chapter can't have been read before it was out. One that was uploaded again has a later date, so the first upload counts.
    numbered.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.unwrap_or(i64::MAX).cmp(&b.1.unwrap_or(i64::MAX))));
    numbered.dedup_by_key(|(number, _)| *number);
    // Announcements often have a number far beyond all chapters.
    while let [.., (before, _), (highest, _)] = numbered[..] && is_implausible_after(before.max(1.0), highest) {
        numbered.pop();
    }
    let (highest, out_at) = numbered.last().map(|(number, out_at)| (*number, *out_at)).unzip();
    let read_oneshot = manga.is_oneshot && !read.is_empty();
    let mut titles = manga.titles.iter().cloned();
    ImportedSeries {
        title: titles.next().unwrap_or_default(),
        other_titles: titles.collect(),
        tracker_urls: manga.urls.clone(),
        tracker_chapter: highest.or(read_oneshot.then_some(1.0)),
        read_at: read.iter().filter_map(|id| read_dates.get(id)).max().copied().max(out_at.flatten()),
        is_progress_uncertain: read.iter().any(|id| !chapters.contains_key(id)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use futures::executor::block_on;
    
    use super::*;
    use crate::backup::import::ImportFile;
    use crate::{Config, ImportProgress, LogArea, LogLevel, Vendetta};

    type Failure = (u16, Vec<(&'static str, String)>);

    /// An account with four series that still exist: one with a status and progress, one that is only followed, a one-shot, and one on a list.
    #[derive(Default)]
    struct MockMangaDex {
        requests: Mutex<Vec<String>>,
        /// The status and headers of the next answers to requests other than for tokens.
        failures: Mutex<Vec<Failure>>,
        accepted_token: Mutex<String>,
        /// Requests for this get no answer.
        offline_at: Mutex<Option<&'static str>>,
        /// Requests for this are refused.
        forbidden_at: Mutex<Option<&'static str>>,
        secrets: Mutex<HashMap<String, String>>,
        logs: Mutex<Vec<String>>,
    }
    impl MockMangaDex {
        fn take_requests(&self) -> Vec<String> {
            std::mem::take(&mut self.requests.lock().unwrap())
        }
        fn fail(&self, status: u16, headers: Vec<(&'static str, String)>) {
            self.failures.lock().unwrap().push((status, headers));
        }
        fn token(&self, form: &HashMap<String, String>) -> (u16, Value) {
            if form["client_secret"] != "client-secret-1" {
                return (401, json!({ "error": "unauthorized_client" }));
            }
            let token = match form["grant_type"].as_str() {
                "password" if form["password"] == " pass word" => "access1",
                "refresh_token" if form["refresh_token"] == "refresh1" => "access2",
                _ => return (401, json!({ "error": "invalid_grant" })),
            };
            *self.accepted_token.lock().unwrap() = token.into();
            (200, json!({ "access_token": token, "refresh_token": "refresh1", "expires_in": 900 }))
        }
        fn answer(path: &str) -> Value {
            let manga = |id: &str, attributes: Value| json!({ "id": id, "attributes": attributes });
            let chapter = |id: &str, number: Value, date: &str| json!({ "id": id, "attributes": { "chapter": number, "publishAt": date, "readableAt": date } });
            let one = manga("one", json!({
                "title": { "ja-ro": "Ichi" }, "altTitles": [{ "en": "One" }, { "de": "Eins" }], "originalLanguage": "ja", "tags": [],
                "links": { "al": "11", "mu": "abc12", "raw": "https://shop.example/1", "amz": "" },
            }));
            let shot = manga("shot", json!({ "title": { "en": "Shot" }, "altTitles": [], "links": null, "tags": [{ "attributes": { "name": { "en": "Oneshot" } } }] }));
            let followed = manga("followed", json!({ "title": { "en": "Followed" }, "altTitles": [], "links": [], "tags": [] }));
            match path.split('?').next().unwrap() {
                "/manga/status" => json!({ "statuses": { "one": "on_hold", "shot": "completed", "gone": "reading" } }),
                "/user/follows/manga" => json!({ "data": [followed, one], "total": 2 }),
                "/user/list" => json!({ "data": [
                    { "attributes": { "name": "Best" }, "relationships": [{ "id": "one", "type": "manga" }, { "id": "me", "type": "user" }] },
                    { "attributes": { "name": "Others" }, "relationships": [{ "id": "elsewhere", "type": "manga" }] },
                ], "total": 2 }),
                "/manga" => json!({ "data": [shot] }),
                "/user/history" => json!({ "result": "ok", "ratings": [{ "chapterId": "s1", "readDate": "2024-05-01T00:00:00+00:00" }] }),
                "/manga/read" => json!({ "data": { "one": ["c1", "c2", "c2b", "notice", "deleted"], "shot": ["s1"] } }),
                "/rating" => json!({ "ratings": { "one": { "rating": 8 } } }),
                "/chapter" => json!({ "data": [
                    chapter("c1", json!("1"), "2020-01-01T00:00:00+00:00"), chapter("c2", json!("2.5"), "2020-02-01T00:00:00+00:00"),
                    chapter("c2b", json!("2.5"), "2021-02-01T00:00:00+00:00"), chapter("notice", json!("9999"), "2022-01-01T00:00:00+00:00"), chapter("s1", Value::Null, "2019-01-01T00:00:00+00:00"),
                ] }),
                other => panic!("{other} isn't needed"),
            }
        }
    }
    #[async_trait::async_trait]
    impl Platform for MockMangaDex {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            assert!(r.allowed_hosts.is_empty() && !r.uses_cookies);
            let respond = |status, body: Value| Ok(HttpResponse { status, headers: HashMap::new(), body: body.to_string().into_bytes() });
            if r.url == TOKEN_URL {
                let form: HashMap<_, _> = url::form_urlencoded::parse(&r.body.unwrap()).into_owned().collect();
                self.requests.lock().unwrap().push(format!("token {}", form["grant_type"]));
                let (status, body) = self.token(&form);
                return respond(status, body);
            }
            assert_eq!(r.method, "GET", "nothing is changed on MangaDex");
            let path = r.url.strip_prefix(API).unwrap();
            let name = path.split('?').next().unwrap();
            self.requests.lock().unwrap().push(name.to_owned());
            if *self.offline_at.lock().unwrap() == Some(name) {
                return Err(CoreError::Network { reason: "offline".into(), is_offline: true });
            }
            if *self.forbidden_at.lock().unwrap() == Some(name) {
                return respond(403, json!({}));
            }
            let failure = { let mut all = self.failures.lock().unwrap(); if all.is_empty() { None } else { Some(all.remove(0)) } };
            if let Some((status, headers)) = failure {
                return Ok(HttpResponse { status, headers: headers.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(), body: vec![] });
            }
            let token = r.headers.get("authorization").map(String::as_str);
            if matches!(name, "/manga" | "/chapter") {
                assert_eq!(token, None, "public requests go without the login");
            } else if token != Some(&format!("Bearer {}", self.accepted_token.lock().unwrap())) {
                return respond(401, json!({}));
            }
            respond(200, Self::answer(path))
        }
        async fn authorize(&self, _: String, _: String) -> Result<String> {
            Err(CoreError::Cancelled)
        }
        fn secret(&self, key: String) -> Option<String> {
            self.secrets.lock().unwrap().get(&key).cloned()
        }
        fn set_secret(&self, key: String, value: Option<String>) -> Result<()> {
            let mut secrets = self.secrets.lock().unwrap();
            match value {
                Some(value) => secrets.insert(key, value),
                None => secrets.remove(&key),
            };
            Ok(())
        }
        fn log(&self, _: LogLevel, _: LogArea, message: String) {
            self.logs.lock().unwrap().push(message);
        }
    }

    #[derive(Default)]
    struct Heard(Mutex<Vec<(u32, u32)>>);
    impl ImportProgress for Heard {
        fn advance(&self, loaded: u32, total: u32) {
            self.0.lock().unwrap().push((loaded, total));
        }
        fn is_cancelled(&self) -> bool {
            false
        }
    }

    /// Leaves as soon as the number of series is known.
    #[derive(Default)]
    struct Impatient(Heard);
    impl ImportProgress for Impatient {
        fn advance(&self, loaded: u32, total: u32) {
            self.0.advance(loaded, total);
        }
        fn is_cancelled(&self) -> bool {
            !self.0.0.lock().unwrap().is_empty()
        }
    }

    /// Leaves after this many checks.
    struct LeavingAfter(Mutex<u32>);
    impl ImportProgress for LeavingAfter {
        fn advance(&self, _: u32, _: u32) {}
        fn is_cancelled(&self) -> bool {
            let mut left = self.0.lock().unwrap();
            let is_cancelled = *left == 0;
            *left = left.saturating_sub(1);
            is_cancelled
        }
    }

    fn open() -> (Arc<MockMangaDex>, Arc<Vendetta>, tempfile::TempDir) {
        let (site, dir) = (Arc::new(MockMangaDex::default()), tempfile::tempdir().unwrap());
        let config = Config { data_dir: dir.path().to_string_lossy().into_owned(), bundled_repository: None, locale: "en".into(), demo: false };
        (site.clone(), Vendetta::new(site, config, None).unwrap(), dir)
    }
    fn id() -> String {
        "mangadex".into()
    }
    fn sign_in(core: &Vendetta, name: &str, secret: &str, password: &str) -> Result<()> {
        block_on(core.sign_in_for_import(id(), [" personal-client-1 ", secret, name, password].map(str::to_owned).into()))
    }
    fn load(core: &Vendetta) -> Result<Arc<ImportFile>> {
        block_on(core.load_account_library(id(), Arc::new(Heard::default())))
    }
    fn state(core: &Vendetta) -> (bool, bool) {
        let state = core.account_import_state(id()).unwrap();
        (state.is_signed_in, state.can_continue)
    }

    #[test]
    fn a_library_is_loaded_with_progress_ratings_and_lists() {
        let (site, core, _dir) = open();
        sign_in(&core, "Me", "client-secret-1", " pass word").unwrap();
        assert_eq!(state(&core), (true, false));
        let heard = Arc::new(Heard::default());
        let file = block_on(core.load_account_library(id(), heard.clone())).unwrap();
        assert_eq!(*heard.0.lock().unwrap(), [(0, 4), (4, 4)]);
        let library = &file.library;
        assert_eq!((library.series.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), library.left_out_count), (vec!["Followed", "Ichi", "Shot"], 1));
        assert_eq!(library.categories, ["Best"], "lists without any of these series aren't needed");
        let one = &library.series[1];
        assert_eq!((one.status, one.score, one.tracker_chapter, one.is_progress_uncertain), (Some(TrackingStatus::OnHold), Some(8.0), Some(2.5), true));
        assert_eq!(one.other_titles, ["One", "Eins"]);
        assert_eq!(one.tracker_urls, ["https://anilist.co/manga/11", "https://www.mangaupdates.com/series/abc12", "https://shop.example/1", "https://mangadex.org/title/one"]);
        assert_eq!(one.read_at, parse_timestamp("2020-02-01"), "the first upload of the last chapter");
        let shot = &library.series[2];
        assert_eq!((shot.tracker_chapter, shot.read_at), (Some(1.0), parse_timestamp("2024-05-01")));
        assert_eq!(file.series().iter().map(|r| r.detail.as_str()).collect::<Vec<_>>(), ["Plan to Read", "On Hold · Chapter 2.5 · Maybe further · 8/10", "Completed · Chapter 1"]);
        assert_eq!(state(&core), (false, true), "the login is deleted, but the review can be opened again");
        assert!(site.logs.lock().unwrap().iter().all(|l| ["pass", "secret", "access", "refresh"].iter().all(|word| !l.contains(word))));
    }

    #[test]
    fn dates_and_repeated_announcements_are_no_progress() {
        let manga = Manga { id: "a".into(), titles: vec!["A".into()], urls: vec![], is_oneshot: false };
        let progress = |numbers: &[f64]| {
            let chapters: HashMap<_, _> = numbers.iter().enumerate().map(|(i, n)| (i.to_string(), ReadChapter { id: i.to_string(), number: Some(*n), out_at: Some(1000 - i as i64) })).collect();
            let read: Vec<_> = (0..numbers.len()).map(|i| i.to_string()).collect();
            let series = with_progress(&manga, &read, &chapters, &HashMap::new());
            (series.tracker_chapter, series.read_at)
        };
        assert_eq!(progress(&[19.0, 20.0, 20.0]), (Some(20.0), Some(998)), "the first upload of the last chapter");
        assert_eq!(progress(&[19.0, 20.0, 9999.0, 9999.0]), (Some(20.0), Some(999)), "two uploads of an announcement");
        assert_eq!(progress(&[19.0, 20.0, 20_240_124.0, 20_240_131.0]), (Some(20.0), Some(999)), "two dates");
        assert_eq!(progress(&[20.0, 999_999.0, 999_999.0]), (Some(20.0), Some(1000)));
        assert_eq!(progress(&[20_240_131.0]), (None, None));
        assert_eq!(progress(&[250.0, 900.0]), (Some(250.0), Some(1000)));
        assert_eq!(progress(&[700.0, 900.0]), (Some(900.0), Some(999)), "a normal gap");
    }

    #[test]
    fn an_interrupted_import_continues_where_it_stopped() {
        let (site, core, _dir) = open();
        sign_in(&core, "Me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        *site.offline_at.lock().unwrap() = Some("/rating");
        assert!(matches!(load(&core), Err(CoreError::Network { .. })));
        assert_eq!(site.take_requests(), ["/manga/status", "/user/follows/manga", "/user/list", "/manga", "/user/history", "/manga/read", "/rating"]);
        assert_eq!(state(&core), (true, true));
        *site.offline_at.lock().unwrap() = None;
        assert_eq!(load(&core).unwrap().library.series.len(), 3);
        assert_eq!(site.take_requests(), ["/rating", "/chapter"]);
        // Everything is there now, so nothing is asked for and no login is needed.
        assert_eq!((load(&core).unwrap().library.series.len(), site.take_requests().len()), (3, 0));
        // The same account keeps what was loaded, and another one starts anew.
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        assert_eq!(state(&core), (true, true));
        sign_in(&core, "another reader", "client-secret-1", " pass word").unwrap();
        assert_eq!(state(&core), (true, false));
        core.forget_account_import(id()).unwrap();
        assert_eq!((state(&core), site.secrets.lock().unwrap().len()), ((false, false), 0));
    }

    #[test]
    fn an_account_without_a_history_can_continue_without_signing_in() {
        let (site, core, _dir) = open();
        *site.forbidden_at.lock().unwrap() = Some(HISTORY);
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        assert_eq!(load(&core).unwrap().library.series.len(), 3);
        assert_eq!(state(&core), (false, true));
        site.take_requests();
        assert_eq!((load(&core).unwrap().library.series.len(), site.take_requests().len()), (3, 0));
    }

    #[test]
    fn a_cancelled_import_asks_for_nothing_more_and_can_continue() {
        let (site, core, _dir) = open();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        assert_eq!(block_on(core.load_account_library(id(), Arc::new(Impatient::default()))).unwrap_err(), CoreError::Cancelled);
        assert_eq!(site.take_requests(), ["/manga/status", "/user/follows/manga", "/user/list"]);
        assert_eq!(state(&core), (true, true));
        load(&core).unwrap();
        assert_eq!(site.take_requests()[0], "/manga", "goes on with the next step");
    }

    #[test]
    fn a_cancelled_import_stops_waiting_and_keeps_the_login() {
        let (site, core, _dir) = open();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        let load_leaving_after = |checks: u32| block_on(core.load_account_library(id(), Arc::new(LeavingAfter(Mutex::new(checks))))).unwrap_err();
        site.fail(429, vec![("retry-after", "60".into())]);
        let started_at = Instant::now();
        assert_eq!(load_leaving_after(1), CoreError::Cancelled);
        assert!(started_at.elapsed() < Duration::from_secs(30), "doesn't wait to the end");
        assert_eq!(site.take_requests(), ["/manga/status"]);

        assert_eq!(load_leaving_after(8), CoreError::Cancelled);
        assert_eq!(site.take_requests().len(), 8, "left during the last request");
        assert_eq!(state(&core), (true, true));
        load(&core).unwrap();
        assert_eq!((state(&core), site.take_requests().len()), ((false, true), 0));
    }

    #[test]
    fn two_imports_never_load_at_the_same_time() {
        let (site, core, _dir) = open();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        site.fail(429, vec![("retry-after", "1".into())]);
        let start = || core.load_account_library(id(), Arc::new(Heard::default()));
        let (first, second) = block_on(futures::future::join(start(), start()));
        assert_eq!([first, second].map(|file| file.unwrap().library.series.len()), [3, 3]);
        assert_eq!(site.take_requests().iter().filter(|r| *r == "/manga/status").count(), 2, "the second one waited for the first");
    }

    #[test]
    fn a_failure_in_the_middle_keeps_what_was_loaded() {
        let (site, core, _dir) = open();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        site.fail(429, vec![("retry-after", "1".into())]);
        site.fail(429, vec![("x-ratelimit-retry-after", (now() + 1).to_string())]);
        load(&core).unwrap();
        assert_eq!(site.take_requests()[..4], ["/manga/status", "/manga/status", "/manga/status", "/user/follows/manga"], "waits and tries again");

        core.forget_account_import(id()).unwrap();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        site.take_requests();
        site.fail(429, vec![("x-ratelimit-retry-after", (now() + 900).to_string())]);
        assert!(matches!(load(&core), Err(CoreError::RateLimited { retry_after: 800..=900 })), "nobody waits for so long");
        site.fail(403, vec![]);
        assert_eq!(load(&core).unwrap_err(), CoreError::Http { status: 403 });
        assert_eq!(site.take_requests().len(), 2, "a refusal isn't tried again");
        assert!(core.account_import_state(id()).unwrap().is_signed_in);
    }

    #[test]
    fn an_expired_login_is_renewed_once() {
        let (site, core, _dir) = open();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        *site.accepted_token.lock().unwrap() = "none".into();
        site.take_requests();
        load(&core).unwrap();
        assert_eq!(site.take_requests()[..3], ["/manga/status", "token refresh_token", "/manga/status"]);

        core.forget_account_import(id()).unwrap();
        sign_in(&core, "me", "client-secret-1", " pass word").unwrap();
        (0..2).for_each(|_| site.fail(401, vec![]));
        assert_eq!(load(&core).unwrap_err(), CoreError::LoginRequired);
        assert_eq!(state(&core), (false, false));
    }

    #[test]
    fn a_wrong_login_says_what_is_wrong() {
        let (site, core, _dir) = open();
        let error = |secret: &str, password: &str| sign_in(&core, "me", secret, password).unwrap_err().to_string();
        assert_eq!(error("client-secret-1", "pass word"), "The name or the password is wrong");
        assert!(error("wrong-secret", " pass word").contains("client is approved"));
        assert_eq!((state(&core), site.secrets.lock().unwrap().len()), ((false, false), 0));
        assert_eq!(load(&core).unwrap_err(), CoreError::LoginRequired);
    }
}
