//! Media servers and Suwayomi, with mocks that respond as in the documentation of their APIs.

use std::sync::Mutex;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::*;
use crate::library::history::ChapterProgress;
use crate::sources::catalog::SourceListing;
use crate::tests::extensions::IDEAL_CONDITIONS;

const LOCAL_URL: &str = "http://192.168.1.10:5000";
const REMOTE_URL: &str = "https://home.example/kavita";

#[derive(Default)]
struct MockServers {
    /// Urls that don't respond.
    unreachable: Mutex<Vec<&'static str>>,
    /// Urls of other devices, which also ask for a password.
    foreign: Mutex<Vec<&'static str>>,
    /// The `WWW-Authenticate` header of a proxy in front of all servers, which accepts the same login.
    proxy_realm: Mutex<Option<&'static str>>,
    /// A url with a fixed status, instead of the server.
    fixed_response: Mutex<Option<(&'static str, u16)>>,
    /// Whether requests lead to a site check.
    requires_challenge: Mutex<bool>,
    requests: Mutex<Vec<HttpRequest>>,
    secrets: Mutex<HashMap<String, String>>,
    /// The access token that is currently valid.
    token: Mutex<&'static str>,
    /// How much the number of the volume has gone up since it was added.
    renumbered: Mutex<f64>,
    /// Whether Komga has ended the session since the last request.
    has_ended_session: Mutex<bool>,
    /// Whether the chapter has a number and no volume.
    has_number: Mutex<bool>,
    /// The number of pages read of the chapter, and when.
    read: Mutex<(u64, String)>,
}
impl MockServers {
    fn last_request(&self) -> HttpRequest {
        self.requests.lock().unwrap().last().unwrap().clone()
    }
    fn kavita(&self, r: &HttpRequest) -> (u16, Value) {
        if r.url.ends_with("/api/Admin/exists") {
            return (200, json!(true));
        }
        if r.headers.get("x-api-key").map(String::as_str) != Some("a key") {
            return (401, Value::Null);
        }
        let path = r.url.split_once("/api/").unwrap().1;
        let series = json!({ "id": 7, "name": "The Lamp", "libraryId": 2, "format": 1 });
        (200, match path.split('?').next().unwrap() {
            "Series/v2" => {
                let body: Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                let has_books = !body["statements"].as_array().unwrap().contains(&json!({ "field": 21, "comparison": 8, "value": "3" }));
                if has_books { json!([series, { "id": 8, "name": "A Book", "libraryId": 3, "format": 3 }]) } else { json!([series]) }
            }
            "Series/7" => series,
            "Series/metadata" => json!({
                "summary": "Text", "genres": [{ "id": 4, "title": "Drama" }], "publicationStatus": 0, "webLinks": "https://www.site.example/comic/3,",
                "writers": [{ "id": 1, "name": "X" }], "pencillers": [{ "id": 1, "name": "X" }, { "id": 2, "name": "Y" }],
            }),
            "Series/volumes" if *self.has_number.lock().unwrap() => json!([{ "minNumber": -100_000.0, "chapters": [{ "id": 31, "range": "1", "minNumber": 1.0, "isSpecial": false, "title": "1", "files": [{ "format": 4 }],
                "volumeId": 5, "pages": 2, "pagesRead": self.read.lock().unwrap().0, "lastReadingProgressUtc": self.read.lock().unwrap().1 }] }]),
            "Series/volumes" => json!([{ "minNumber": 1.0 + *self.renumbered.lock().unwrap(), "chapters": [{ "id": 31, "range": "1", "minNumber": -100_000.0, "isSpecial": false, "title": "Volume 1", "files": [{ "format": 4 }],
                "volumeId": 5, "pages": 2, "pagesRead": self.read.lock().unwrap().0, "lastReadingProgressUtc": self.read.lock().unwrap().1 }] }]),
            "Reader/progress" => {
                let body: Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                assert_eq!((&body["seriesId"], &body["libraryId"], &body["volumeId"], &body["chapterId"]), (&json!(7), &json!(2), &json!(5), &json!(31)));
                *self.read.lock().unwrap() = (body["pageNum"].as_u64().unwrap(), "2021-01-01T00:00:00".into());
                json!(true)
            }
            "Series/chapter" => {
                let (pages_read, at) = self.read.lock().unwrap().clone();
                json!({ "id": 31, "range": "1", "minNumber": -100_000.0, "title": "Volume 1", "pages": 2, "pagesRead": pages_read, "lastReadingProgressUtc": at })
            }
            "Reader/mark-multiple-read" | "Reader/mark-multiple-unread" => {
                let body: Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                assert_eq!(body, json!({ "seriesId": 7, "volumeIds": [], "chapterIds": [31] }));
                *self.read.lock().unwrap() = (if path.ends_with("unread") { 0 } else { 2 }, "2021-01-01T00:00:00".into());
                return (200, Value::Null);
            }
            // Chapter 32 has more pages than there can be.
            "Reader/chapter-info" => json!({ "pages": if path.contains("chapterId=32") { u32::MAX } else { 2 } }),
            "Library/libraries" => json!([{ "id": 2, "name": "Comics" }]),
            "Metadata/genres" => json!([{ "id": 4, "title": "Drama" }]),
            "Reader/image" => json!("a picture"),
            _ => return (404, Value::Null),
        })
    }
    /// Requires a token if one is set.
    fn suwayomi(&self, r: &HttpRequest) -> (u16, Value) {
        let token = *self.token.lock().unwrap();
        let body: Value = serde_json::from_slice(r.body.as_deref().unwrap_or(b"{}")).unwrap();
        if body["query"].as_str().is_some_and(|q| q.contains("login(")) {
            let is_right = body["variables"] == json!({ "user": "me", "password": "secret" }) && !r.headers.contains_key("authorization");
            return (200, if is_right { json!({ "data": { "login": { "accessToken": token } } }) } else { json!({ "errors": [{ "message": "Incorrect username or password." }] }) });
        }
        if body["query"].as_str().is_some_and(|q| q.contains("aboutServer")) {
            return (200, json!({ "data": { "aboutServer": { "name": "Suwayomi-Server" } } }));
        }
        if body["query"].as_str().is_some_and(|q| q.contains("addExtensionStore")) {
            let is_index = body["variables"]["url"] == "https://raw.githubusercontent.com/some/sources/repo/index.pb";
            return (200, if is_index { json!({ "data": {} }) } else { json!({ "errors": [{ "message": "Not an index" }] }) });
        }
        let is_in = token.is_empty() || r.headers.get("authorization") == Some(&format!("Bearer {token}"));
        match (is_in, r.url.contains("/graphql")) {
            (true, true) => (200, json!({ "data": { "sources": { "totalCount": 0, "nodes": [{ "id": "1", "name": "S", "lang": "en", "iconUrl": "/api/v1/icon", "isConfigurable": false, "isNsfw": false, "supportsLatest": true }] } } })),
            (true, false) => (200, json!("a picture")),
            (false, true) => (200, json!({ "errors": [{ "message": "Unauthorized" }], "data": null })),
            (false, false) => (401, Value::Null),
        }
    }
}

#[async_trait::async_trait]
impl Platform for MockServers {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        self.requests.lock().unwrap().push(r.clone());
        if r.url.contains("self-signed.example") {
            return Err(net::untrusted_certificate_error());
        }
        if self.unreachable.lock().unwrap().iter().any(|a| r.url.starts_with(a)) {
            return Err(CoreError::Network { reason: "nobody".into(), is_offline: false });
        }
        if self.foreign.lock().unwrap().iter().any(|a| r.url.starts_with(a)) {
            let headers = HashMap::from([("www-authenticate".to_owned(), r#"Basic realm="Router""#.to_owned())]);
            return Ok(HttpResponse { status: 401, headers, body: b"<html>".into() });
        }
        if let Some((address, status)) = *self.fixed_response.lock().unwrap() && r.url.starts_with(address) {
            return Ok(HttpResponse { status, headers: HashMap::new(), body: vec![] });
        }
        if let Some(gate) = *self.proxy_realm.lock().unwrap() && r.headers.get("authorization").map(String::as_str) != Some("Basic bWU6c2VjcmV0") {
            return Ok(HttpResponse { status: 401, headers: HashMap::from([("www-authenticate".into(), gate.into())]), body: vec![] });
        }
        if *self.requires_challenge.lock().unwrap() {
            return Ok(HttpResponse { status: 403, headers: HashMap::from([("cf-mitigated".into(), "challenge".into())]), body: vec![] });
        }
        if r.url.contains(":25600") {
            let (is_right, is_claim) = (r.headers.get("authorization").map(String::as_str) == Some("Basic bWU6c2VjcmV0"), r.url.ends_with("/claim"));
            if is_right && std::mem::take(&mut *self.has_ended_session.lock().unwrap()) {
                return Ok(HttpResponse { status: 200, headers: HashMap::from([("x-auth-token".into(), String::new())]), body: b"This session has been expired".to_vec() });
            }
            let headers = if is_right && r.headers["x-auth-token"] != "a session" { HashMap::from([("x-auth-token".into(), "a session".into())]) } else { HashMap::new() };
            let body = json!({ "isClaimed": true, "content": [], "last": true });
            return Ok(HttpResponse { status: if is_right || is_claim { 200 } else { 401 }, headers, body: body.to_string().into_bytes() });
        }
        let (status, body) = if r.url.contains(":4567") { self.suwayomi(&r) } else { self.kavita(&r) };
        Ok(HttpResponse { status, headers: HashMap::new(), body: body.to_string().into_bytes() })
    }
    async fn authorize(&self, _: String, _: String) -> Result<String> {
        Err(CoreError::Cancelled)
    }
    fn secret(&self, key: String) -> Option<String> {
        self.secrets.lock().unwrap().get(&key).cloned()
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<()> {
        let mut all = self.secrets.lock().unwrap();
        match value {
            Some(v) => drop(all.insert(key, v)),
            None => drop(all.remove(&key)),
        }
        Ok(())
    }
    fn log(&self, _: LogLevel, _: LogArea, line: String) {
        println!("{line}");
    }
}

fn open(dir: &tempfile::TempDir) -> (Arc<Vendetta>, Arc<MockServers>) {
    let mock = Arc::new(MockServers::default());
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    (Vendetta::new(mock.clone(), config, None).unwrap(), mock)
}
fn entry(kind: ServerKind, address: &str, user: &str, password: &str) -> ServerInput {
    ServerInput { kind, url: address.into(), remote_url: String::new(), user_name: user.into(), password: password.into() }
}

#[test]
fn kavita_series_and_pages_load() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let refused = block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "wrong"), None)).unwrap_err();
    assert!(matches!(refused, CoreError::Source { fault: SourceFault::ServerLoginFailed, .. }));
    let untrusted = block_on(core.connect_server(entry(ServerKind::Kavita, "self-signed.example", "", "a key"), None)).unwrap_err();
    assert!(matches!(untrusted, CoreError::Source { fault: SourceFault::ServerUntrusted, .. }));
    assert!(core.servers().unwrap().is_empty() && core.source_backends().unwrap().is_empty());
    let server = block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    assert_eq!((server.id.as_str(), server.name.as_str()), ("kavita", "Kavita"));
    block_on(async {
        let source = core.reading_sources(SourceBackend::MediaServer).await.unwrap().remove(0);
        let found = core.search_source(source.backend, source.id.clone(), "lamp".into(), 1).await.unwrap();
        assert_eq!(found.items.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["The Lamp"], "text can't be shown");
        let sent: Value = serde_json::from_slice(&mock.last_request().body.unwrap()).unwrap();
        assert_eq!(sent["statements"], json!([{ "field": 1, "comparison": 7, "value": "lamp" }, { "field": 21, "comparison": 8, "value": "3" }]));

        let m = found.items.into_iter().next().unwrap();
        let cover = m.cover.clone().unwrap();
        assert!(!cover.contains("192.168") && !cover.contains("key"), "{cover}");
        let link = SourceLink { backend: source.backend, source: source.id, source_name: source.name, manga: m.id, title: m.title, cover: m.cover, detail: m.detail };
        let provider = core.provider(SourceBackend::MediaServer).unwrap();
        let about = provider.fetch_details(&link).await.unwrap();
        assert_eq!((about.authors, about.status, about.url), (vec!["X".to_owned(), "Y".to_owned()], Some("Ongoing"), Some(format!("{LOCAL_URL}/library/2/series/7"))));
        assert_eq!(about.links, [("site.example".to_owned(), "https://www.site.example/comic/3".to_owned())]);
        let chapter = core.fetch_source_chapters(link.clone(), false).await.unwrap().remove(0);
        assert_eq!((chapter.name.as_str(), chapter.volume.as_deref(), chapter.number.as_deref()), ("Vol.1", Some("1"), None));
        assert_eq!(provider.chapter_url(&link, &chapter).await.unwrap(), Some(format!("{LOCAL_URL}/library/2/series/7/chapter/31")));
        let endless = SourceChapter { id: "32".into(), ..chapter.clone() };
        assert_eq!(core.fetch_chapter_pages(link.clone(), endless).await.unwrap().len(), 20_000);
        let pages = core.fetch_chapter_pages(link, chapter).await.unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(core.fetch_extension_image(pages[1].clone(), true).await.unwrap(), br#""a picture""#);
        assert_eq!(mock.last_request().url, format!("{LOCAL_URL}/api/Reader/image?chapterId=31&page=1&extractPdf=true&apiKey=a+key"));
        assert!(mock.last_request().is_awaited);
        core.fetch_extension_image(pages[1].clone(), false).await.unwrap();
        assert!(!mock.last_request().is_awaited, "nobody has opened the chapter yet");

        let filters = core.provider(SourceBackend::MediaServer).unwrap().fetch_filters("kavita").await.unwrap();
        assert_eq!(filters.len(), 4);
        assert!(provider.fetch_listing("kavita", SourceListing::Latest, 1).await.is_ok());
        let gone = provider.fetch_listing("kavita-elsewhere", SourceListing::Latest, 1).await.err().unwrap();
        assert_eq!(describe_error(gone).suggested_action.unwrap().target, RecoveryTarget::Server { id: "kavita-elsewhere".into() });
    });
}

#[test]
fn progress_syncs_with_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    let link = SourceLink {
        backend: SourceBackend::MediaServer, source: "kavita".into(), source_name: "Kavita".into(), manga: "7".into(), title: "The Lamp".into(), cover: None, detail: Some("2".into()),
    };
    let (t, id) = (|| "t".to_owned(), || "a".to_owned());
    core.link_source(t(), id(), link.clone()).unwrap();
    let item = SeriesItem { id: id(), title: "The Lamp".into(), ..Default::default() };
    let chapter = Chapter { id: "v1".into(), name: "Volume 1".into(), volume: Some("1".into()), ..Default::default() };
    let opens = |is_private| {
        let opened = block_on(core.open_chapter(t(), id(), chapter.clone(), vec![link.clone()], None, is_private)).unwrap();
        let OpenedChapter::Found { link, lookup, index, .. } = opened else { panic!("{opened:?}") };
        let source = lookup.chapters[index as usize].clone();
        block_on(core.start_chapter(t(), id(), chapter.clone(), link, source, is_private)).map(|r| (r.page, r.page_count, r.is_finished))
    };
    let elsewhere = || opens(false);
    let read = |page, finished| core.record_reading(t(), item.clone(), ChapterProgress { chapter: "v1".into(), name: String::new(), page, page_offset: 0.5, page_count: 2, is_finished: finished, read_at: 0 }, 1).unwrap();
    let here = || core.series_history(t(), id()).unwrap().into_iter().map(|r| (r.page, r.is_finished)).collect::<Vec<_>>();
    let there = || mock.read.lock().unwrap().0;
    let step = || block_on(core.run_pending_work(IDEAL_CONDITIONS)).unwrap();
    let learns = || block_on(core.fetch_remote_progress(t(), id(), vec![chapter.clone()])).unwrap();

    *mock.read.lock().unwrap() = (1, "2020-01-01T00:00:00.123".into());
    assert_eq!((opens(true), here()), (None, vec![]));
    let kept = || core.offline_chapter(t(), id(), "v1".into(), vec![link.clone()], None, false).unwrap();
    assert!(kept().is_none(), "progress in private mode isn't reported");
    *mock.read.lock().unwrap() = (0, String::new());
    assert_eq!(elsewhere(), None);
    assert!(kept().is_some());
    for number in [1.0, 0.0] {
        *mock.renumbered.lock().unwrap() = number;
        block_on(core.chapters_with_max_age(link.clone(), 0)).unwrap();
        assert_eq!(kept().is_some(), number == 0.0, "the file is another volume now");
    }
    // Another device has read further while this one was offline. The server's progress isn't reduced, regardless of the dates.
    for when in ["2020-01-01T00:00:00", "2100-01-01T00:00:00", ""] {
        *mock.read.lock().unwrap() = (1, when.into());
        read(0, false);
        step();
        assert_eq!((there(), core.store.jobs(None).unwrap().len()), (1, 0), "{when}");
    }
    core.store.db().execute("DELETE FROM marks", []).unwrap();
    *mock.read.lock().unwrap() = (1, "2020-01-01T00:00:00.123".into());
    assert_eq!((elsewhere(), here()), (Some((1, 2, false)), vec![(1, false)]));
    assert_eq!(elsewhere(), None, "the progress is already saved");

    // The server doesn't know about pages that were separated here.
    let pages = core.page_rebuilder(t(), id(), "v1".into(), vec!["x".into(), "y".into()], false).unwrap();
    pages.set_height(0, 1000);
    assert!(pages.split(0, 0.5, vec![500]));
    core.save_rebuilt_pages(t(), id(), "v1".into(), pages).unwrap();
    let separated = ChapterProgress { chapter: "v1".into(), name: String::new(), page: 2, page_offset: 0.0, page_count: 3, is_finished: false, read_at: 0 };
    *mock.read.lock().unwrap() = (0, String::new());
    core.record_reading(t(), item.clone(), separated, 1).unwrap();
    step();
    assert_eq!(there(), 1);
    *mock.read.lock().unwrap() = (1, "2100-01-01T00:00:00".into());
    assert!(!learns(), "the same place");
    let mark = core.mark_chapters_read(t(), item.clone(), vec![NamedChapter { id: "v1".into(), name: "Volume 1".into() }]).unwrap();
    step();
    assert_eq!(there(), 2);
    core.undo(mark).unwrap();
    step();
    assert_eq!(there(), 1, "undoing it also returns to the image");

    // Only the latest progress is reported.
    *mock.read.lock().unwrap() = (0, String::new());
    read(0, false);
    read(1, true);
    core.cancel_downloads().unwrap();
    mock.unreachable.lock().unwrap().push(LOCAL_URL);
    let waits = step();
    assert!(waits.did_work, "it tries");
    let waits = step();
    assert_eq!((waits.has_more_work, waits.waiting_reason, waits.retry_after_seconds.is_some()), (false, None, true), "waiting reports aren't shown to the user");
    mock.unreachable.lock().unwrap().clear();
    core.retry_sources().unwrap();
    mock.requests.lock().unwrap().clear();
    step();
    assert_eq!((there(), mock.requests.lock().unwrap().len()), (2, 3), "one request each to probe, load and save");
    assert!(core.store.jobs(None).unwrap().is_empty());

    // The server answers again, so nothing has to wait for it anymore.
    read(0, true);
    mock.unreachable.lock().unwrap().push(LOCAL_URL);
    step();
    mock.unreachable.lock().unwrap().clear();
    step();
    assert_eq!(core.store.jobs(None).unwrap().len(), 1, "it still waits");
    learns();
    // Reading the chapter again doesn't change the server's progress.
    step();
    assert_eq!((there(), core.store.jobs(None).unwrap().len()), (2, 0));
    assert!(!learns());
    // The history is empty, as on a new device. The server was slow a moment ago.
    core.job_state.unresponsive_servers.lock().unwrap().insert(jobs::source_lane(&link), i64::MAX);
    core.store.db().execute("DELETE FROM marks", []).unwrap();
    assert!(learns() && !learns());
    assert_eq!(here(), [(1, true)]);
    core.mark_chapters_unread(t(), id(), vec!["v1".into()]).unwrap();
    *mock.read.lock().unwrap() = (2, "2022-01-01T00:00:00".into());
    assert!(!learns() && here().is_empty(), "the reader knows better");
}

#[test]
fn komga_checks_the_password_once() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let session = || mock.last_request().headers["x-auth-token"].clone();
    block_on(core.connect_server(entry(ServerKind::Komga, "http://192.168.1.10:25600", "me", "secret"), None)).unwrap();
    assert_eq!(session(), "new");
    let provider = core.provider(SourceBackend::MediaServer).unwrap();
    block_on(provider.fetch_listing("komga", SourceListing::Latest, 1)).unwrap();
    assert_eq!((session().as_str(), mock.last_request().headers["authorization"].as_str()), ("a session", "Basic bWU6c2VjcmV0"));
    // The administrator has changed something about the user.
    *mock.has_ended_session.lock().unwrap() = true;
    block_on(provider.fetch_listing("komga", SourceListing::Latest, 1)).unwrap();
    assert_eq!(session(), "new");
}

#[test]
fn marks_are_sent_to_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    let t = || "app.sources".to_owned();
    let item = block_on(core.search(t(), "lamp".into(), HashMap::new(), None)).unwrap().items.remove(0);
    let chapter = block_on(core.fetch_chapters(t(), item.id.clone(), "en".into())).unwrap().remove(0);
    let named = || vec![NamedChapter { id: chapter.id.clone(), name: chapter.name.clone() }];
    let there = || mock.read.lock().unwrap().0;
    let sends = || {
        while block_on(core.run_pending_work(IDEAL_CONDITIONS)).unwrap().did_work {}
        assert!(core.store.jobs(None).unwrap().is_empty());
        there()
    };
    let undo = core.mark_chapters_read(t(), item.clone(), named()).unwrap();
    assert_eq!((there(), sends()), (0, 2));
    core.undo(undo).unwrap();
    assert_eq!(sends(), 0);
    core.mark_chapters_read(t(), item.clone(), named()).unwrap();
    assert_eq!(sends(), 2);
    let undo = core.mark_chapters_unread(t(), item.id.clone(), vec![chapter.id.clone()]).unwrap();
    assert_eq!(sends(), 0);
    core.undo(undo).unwrap();
    assert_eq!(sends(), 2);
    // Read further on another device since then, while this one was offline.
    core.mark_chapters_unread(t(), item.id.clone(), vec![chapter.id.clone()]).unwrap();
    core.store.db().execute("UPDATE jobs SET data = json_set(data, '$.place.at', ?1)", [store::now() - 3600]).unwrap();
    *mock.read.lock().unwrap() = (2, "2100-01-01T00:00:00".into());
    assert_eq!(sends(), 2);

    // Begun again before the server learned that it is unread.
    *mock.read.lock().unwrap() = (2, "2021-01-01T00:00:00".into());
    core.mark_chapters_unread(t(), item.id.clone(), vec![chapter.id.clone()]).unwrap();
    let link = core.source_links(t(), item.id.clone()).unwrap().remove(0);
    let source = block_on(core.chapters_with_max_age(link.clone(), 0)).unwrap().remove(0);
    assert!(block_on(core.start_chapter(t(), item.id.clone(), chapter.clone(), link, source, false)).is_none());
    for _ in 0..2 {
        let begun = ChapterProgress { chapter: chapter.id.clone(), name: chapter.name.clone(), page: 1, page_offset: 0.0, page_count: 2, is_finished: false, read_at: 0 };
        core.record_reading(t(), item.clone(), begun, 1).unwrap();
    }
    assert_eq!(sends(), 1);
}

#[test]
fn undoing_read_up_to_here_is_sent_to_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    *mock.has_number.lock().unwrap() = true;
    let t = || "app.sources".to_owned();
    let item = block_on(core.search(t(), "lamp".into(), HashMap::new(), None)).unwrap().items.remove(0);
    let chapter = block_on(core.fetch_chapters(t(), item.id.clone(), "en".into())).unwrap().remove(0);
    core.set_tracking(t(), item.clone(), Some(Tracking::default())).unwrap();
    let sends = || {
        while block_on(core.run_pending_work(IDEAL_CONDITIONS)).unwrap().did_work {}
        mock.read.lock().unwrap().0
    };
    let undo_last = || core.undo_action(core.store.actions(1).unwrap()[0].0).unwrap();
    core.mark_read_up_to(t(), item.clone(), chapter.clone()).unwrap();
    assert_eq!(sends(), 2);
    undo_last();
    assert_eq!((sends(), core.library(t()).unwrap()[0].tracking.chapter.clone()), (0, None));
    // Both before the server was asked.
    core.mark_read_up_to(t(), item.clone(), chapter.clone()).unwrap();
    undo_last();
    assert_eq!(sends(), 0);
    // A number that the user typed was never sent, so undoing it isn't either.
    *mock.read.lock().unwrap() = (2, "2021-01-01T00:00:00".into());
    core.change_tracking(t(), vec![TrackingChange { item: item.clone(), tracking: Some(Tracking { chapter: Some("1".into()), ..Default::default() }) }]).unwrap();
    undo_last();
    assert_eq!(sends(), 2);
    // Read to the end since then.
    core.mark_read_up_to(t(), item.clone(), chapter.clone()).unwrap();
    core.mark_chapters_read(t(), item, vec![NamedChapter { id: chapter.id, name: chapter.name }]).unwrap();
    core.undo_action(core.store.actions(2).unwrap()[1].0).unwrap();
    assert_eq!(sends(), 2);
}

#[test]
fn the_library_counts_what_was_read_on_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    *mock.has_number.lock().unwrap() = true;
    let t = || "app.sources".to_owned();
    let item = block_on(core.search(t(), "lamp".into(), HashMap::new(), None)).unwrap().items.remove(0);
    let chapters = block_on(core.fetch_chapters(t(), item.id.clone(), "en".into())).unwrap();
    assert_eq!(chapters[0].number.as_deref(), Some("1"));
    let learns = || block_on(core.fetch_remote_progress(t(), item.id.clone(), chapters.clone())).unwrap();
    let change = |tracking| core.change_tracking(t(), vec![TrackingChange { item: item.clone(), tracking }]).unwrap().unwrap();
    let planned = || Some(Tracking { status: TrackingStatus::Planned, ..Default::default() });
    let there = || core.library(t()).unwrap().remove(0).tracking;
    // Read there while the series is in the library.
    change(planned());
    *mock.read.lock().unwrap() = (1, "2021-01-01T00:00:00".into());
    assert!(learns());
    assert_eq!(there().chapter, None);
    *mock.read.lock().unwrap() = (2, "2021-01-02T00:00:00".into());
    assert!(learns());
    assert_eq!((there().status, there().chapter.as_deref()), (TrackingStatus::Planned, Some("1")));
    // Another number that the user picked later stays.
    change(planned());
    assert!(!learns());
    assert_eq!(there().chapter, None);
    // Read there before the series is added.
    change(None);
    change(planned());
    assert_eq!(there().chapter.as_deref(), Some("1"));
    // Chapter 1 has no mark any more, only the number in the library says that it was read.
    let numbered = |n: &str| Chapter { id: format!("c{n}"), number: Some(n.into()), name: n.into(), ..Default::default() };
    let list = ["3", "2", "1"].map(numbered);
    core.store.db().execute("DELETE FROM marks", []).unwrap();
    core.mark_chapters_read(t(), item.clone(), vec![NamedChapter { id: "c2".into(), name: String::new() }]).unwrap();
    core.count_read_chapters("app.sources", &item.id, &list).unwrap();
    assert_eq!(there().chapter.as_deref(), Some("2"));
    core.mark_chapters_unread(t(), item.id.clone(), vec!["c1".into()]).unwrap();
    core.mark_chapters_read(t(), item.clone(), vec![NamedChapter { id: "c3".into(), name: String::new() }]).unwrap();
    core.count_read_chapters("app.sources", &item.id, &list).unwrap();
    assert_eq!(there().chapter.as_deref(), Some("2"), "the user wants to read chapter 1 again");
}

#[test]
fn servers_keep_their_ids_when_they_move() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let connect = |entry, id: Option<&str>| block_on(core.connect_server(entry, id.map(str::to_owned)));
    connect(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None).unwrap();
    let second = connect(entry(ServerKind::Kavita, "http://192.168.1.11:5000", "", "a key"), None).unwrap();
    assert_eq!((second.id.as_str(), second.name.as_str()), ("kavita-192-168-1-11-5000", "Kavita · 192.168.1.11"));
    let same_host = connect(entry(ServerKind::Kavita, "http://192.168.1.11:5001/comics", "", "a key"), None).unwrap();
    assert_eq!(same_host.name, "Kavita · 192.168.1.11:5001/comics");
    core.disconnect_server(same_host.id).unwrap();
    core.disconnect_server("kavita".into()).unwrap();
    assert_eq!(core.servers().unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Kavita"]);
    assert!(!mock.secrets.lock().unwrap().contains_key("server-kavita"));
    let third = connect(entry(ServerKind::Kavita, "http://192.168.1.12:5000", "", "a key"), None).unwrap();
    assert_eq!(third.id, "kavita-192-168-1-12-5000", "links to the first server don't lead to another one");
    assert_eq!(connect(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None).unwrap().id, "kavita");

    // A second url. The key is only used for the urls it was entered for.
    let kavita = core.server("kavita".into()).unwrap();
    mock.requests.lock().unwrap().clear();
    for (address, away) in [(LOCAL_URL, REMOTE_URL), ("http://192.168.1.13:5000", ""), ("https://192.168.1.10:5000", "")] {
        assert!(!sources::servers::can_reuse_login(kavita.clone(), address.into(), away.into()));
        assert!(connect(ServerInput { remote_url: away.into(), ..entry(ServerKind::Kavita, address, "", "") }, Some("kavita")).is_err());
    }
    assert!(mock.requests.lock().unwrap().is_empty() && core.server("kavita".into()).unwrap() == kavita);
    assert!(sources::servers::can_reuse_login(kavita, "192.168.1.10:5000/".into(), " ".into()));
    mock.unreachable.lock().unwrap().push(LOCAL_URL);
    connect(ServerInput { remote_url: REMOTE_URL.into(), ..entry(ServerKind::Kavita, LOCAL_URL, "", "a key") }, Some("kavita")).unwrap();
    connect(ServerInput { remote_url: REMOTE_URL.into(), ..entry(ServerKind::Kavita, LOCAL_URL, "", "") }, Some("kavita")).unwrap();
    let list = || block_on(core.search_source(SourceBackend::MediaServer, "kavita".into(), String::new(), 1));
    mock.requests.lock().unwrap().clear();
    assert!(list().is_ok() && list().is_ok());
    let asked: Vec<_> = mock.requests.lock().unwrap().iter().map(|r| r.url.starts_with(REMOTE_URL)).collect();
    assert_eq!(asked, [true, true], "the url that works is cached");
    // In the local network again, where the remote url can't be reached.
    *mock.unreachable.lock().unwrap() = vec![REMOTE_URL];
    assert!(list().is_err() && list().is_ok(), "after a failure both are tried again");
    assert!(mock.last_request().url.starts_with(LOCAL_URL));
}

#[test]
fn logins_are_only_sent_to_their_server() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let connect = |entry| block_on(core.connect_server(entry, None));
    connect(ServerInput { remote_url: REMOTE_URL.into(), ..entry(ServerKind::Kavita, LOCAL_URL, "", "a key") }).unwrap();
    connect(entry(ServerKind::Suwayomi, "192.168.1.10:4567", "me", "secret")).unwrap();
    assert_eq!(core.available_server_kinds().unwrap(), [ServerKind::Komga, ServerKind::Kavita]);
    let list = || block_on(core.search_source(SourceBackend::MediaServer, "kavita".into(), String::new(), 1));
    let sources = || block_on(core.reading_sources(SourceBackend::Server));
    assert!(list().is_ok() && sources().is_ok() && mock.last_request().url.starts_with("http://192.168.1.10"));

    // In another network, a different device has the server's local address.
    *mock.foreign.lock().unwrap() = vec!["http://192.168.1.10"];
    mock.requests.lock().unwrap().clear();
    core.on_network_changed();
    assert!(list().is_ok() && mock.last_request().url.starts_with(REMOTE_URL));
    assert!(matches!(sources().unwrap_err(), CoreError::Source { fault: SourceFault::ServerUnreachable, .. }), "the server only counts as unreachable");
    for r in mock.requests.lock().unwrap().iter().filter(|r| r.url.starts_with("http://192.168.1.10")) {
        let said = format!("{r:?} {}", String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()));
        assert!(!["a key", "a+key", "secret", "authorization", "x-api-key"].iter().any(|s| said.contains(s)), "{said}");
    }
    // The server can't be connected there without typing the login again.
    let again = |kind, id: &str| block_on(core.connect_server(entry(kind, if kind == ServerKind::Kavita { LOCAL_URL } else { "192.168.1.10:4567" }, "me", ""), Some(id.into()))).unwrap_err();
    mock.requests.lock().unwrap().clear();
    assert!(describe_error(again(ServerKind::Kavita, "kavita")).text.contains("There is no Kavita"));
    assert!(describe_error(again(ServerKind::Suwayomi, "suwayomi")).text.contains("isn't yours"));
    assert!(mock.requests.lock().unwrap().iter().all(|r| !r.headers.contains_key("authorization") && !r.headers.contains_key("x-api-key")));
    assert_eq!(connect(entry(ServerKind::Komga, "192.168.1.10:25600", "me", "typed")).unwrap_err().to_string(), "The server refused the username or password");

    // Addresses like those of Tailscale can also belong to other networks.
    *mock.foreign.lock().unwrap() = vec!["http://100.64"];
    mock.requests.lock().unwrap().clear();
    assert!(connect(entry(ServerKind::Kavita, "100.64.0.9:5000", "", "a key")).is_err());
    assert!(mock.requests.lock().unwrap().iter().all(|r| !r.headers.contains_key("x-api-key")));

    // Public hosts are only used without https if the user typed that.
    *mock.unreachable.lock().unwrap() = vec!["https://comics.site.example"];
    let refused = connect(entry(ServerKind::Kavita, "comics.site.example", "", "a key")).unwrap_err();
    assert!(mock.last_request().url.starts_with("https://") && describe_error(refused).text.contains("http://"));
    assert_eq!(connect(entry(ServerKind::Kavita, "http://comics.site.example", "", "a key")).unwrap().url, "http://comics.site.example");

    // Errors never contain the key, because they are logged.
    *mock.requires_challenge.lock().unwrap() = true;
    let picture = block_on(core.fetch_extension_image("extension://kavita/api/Image/series-cover?seriesId=7".into(), true)).unwrap_err();
    assert!(mock.last_request().url.contains("apiKey=a+key") && !format!("{picture:?}").contains("key"), "{picture:?}");
}

#[test]
fn untested_urls_never_receive_the_saved_login() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let core = &core;
    block_on(core.connect_server(entry(ServerKind::Kavita, LOCAL_URL, "", "a key"), None)).unwrap();
    // A server of another person, which rejects the typed key.
    let other = "https://other.example";
    let trying = |away: &str| block_on(core.connect_server(ServerInput { remote_url: away.into(), ..entry(ServerKind::Kavita, other, "", "wrong") }, Some("kavita".into())));
    let went_there = || mock.requests.lock().unwrap().iter().any(|r| r.url.starts_with(other) && r.headers.get("x-api-key").is_some_and(|k| k == "a key"));
    // Both with a server that rejects the key and with a site that returns 200 for every url.
    for (away, fails) in [("", None), ("", Some((other, 200))), (LOCAL_URL, None), (LOCAL_URL, Some((other, 200)))] {
        *mock.fixed_response.lock().unwrap() = fails;
        assert!(trying(away).is_err());
        assert!(block_on(core.search_source(SourceBackend::MediaServer, "kavita".into(), String::new(), 1)).is_ok());
        assert!(mock.last_request().url.starts_with(LOCAL_URL) && !went_there());
    }
    assert_eq!(core.server("kavita".into()).unwrap().url, LOCAL_URL);
}

#[test]
fn servers_behind_a_proxy_login_connect() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let address = "192.168.1.10:4567";
    let connect = |user: &str, password: &str, id: Option<&str>| block_on(core.connect_server(entry(ServerKind::Suwayomi, address, user, password), id.map(str::to_owned)));
    let sources = || {
        core.on_network_changed();
        block_on(core.reading_sources(SourceBackend::Server))
    };
    // The server was connected before the proxy was added, or with an older version of the app.
    connect("me", "secret", None).unwrap();
    *mock.proxy_realm.lock().unwrap() = Some(r#"Basic realm="House""#);
    assert!(sources().is_err());
    assert!(describe_error(connect("me", "", Some("suwayomi")).unwrap_err()).text.contains("password again"));
    assert_eq!(connect("", "", None).unwrap_err().to_string(), "The server wants a username and password");
    assert!(connect("me", "wrong", None).is_err() && sources().is_err());
    connect("me", "secret", None).unwrap();
    assert!(sources().is_ok());
    connect("me", "", Some("suwayomi")).unwrap();
    assert!(sources().is_ok());
    // In another network, another proxy asks for the login.
    *mock.proxy_realm.lock().unwrap() = Some(r#"Basic realm="Router""#);
    mock.requests.lock().unwrap().clear();
    assert!(sources().is_err() && mock.requests.lock().unwrap().iter().all(|r| !r.headers.contains_key("authorization")));
}

#[test]
fn remote_url_is_used_when_the_first_url_fails() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let near = "https://near.example";
    block_on(core.connect_server(ServerInput { remote_url: REMOTE_URL.into(), ..entry(ServerKind::Kavita, near, "", "a key") }, None)).unwrap();
    let list = || block_on(core.search_source(SourceBackend::MediaServer, "kavita".into(), String::new(), 1));
    assert!(list().is_ok() && mock.last_request().url.starts_with(near));
    for status in [404, 502] {
        *mock.fixed_response.lock().unwrap() = Some((near, status));
        // The first failure clears the cached url.
        let _ = list();
        assert!(list().is_ok() && mock.last_request().url.starts_with(REMOTE_URL), "{status}");
        *mock.fixed_response.lock().unwrap() = None;
        core.on_network_changed();
    }
    // Another site at the url redirects.
    *mock.fixed_response.lock().unwrap() = Some((near, 302));
    assert!(list().is_ok() && mock.last_request().url.starts_with(REMOTE_URL));
}

#[test]
fn suwayomi_tokens_are_renewed() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    *mock.token.lock().unwrap() = "one";
    let address = "192.168.1.10:4567";
    assert!(block_on(core.connect_server(entry(ServerKind::Suwayomi, address, "me", "wrong"), None)).is_err());
    block_on(core.connect_server(entry(ServerKind::Suwayomi, address, "me", "secret"), None)).unwrap();
    let icon = block_on(core.reading_sources(SourceBackend::Server)).unwrap().remove(0).icon.unwrap();
    // The token expires.
    *mock.token.lock().unwrap() = "two";
    assert!(block_on(core.fetch_extension_image(icon.clone(), true)).is_ok());
    *mock.token.lock().unwrap() = "three";
    assert!(block_on(core.reading_sources(SourceBackend::Server)).is_ok());
    assert!(block_on(core.fetch_extension_image(icon, true)).is_ok());
    // Repositories can be added from any link, as on the device.
    let add = |url: &str| block_on(core.add_extension_repository(SourceBackend::Server, url.into()));
    add("github.com/some/sources").unwrap();
    assert!(describe_error(add("https://site.example").unwrap_err()).text.contains("Not an index"));
}

#[test]
fn servers_of_old_versions_are_migrated() {
    let dir = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(dir.path().join("vendetta.db")).unwrap();
    let before = store::MIGRATIONS.iter().position(|m| m.contains("'komga-server'")).unwrap();
    store::MIGRATIONS[..before].iter().for_each(|m| db.execute_batch(m).unwrap());
    db.pragma_update(None, "user_version", before as i64).unwrap();
    db.execute("INSERT INTO settings VALUES ('komga-server', ?1), ('source-server', ?2)", [r#"{"url":"http://192.168.1.10:25600","user":"me"}"#, r#"{"url":"http://192.168.1.10:4567","user":null}"#]).unwrap();
    let cover = |port: u32| format!("http://192.168.1.10:{port}/api/v1/series/a/thumbnail");
    let link = |place: &str, port: u32| json!({ "place": place, "source": "komga", "source_name": "Komga", "manga": "a", "title": "A", "cover": cover(port), "detail": null }).to_string();
    db.execute("INSERT INTO links VALUES ('t', '1', 'komga', 'a', ?1, 0), ('t', '2', '9', 'a', ?2, 0), ('t', '3', '8', 'a', ?3, 0)", [link("komga", 25600), link("server", 4567), link("device", 80)]).unwrap();
    drop(db);
    let (core, mock) = open(&dir);
    let servers = core.servers().unwrap();
    assert_eq!(servers.iter().map(|s| (s.id.as_str(), s.kind, s.user_name.as_deref())).collect::<Vec<_>>(), [("komga", ServerKind::Komga, Some("me")), ("suwayomi", ServerKind::Suwayomi, None)]);
    let of = |series: &str| core.source_links("t".into(), series.into()).unwrap().remove(0);
    assert_eq!((of("1").backend, of("1").cover.unwrap()), (SourceBackend::MediaServer, "extension://komga/api/v1/series/a/thumbnail".into()));
    assert_eq!((of("2").cover.unwrap(), of("3").cover.unwrap()), ("extension://suwayomi/api/v1/series/a/thumbnail".into(), cover(80)));

    // Links in an older backup have the old names.
    let old: SourceLink = serde_json::from_str(&link("server", 4567)).unwrap();
    core.store.add_source_link("t", "4", &old).unwrap();
    block_on(core.connect_server(entry(ServerKind::Suwayomi, "192.168.1.10:4567", "", ""), None)).unwrap();
    assert_eq!(of("4").cover, of("2").cover);
    assert!(mock.requests.lock().unwrap().iter().all(|r| r.url.contains(":4567")));
}
