//! Extensions on this device, with a mock web server and a mock extension runtime.

use std::sync::Mutex;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::*;
use crate::all_sources::BUILT_IN;

pub(super) const REPOSITORY_URL: &str = "https://repo.example/index.pb";
pub(super) const PACKAGE: &str = "org.example.one";

/// Device conditions that allow all jobs to run.
pub(super) const IDEAL_CONDITIONS: DeviceConditions = DeviceConditions { is_offline: false, is_metered: false, is_hot: false, is_charging: true, free_bytes: None, is_reading: false };
pub(super) fn run_all_jobs(core: &Vendetta) {
    block_on(async { while core.run_pending_work(IDEAL_CONDITIONS).await.unwrap().has_more_work {} });
}

#[derive(Default)]
pub(super) struct MockHost {
    files: Mutex<HashMap<String, Vec<u8>>>,
    requests: Mutex<Vec<Value>>,
    /// The urls that were asked for.
    fetched: Mutex<Vec<String>>,
    /// The number of pages that still fail.
    failing_pages: Mutex<usize>,
    is_offline: Mutex<bool>,
    /// The number of the latest chapter. The default is 2.
    latest_chapter: Mutex<Option<f64>>,
    /// Whether chapter lists are empty, as from an outdated extension.
    has_empty_lists: Mutex<bool>,
    /// The current cover url.
    cover: Mutex<Option<String>>,
    pub(super) log_lines: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl Platform for MockHost {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        let body = self.files.lock().unwrap().get(&r.url).cloned();
        self.fetched.lock().unwrap().push(r.url);
        Ok(HttpResponse { status: if body.is_some() { 200 } else { 404 }, headers: HashMap::new(), body: body.unwrap_or_default() })
    }
    async fn authorize(&self, _: String, _: String) -> Result<String> {
        Err(CoreError::Cancelled)
    }
    fn secret(&self, _: String) -> Option<String> {
        None
    }
    fn set_secret(&self, _: String, _: Option<String>) -> Result<()> {
        Ok(())
    }
    fn log(&self, _: LogLevel, _: LogArea, line: String) {
        self.log_lines.lock().unwrap().push(line);
    }
}

#[async_trait::async_trait]
impl ExtensionRuntime for MockHost {
    async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
        let request: Value = serde_json::from_str(&request).unwrap();
        self.requests.lock().unwrap().push(request.clone());
        if *self.is_offline.lock().unwrap() && !matches!(request["do"].as_str(), Some("inspect" | "sources")) {
            return Err(CoreError::Network { reason: "offline".into(), is_offline: true });
        }
        let answer = match request["do"].as_str().unwrap() {
            "inspect" => {
                // The file contains the key instead of a real signature.
                let file = fs::read_to_string(request["jar"].as_str().unwrap()).unwrap();
                if file != request["key"].as_str().unwrap() {
                    return Err(CoreError::plugin("not signed"));
                }
                json!({ "package": PACKAGE, "class": "a.B" })
            }
            "sources" => json!([{ "id": "7", "name": "One", "language": "en", "settings": true }]),
            "filters" => json!([{ "type": "Group", "name": "Genres", "filters": [{ "type": "TriState", "name": "Drama" }] }]),
            "details" if request["manga"]["url"] == "/about" => json!({ "manga": { "url": "/about", "title": "" }, "status": 0 }),
            "details" => json!({ "manga": { "url": "/m/1", "title": "A", "cover": *self.cover.lock().unwrap() }, "author": "X, Y", "artist": "x", "description": "Text", "genres": ["Drama", "Odd"], "status": 1, "site": "https://x/m/1" }),
            "popular" | "latest" => json!({ "more": true, "items": [{ "url": "/m/1", "title": "A", "cover": null }, { "url": "/m/2", "title": "B", "cover": null }] }),
            "search" if request["query"].as_str().is_some_and(|q| q.contains("://") && !q.contains("/find/")) => json!({ "more": false, "items": [] }),
            "search" => json!({ "more": false, "items": [{ "url": "/m/1", "title": "A", "cover": "https://x/ä b?c=d&e", "memo": { "k": 1 } }] }),
            "chapters" if *self.has_empty_lists.lock().unwrap() => json!([]),
            "chapters" => json!([{ "url": "/c/2", "name": "Vol.1 Ch.2", "number": -1.0, "known": self.latest_chapter.lock().unwrap().unwrap_or(2.0), "group": null, "date": 5000 }]),
            "pages" => json!([{ "index": 0, "url": "", "image": "https://x/1.jpg?a=b&c" }]),
            "page" => {
                let mut left = self.failing_pages.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return Ok(b"<html>".to_vec());
                }
                return Ok(b"a picture".to_vec());
            }
            "site" => json!("https://x/c/2"),
            _ => Value::Null,
        };
        Ok(answer.to_string().into_bytes())
    }
}

fn text(tag: u32, value: &str) -> Vec<u8> {
    bytes(tag, value.as_bytes())
}
fn bytes(tag: u32, value: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    prost::encoding::bytes::encode(tag, &value.to_vec(), &mut out);
    out
}
fn number(tag: u32, value: u64) -> Vec<u8> {
    let mut out = vec![];
    prost::encoding::uint64::encode(tag, &value, &mut out);
    out
}
fn index(key: &str, code: u64) -> Vec<u8> {
    index_with_warning(key, code, 0)
}
/// The warning 3 is for sources with only mature content.
fn index_with_warning(key: &str, code: u64, warning: u64) -> Vec<u8> {
    index_of(PACKAGE, key, code, warning)
}
fn index_of(package: &str, key: &str, code: u64, warning: u64) -> Vec<u8> {
    let files = [text(2, "https://x/i.png"), text(501, &format!("https://files.example/{code}.jar"))].concat();
    let source = [number(1, 7), text(2, "One"), text(3, "en"), text(4, "https://some-scans.example")].concat();
    let offer = [text(1, "One"), text(2, package), bytes(3, &files), text(4, "1.6"), number(5, code), text(6, &format!("1.6.{code}")), number(7, warning), bytes(8, &source)];
    [text(1, "Repo"), text(3, key), bytes(101, &bytes(1, &offer.concat()))].concat()
}

fn open(host: &Arc<MockHost>) -> (Arc<Vendetta>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    (Vendetta::new(host.clone(), config, Some(host.clone())).unwrap(), dir)
}

pub(super) fn publish_extension(host: &MockHost, key: &str, code: u64) {
    let mut files = host.files.lock().unwrap();
    files.insert(REPOSITORY_URL.into(), index(key, code));
    files.insert(format!("https://files.example/{code}.jar"), key.as_bytes().to_vec());
}

#[test]
fn any_link_to_a_repository_will_do() {
    let host = Arc::new(MockHost::default());
    let raw = "https://raw.githubusercontent.com/someone/list";
    let known = ["https://repo.example/list/index.pb".to_owned(), format!("{raw}/repo/index.pb")];
    host.files.lock().unwrap().extend(known.iter().map(|url| (url.clone(), index(&"a".repeat(64), 1))));
    let add = |link: &str| {
        let (core, _dir) = open(&host);
        block_on(core.add_extension_repository(SourceBackend::Device, link.into())).map(|()| block_on(core.extension_repositories(SourceBackend::Device)).unwrap().remove(0).url)
    };
    for link in ["https://repo.example/list/", "repo.example/list", "https://repo.example/list/index.min.json", "app://add-repo?url=https%3A%2F%2Frepo.example%2Flist%2Findex.pb"] {
        assert_eq!(add(link).unwrap(), known[0], "{link}");
    }
    for link in ["https://github.com/someone/list", "https://github.com/someone/list/tree/repo", "https://github.com/someone/list/blob/repo/index.min.json", "https://github.com/someone/list.git"] {
        assert_eq!(add(link).unwrap(), known[1], "{link}");
    }
    let error = |link: &str| add(link).unwrap_err().to_string();
    assert!(error("https://repo.example/other").contains("isn't a source repository"));
    assert!(error("https://repo.example/other/repo.json").contains("older"));
}

#[test]
fn import_offers_missing_sources() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, _dir) = open(&host);
    publish_extension(&host, &key, 1);
    let file = core.open_import(crate::backup::other_apps::tests::mihon_file()).unwrap();
    let item = SeriesItem { id: "x".into(), title: "One".into(), ..Default::default() };
    let picks = vec![ImportPick { index: 0, item }];
    let import = || core.finish_import("test".into(), file.clone(), picks.clone()).unwrap();
    let report = import();
    assert_eq!((report.missing_sources, report.available_extensions.len()), (vec!["Some Scans".to_owned()], 0), "no repository is known");
    block_on(core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into())).unwrap();
    let report = import();
    assert_eq!(report.available_extensions, [PACKAGE]);
    block_on(core.install_extensions(report.available_extensions)).unwrap();
    assert!(import().missing_sources.is_empty());
}

#[test]
fn backups_say_where_their_sources_come_from() {
    let host = Arc::new(MockHost::default());
    publish_extension(&host, &"a".repeat(64), 1);
    let ((source, _dir), (target, _other_dir)) = (open(&host), open(&host));
    block_on(source.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into())).unwrap();
    let file = source.create_backup().unwrap();
    let note = |core: &Vendetta| core.describe_backup(file.clone()).unwrap().note;
    assert!(note(&target).contains(REPOSITORY_URL), "{}", note(&target));
    assert!(!note(&source).contains(REPOSITORY_URL), "it is known here already");
}

#[test]
fn extensions_are_installed_updated_and_removed() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    block_on(async {
        // Users often have the url of the older index format.
        core.add_extension_repository(place, "https://repo.example/index.min.json".into()).await.unwrap();
        let list = core.extensions(place, false).await.unwrap();
        assert!(list.len() == 1 && !list[0].is_installed && list[0].language == "en");

        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        assert_eq!(core.reading_sources(place).await.unwrap()[0].id, "7");

        publish_extension(&host, &key, 2);
        assert!(core.extensions(place, true).await.unwrap()[0].has_update);
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Update).await.unwrap();
        let list = core.extensions(place, false).await.unwrap();
        assert!(list[0].version == "1.6.2" && !list[0].has_update);
        let files = || fs::read_dir(dir.path().join("extensions")).unwrap().count();
        assert_eq!(files(), 1);

        core.remove_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        assert!(core.extensions(place, false).await.unwrap()[0].is_obsolete);
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Uninstall).await.unwrap();
        assert!(core.reading_sources(place).await.unwrap().is_empty());
        assert_eq!(files(), 0);
    });
}

#[test]
fn a_failing_repository_leaves_the_others() {
    const DEAD_URL: &str = "https://dead.example/index.pb";
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, _dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    host.files.lock().unwrap().insert(DEAD_URL.into(), index_of("org.example.other", &"b".repeat(64), 1, 0));
    block_on(async {
        for url in [DEAD_URL, REPOSITORY_URL] {
            core.add_extension_repository(place, url.into()).await.unwrap();
        }
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        host.files.lock().unwrap().remove(DEAD_URL);
        publish_extension(&host, &key, 2);
        core.store.db().execute("UPDATE extension_repositories SET checked_at = 0", []).unwrap();
        let fetched = || std::mem::take(&mut *host.fetched.lock().unwrap());
        fetched();
        assert_eq!(core.check_source_updates().await.unwrap(), 1);
        assert_eq!(fetched(), [DEAD_URL, REPOSITORY_URL]);
        assert_eq!(core.check_source_updates().await.unwrap(), 1);
        assert_eq!(fetched(), [DEAD_URL], "the others are up to date");

        core.set_app_options(AppOptions { updates_extensions_automatically: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(core.check_source_updates().await.unwrap(), 0);
        assert_eq!(core.extensions(place, false).await.unwrap().iter().find(|e| e.is_installed).unwrap().version, "1.6.2");
    });
}

const OTHER_REPOSITORY_URL: &str = "https://other.example/index.pb";
/// Another repository that offers the same package with a higher number and its own signature.
fn publish_impostor(host: &MockHost, key: &str) {
    let mut files = host.files.lock().unwrap();
    files.insert(OTHER_REPOSITORY_URL.into(), index(key, 9));
    files.insert("https://files.example/9.jar".into(), key.as_bytes().to_vec());
}

#[test]
fn a_repository_cannot_replace_the_sources_of_others() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, _dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    publish_impostor(&host, &"b".repeat(64));
    let installed = || block_on(core.extensions(place, false)).unwrap().into_iter().find(|e| e.is_installed).unwrap();
    let change = |change| block_on(core.change_extension(place, PACKAGE.into(), change));
    let add = |url: &str| block_on(core.add_extension_repository(place, url.into())).unwrap();
    add(REPOSITORY_URL);
    change(ExtensionChange::Install).unwrap();
    // As an older version has stored it. The file tells who signed it.
    core.store.db().execute("UPDATE extensions SET extension = json_remove(extension, '$.origin')", []).unwrap();
    block_on(core.remove_extension_repository(place, REPOSITORY_URL.into())).unwrap();
    add(OTHER_REPOSITORY_URL);
    for _ in 0..2 {
        assert!(!installed().has_update && installed().is_obsolete);
        assert!(change(ExtensionChange::Update).is_err());
        // Now it's known where the source comes from, but the other repository is still the first one.
        add(REPOSITORY_URL);
        assert!(!installed().has_update && !installed().is_obsolete);
        block_on(core.remove_extension_repository(place, REPOSITORY_URL.into())).unwrap();
    }
    add(REPOSITORY_URL);
    publish_extension(&host, &key, 2);
    block_on(core.extensions(place, true)).unwrap();
    assert!(installed().has_update);
    change(ExtensionChange::Update).unwrap();
    assert_eq!(installed().version, "1.6.2");

    // A person who adds the same repository again accepts its new key.
    block_on(core.remove_extension_repository(place, REPOSITORY_URL.into())).unwrap();
    publish_extension(&host, &"c".repeat(64), 3);
    add(REPOSITORY_URL);
    change(ExtensionChange::Update).unwrap();
    assert_eq!(installed().version, "1.6.3");
}

#[test]
fn restoring_uses_the_repository_of_each_source() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    publish_impostor(&host, &"b".repeat(64));
    let open_with = |url: &str| {
        let (core, dir) = open(&host);
        block_on(core.add_extension_repository(place, url.into())).unwrap();
        (core, dir)
    };
    let (source, _dir) = open_with(REPOSITORY_URL);
    block_on(source.change_extension(place, PACKAGE.into(), ExtensionChange::Install)).unwrap();
    let restore = |url: &str| {
        let (target, _dir) = open_with(url);
        let failed = block_on(target.restore_backup(source.create_backup().unwrap(), None)).unwrap();
        (failed, block_on(target.extensions(place, false)).unwrap().into_iter().find(|e| e.is_installed).map(|e| e.version))
    };
    assert_eq!(restore(OTHER_REPOSITORY_URL), (vec![], Some("1.6.1".into())));

    source.store.db().execute("UPDATE extensions SET extension = json_remove(extension, '$.origin')", []).unwrap();
    assert_eq!(restore(REPOSITORY_URL), (vec![], Some("1.6.1".into())), "only one repository offers it");
    let (failed, version) = restore(OTHER_REPOSITORY_URL);
    assert!(failed.len() == 1 && failed[0].contains("Several repositories") && version.is_none(), "{failed:?}");
}

#[test]
fn changed_signing_keys_are_rejected() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    block_on(async {
        core.add_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        host.files.lock().unwrap().insert("https://files.example/1.jar".into(), b"forged".to_vec());
        assert!(core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.is_err());
        assert!(!host.requests.lock().unwrap().iter().any(|r| r["do"] == "sources"), "nothing may run");
        assert_eq!(fs::read_dir(dir.path().join("extensions")).unwrap().count(), 0);

        publish_extension(&host, &"b".repeat(64), 2);
        assert!(core.extensions(place, true).await.is_err());
        assert_eq!(core.extensions(place, false).await.unwrap()[0].version, "1.6.1");
    });
}

#[test]
fn source_details_are_returned_unchanged() {
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    let (core, _dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    block_on(async {
        core.add_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        let manga = core.search_source(place, "7".into(), "a".into(), 1).await.unwrap().items.remove(0);
        core.fetch_extension_image(manga.cover.clone().unwrap(), true).await.unwrap();
        let link = SourceLink {
            backend: place,
            source: "7".into(),
            source_name: "One".into(),
            manga: manga.id,
            title: manga.title,
            cover: manga.cover,
            detail: manga.detail,
        };
        core.link_source("t".into(), "s".into(), link.clone()).unwrap();
        assert_eq!(core.source_links("t".into(), "s".into()).unwrap(), std::slice::from_ref(&link));
        let chapter = core.fetch_source_chapters(link.clone(), false).await.unwrap().remove(0);
        assert_eq!((chapter.number.as_deref(), chapter.volume.as_deref(), chapter.released_at), (Some("2"), Some("1"), Some(5)));
        let page = core.fetch_chapter_pages(link.clone(), chapter.clone()).await.unwrap().remove(0);
        // The website button of the reader opens the source, not the tracker.
        let read: Chapter = serde_json::from_value(json!({ "id": "c", "name": "Chapter 2", "number": "2", "uploads": [{ "id": "u", "url": "https://tracker/c" }] })).unwrap();
        let site = |link, found| core.chapter_website(read.clone(), link, found);
        assert_eq!(site(Some(link.clone()), Some(chapter.clone())).await.as_deref(), Some("https://x/c/2"));
        assert_eq!(site(None, None).await.as_deref(), Some("https://tracker/c"));
        assert_eq!(site(Some(SourceLink { source: "gone".into(), ..link }), Some(chapter)).await.as_deref(), Some("https://tracker/c"));
        core.fetch_extension_image(page, true).await.unwrap();
    });
    let asked = host.requests.lock().unwrap();
    let last = |what: &str| asked.iter().rfind(|r| r["do"] == what).unwrap();
    assert_eq!(last("cover")["url"], "https://x/ä b?c=d&e");
    assert_eq!(last("chapters")["manga"], json!({ "url": "/m/1", "title": "A", "memo": { "k": 1 } }));
    assert_eq!(last("pages")["chapter"]["number"], -1.0);
    assert_eq!(last("page")["page"], json!({ "index": 0, "url": "", "image": "https://x/1.jpg?a=b&c" }));
}

#[test]
fn series_migrate_to_another_source() {
    let (key, host, t) = ("a".repeat(64), Arc::new(MockHost::default()), || "t".to_owned());
    let (core, _dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    let old = |title: &str| SourceLink { backend: place, source: "gone".into(), source_name: "Gone".into(), manga: title.into(), title: title.into(), cover: None, detail: None };
    let item = |id: &str, title: &str| serde_json::from_value(json!({ "id": id, "title": title, "otherTitles": ["Ä"], "chapter": "2" })).unwrap();
    let read = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() });
    block_on(async {
        core.add_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        for (id, title, chapter) in [("1", "a!", "2"), ("2", "A", "5"), ("3", "Other", "1")] {
            core.set_tracking(t(), item(id, title), read(chapter)).unwrap();
            core.link_source(t(), id.into(), old("Old title")).unwrap();
        }
        let used = core.sources_in_use(t(), vec![]).unwrap();
        assert_eq!((used.len(), used[0].series_count, used[0].is_installed), (1, 3, false));
        let series = core.series_on_source(t(), place, "gone".into(), vec![]).unwrap();
        assert_eq!(series.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["A", "a!", "Other"]);
        let among = |ids: &[&str]| core.series_on_source(t(), place, "gone".into(), ids.iter().map(|id| id.to_string()).collect()).unwrap().len();
        assert_eq!((among(&["1", "3"]), among(&["other"])), (2, 0));

        let one = core.reading_sources(place).await.unwrap().remove(0);
        for (to, latest) in [(Some(one), Some("2")), (None, None)] {
            let mut found = vec![];
            for id in ["1", "2", "3"] {
                found.push(core.match_for_migration(t(), id.into(), used[0].clone(), to.clone()).await.unwrap());
            }
            assert_eq!(found.iter().map(|m| (m.is_certain, m.latest_chapter.as_deref())).collect::<Vec<_>>(), [(true, Some("2")), (false, latest), (false, None)]);
            assert!(found.iter().all(|m| m.candidates.len() == 1 && m.candidates[0].source_name == "One"), "there is always something to choose from");
        }
        let left = LinkedSource { source: "7".into(), ..used[0].clone() };
        assert_eq!(core.search_for_migration("a".into(), left, None).await, Ok(vec![]), "not where the series are now");
    });
    let new = SourceLink { source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), ..old("A") };
    let go = |id: &str, keeps| core.migrate_series(t(), place, "gone".into(), vec![SeriesMigration { series: id.into(), link: new.clone() }], keeps).unwrap();
    go("1", true);
    let step = go("2", false);
    let names = |id: &str| core.source_links(t(), id.into()).unwrap().into_iter().map(|l| l.source).collect::<Vec<_>>();
    assert_eq!((names("1"), names("2")), (vec!["7".to_owned(), "gone".to_owned()], vec!["7".to_owned()]));
    assert_eq!(step.label(), "Moved 1 series");
    core.undo(step).unwrap();
    assert_eq!((names("1").len(), names("2")), (2, vec!["gone".to_owned()]), "only that one goes back");
}

#[test]
fn downloads_run_fail_and_are_cleaned_up() {
    let (key, host, t) = ("a".repeat(64), Arc::new(MockHost::default()), || "t".to_owned());
    let (core, dir) = open(&host);
    let place = SourceBackend::Device;
    publish_extension(&host, &key, 1);
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let chapter = |n: &str| Chapter {
        id: format!("c{n}"), number: Some(n.into()), name: format!("Chapter {n}"), ..Default::default()
    };
    let folders = || fs::read_dir(dir.path().join("downloads")).map_or(0, Iterator::count);
    let states = || core.downloads().unwrap().into_iter().map(|d| (d.chapter, d.state, d.downloaded_page_count, d.page_count)).collect::<Vec<_>>();
    let run = || run_all_jobs(&core);
    let failure = |i: usize| match states().swap_remove(i).1 {
        DownloadState::Failed { reason: why } => why.summary,
        other => format!("{other:?}"),
    };
    block_on(async {
        core.add_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
    });
    core.download_chapters(t(), item.clone(), vec![chapter("2"), chapter("3"), chapter("2")]).unwrap();
    run();
    assert_eq!(failure(0), "No source is linked");
    let link = SourceLink { backend: place, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source(t(), "s".into(), link).unwrap();
    *host.failing_pages.lock().unwrap() = 3;
    run();
    assert_eq!(failure(0), "The source sent something that isn't a picture", "it was asked three times");
    core.retry_downloads().unwrap();
    *host.failing_pages.lock().unwrap() = 2;
    run();
    let all = states();
    assert_eq!((all.len(), &all[0]), (2, &("c2".into(), DownloadState::Completed, 1, 1)));
    assert!(matches!(all[1].1, DownloadState::Failed { .. }), "the source has no chapter 3");
    let here = core.downloaded_chapter(t(), "s".into(), "c2".into()).unwrap().unwrap();
    assert_eq!((fs::read(&here.files[0]).unwrap(), here.source.id.as_str()), (b"a picture".to_vec(), "/c/2"));
    assert_eq!(core.downloaded_chapter(t(), "s".into(), "c3".into()).unwrap(), None);

    let reading = ChapterProgress { chapter: "c2".into(), name: "2".into(), page: 0, page_offset: 0.0, page_count: 1, is_finished: true, read_at: 0 };
    core.record_reading(t(), item.clone(), reading, 1).unwrap();
    core.clean_up_after_reading(t(), "s".into()).unwrap();
    assert_eq!(states().len(), 2, "only when asked to");
    core.set_app_options(AppOptions { after_reading: crate::AfterReading::Remove, download_ahead_count: 1, ..core.app_options().unwrap() }).unwrap();
    core.clean_up_after_reading(t(), "s".into()).unwrap();
    assert_eq!((states().len(), folders()), (1, 0));
    core.download_chapters(t(), item.clone(), vec![chapter("2")]).unwrap();
    run();
    assert_eq!(core.finished_downloads().unwrap(), Some(crate::RemovableDownloads { chapter_count: 1, size: 9 }));

    let not_in_library = || core.downloads_not_in_library().unwrap().map_or(0, |d| d.chapter_count);
    let track = |tracker: &str, item: &SeriesItem, is_reading: bool| {
        let tracking = is_reading.then(|| crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() });
        core.set_tracking(tracker.into(), item.clone(), tracking).unwrap();
    };
    let other = SeriesItem { id: "other".into(), title: "B".into(), ..Default::default() };
    assert_eq!(not_in_library(), 0, "without a library, as after signing out");
    track("t", &item, true);
    track("t", &other, true);
    assert_eq!(not_in_library(), 0);
    track("t", &item, false);
    assert_eq!(not_in_library(), 1);
    let same = SeriesItem { id: "same".into(), title: "A".into(), ..Default::default() };
    core.store.link_series(("t", &item), (crate::all_sources::BUILT_IN, &same)).unwrap();
    track(crate::all_sources::BUILT_IN, &same, true);
    assert_eq!(not_in_library(), 0, "in the library of another tracker");
    track(crate::all_sources::BUILT_IN, &same, false);
    core.remove_downloads_not_in_library().unwrap();
    assert_eq!((states().len(), folders(), not_in_library()), (1, 0, 0));

    core.download_chapters(t(), item.clone(), vec![chapter("2")]).unwrap();
    run();
    core.remove_finished_downloads().unwrap();
    assert_eq!((states().len(), folders(), core.finished_downloads().unwrap()), (1, 0, None));
    core.download_ahead(t(), item.clone(), vec![chapter("5"), chapter("4"), chapter("3"), chapter("2")], "c3".into()).unwrap();
    assert_eq!(states().into_iter().map(|s| s.0).collect::<Vec<_>>(), ["c3", "c4"]);
    core.remove_downloads(None, None, vec![]).unwrap();
    assert!(states().is_empty());

    let list = |n: std::ops::RangeInclusive<u32>| n.rev().map(|n| { let mut c = chapter(&n.to_string()); c.uploads.push(serde_json::from_value(json!({ "id": n.to_string() })).unwrap()); c }).collect::<Vec<_>>();
    let batches = |chapters| core.download_batches(t(), "s".into(), chapters).unwrap().into_iter().map(|b| (b.label, b.chapters.len())).collect::<Vec<_>>();
    let label = |l: &str, n| (l.to_owned(), n);
    core.download_ahead(t(), item.clone(), list(1..=4), "c1".into()).unwrap();
    assert_eq!(states().into_iter().map(|s| s.0).collect::<Vec<_>>(), ["c3"], "c2 was read");
    core.download_ahead(t(), item, list(1..=4), "c2".into()).unwrap();
    core.remove_downloads(None, None, vec![]).unwrap();
    assert_eq!(batches(list(1..=8)), [label("Next Chapter", 1), label("Next 5", 5), label("All 7 Unread", 7), label("All 8", 8)]);
    assert_eq!(core.download_batches(t(), "s".into(), list(1..=8)).unwrap()[0].chapters, ["c1"]);
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    core.download_chapters(t(), item, list(1..=3)).unwrap();
    assert_eq!(batches(list(1..=3)), []);
    core.set_downloads_paused(true).unwrap();
    run_all_jobs(&core);
    assert!(states().iter().all(|s| s.1 == DownloadState::Queued { reason: None }));
    core.prioritize_download(t(), "s".into(), "c1".into()).unwrap();
    assert_eq!(states()[0].0, "c1");
    core.cancel_downloads().unwrap();
    assert!(states().is_empty() && !core.are_downloads_paused().unwrap());
}

fn with_source(host: &Arc<MockHost>) -> (Arc<Vendetta>, tempfile::TempDir) {
    let (core, dir) = open(host);
    publish_extension(host, &"a".repeat(64), 1);
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
    });
    (core, dir)
}
fn reading(chapter: &str) -> Option<Tracking> {
    Some(serde_json::from_value(json!({ "status": "reading", "chapter": chapter })).unwrap())
}

#[test]
fn installed_but_hidden_sources_are_not_called_missing() {
    let home = |core: &Vendetta| {
        let page = block_on(core.fetch_page(BUILT_IN.into(), PageRef { id: "home".into(), title: None, params: HashMap::new() })).unwrap();
        page.sections.into_iter().rev().take(2).filter_map(|s| match s.component {
            Some(Component::Text(text)) => text.title,
            Some(Component::Buttons(set)) => Some(format!("{:?}", set.buttons.into_iter().map(|b| b.action).collect::<Vec<_>>())),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let search = |core: &Vendetta| {
        let error = block_on(core.search(BUILT_IN.into(), "a".into(), HashMap::new(), None)).unwrap_err();
        let details = describe_error(error.clone());
        (error, details.title, details.suggested_action.unwrap().target)
    };
    let hidden = |reason| CoreError::NoSources { hidden: Some(reason) };
    let title = "All Sources Are Hidden".to_owned();

    let host = Arc::new(MockHost::default());
    let (core, _dir) = open(&host);
    assert_eq!(home(&core), ["[AddTracker, OpenSources]", "Welcome to Vendetta"]);
    assert_eq!(search(&core), (CoreError::NoSources { hidden: None }, "No Sources Yet".into(), RecoveryTarget::Sources));

    let (core, _dir) = with_source(&host);
    assert_eq!(home(&core).len(), 0, "the source is shown");
    let options = core.app_options().unwrap();
    for changed in [AppOptions { hidden_sources: vec!["7".into()], ..options.clone() }, AppOptions { source_languages: vec!["fr".into()], ..options }] {
        core.set_app_options(changed).unwrap();
        assert_eq!(home(&core), ["[OpenSources]", &title]);
        assert_eq!(search(&core), (hidden(HiddenSources::NotSelected), title.clone(), RecoveryTarget::Sources));
    }

    let (core, _dir) = open(&host);
    host.files.lock().unwrap().insert(REPOSITORY_URL.into(), index_with_warning(&"a".repeat(64), 1, 3));
    block_on(core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into())).unwrap();
    block_on(core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install)).unwrap();
    assert_eq!(home(&core), ["[OpenMatureContentSetting]", &title]);
    assert_eq!(search(&core), (hidden(HiddenSources::Mature), title, RecoveryTarget::MatureContentSetting));
    core.set_mature_content(true).unwrap();
    assert_eq!(home(&core).len(), 0);
}

#[test]
fn source_urls_open_their_series() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let at = |address: &str| block_on(core.find_series_by_url(address.into(), None));
    let series = |id: &str| Ok(Some(LinkedSeries { tracker: BUILT_IN.into(), series: id.into() }));
    assert_eq!(at("https://www.some-scans.example/m/1"), series("d:7:/m/1"));
    assert_eq!(at("some-scans.example/m/3?a=b"), series("d:7:/m/3?a=b"));
    // Only the search of the source can resolve this url.
    assert_eq!(at("https://some-scans.example/find/1"), series("d:7:/m/1"));
    assert_eq!(at("https://some-scans.example/about"), Ok(None));
    assert_eq!(block_on(core.fetch_series(BUILT_IN.into(), "d:7:/m/3?a=b".into())).unwrap().info.title, "A");
    host.requests.lock().unwrap().clear();
    assert_eq!(at("https://other.example/m/1"), Ok(None));
    assert!(host.requests.lock().unwrap().is_empty());

    let shared = |text: &str| core.resolve_link(text.into(), None);
    assert_eq!(shared("Look: https://some-scans.example/m/1"), Ok(DeepLink::Search { query: "https://some-scans.example/m/1".into() }));
    assert!(shared("https://other.example/m/1").is_err());
    *host.has_empty_lists.lock().unwrap() = true;
    assert_eq!(at("https://some-scans.example/m/1"), Ok(None));
    *host.is_offline.lock().unwrap() = true;
    assert!(at("https://some-scans.example/m/1").is_err());
}

#[test]
fn built_in_tracker_browses_and_reads_sources() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let t = || BUILT_IN.to_owned();
    block_on(async {
        let home = PageRef { id: "home".into(), title: None, params: HashMap::new() };
        let page = core.fetch_page(t(), home.clone()).await.unwrap();
        let rail = page.sections.last().unwrap().clone();
        let Some(Action::OpenPage { page: own }) = rail.see_all.clone() else { panic!() };
        let content = core.fetch_section(t(), home, rail.id, HashMap::new(), None).await.unwrap();
        assert!(content.cursor.is_none() && matches!(&content.component, Component::Series(SeriesSet { items, .. }) if items.len() == 2));

        let selected = HashMap::from([("list".to_owned(), "latest".to_owned())]);
        let content = core.fetch_section(t(), own.clone(), "list".into(), selected, None).await.unwrap();
        assert_eq!(content.cursor.as_deref(), Some("2"));
        assert_eq!(host.requests.lock().unwrap().last().unwrap()["do"], "latest");

        // Choosing a source adds its filters.
        let chosen = HashMap::from([("source".to_owned(), FilterValue::Select { value: "d:7".into() })]);
        assert_eq!(core.fetch_search_filters(t(), HashMap::new()).await.unwrap().len(), 1);
        assert_eq!(core.fetch_search_filters(t(), chosen).await.unwrap().len(), 2);

        let found = core.search(t(), "a".into(), HashMap::new(), None).await.unwrap().items.remove(0);
        assert_eq!((found.id.as_str(), found.subtitle.as_deref()), ("d:7:/m/1", Some("One")));
        let series = core.fetch_series(t(), found.id.clone()).await.unwrap();
        assert_eq!(series.info.authors, ["X", "Y"]);
        let tags = series.page.sections.iter().find_map(|s| if let Some(Component::Chips(c)) = &s.component { Some(c.groups[0].chips.clone()) } else { None }).unwrap();
        let Some(Action::OpenSearch { query, filters }) = tags[0].action.clone() else { panic!() };
        core.search(t(), query, filters, None).await.unwrap();
        assert_eq!(host.requests.lock().unwrap().last().unwrap()["filters"], json!([{ "path": [0, 0], "state": 1 }]));

        core.set_tracking(t(), found.clone(), reading("1")).unwrap();
        let chapters = core.fetch_chapters(t(), found.id.clone(), "en".into()).await.unwrap();
        assert_eq!((chapters[0].name.as_str(), chapters[0].title.as_ref()), ("Chapter 2", None));
        let entry = core.library(t()).unwrap().remove(0);
        assert_eq!((entry.unread_count, entry.is_pending, entry.tracker_names.len()), (Some(1), false, 1));
        assert_eq!(core.library_rail(t(), LibraryRailKind::NewChapters).unwrap().len(), 1);

        // The chapter opens from the same source without a link.
        let next = core.continue_reading(t(), found.id.clone(), None, false).await.unwrap().unwrap();
        assert_eq!((next.chapter.id.as_str(), next.links.len()), ("c2", 1));
        let link = next.links[0].clone();
        let lookup = core.match_source_chapter(t(), found.id.clone(), link, next.chapter, None).await.unwrap();
        assert_eq!(lookup.result, ChapterMatch::Found { index: 0 });
        assert!(core.fetch_new_chapters(t(), vec![]).await.unwrap().chapters.is_empty(), "seen in the app already");
    });
}

#[test]
fn built_in_library_merges_all_trackers() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let (t, other) = (|| BUILT_IN.to_owned(), "other");
    let item = |id: &str, title: &str| SeriesItem { id: id.into(), title: title.into(), ..Default::default() };
    core.store.save_tracker(other, "1.0.0", "", "", "").unwrap();
    core.set_tracking(other.into(), item("a", "A!"), reading("5")).unwrap();
    core.set_tracking(other.into(), item("c", "C"), reading("1")).unwrap();
    core.set_tracking(t(), item("d:7:/m/1", "A"), reading("2")).unwrap();
    core.set_tracking(t(), item("d:7:/m/2", "B"), reading("2")).unwrap();

    let ids = || core.library(t()).unwrap().into_iter().map(|e| e.item.id).collect::<Vec<_>>();
    assert_eq!(ids(), ["@other/a", "@other/c", "d:7:/m/2"], "A is there once, from where it was read further");
    let several = HashMap::from([("saved".to_owned(), FilterValue::MultiSelect { include: vec!["several".into()], exclude: vec![] })]);
    assert_eq!(core.library_view(t(), LibraryShelf::All, String::new(), several, 0, 0).unwrap().series_ids, ["@other/a"]);
    assert!(core.series_with_sources(t()).unwrap().contains(&"@other/a".to_owned()), "it can be read from the source that has it");
    assert_eq!(core.source_links(t(), "@other/a".into()).unwrap()[0].manga, "/m/1");

    // Changes are saved at the tracker that has the series.
    core.set_tracking(t(), item("@other/a", "A"), reading("6")).unwrap();
    assert_eq!(core.library(other.into()).unwrap()[0].tracking.chapter.as_deref(), Some("6"));

    // The tracker's pages open here too, with ids that contain the tracker.
    let rail = json!({ "type": "coverRail", "items": [{ "id": "z", "title": "Z" }] });
    let page = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [
        { "id": "c", "component": { "type": "chapterList", "series": "a" } }, { "id": "r", "component": rail, "seeAll": { "type": "openSearch", "query": "z" } },
    ] } });
    core.store.cache_page(other, &core.cache_key(other, "series", &("a",)).unwrap(), &page.to_string()).unwrap();
    let page = core.cached_series(t(), "@other/a".into()).unwrap().value;
    let text = serde_json::to_string(&page).unwrap();
    assert!(page.info.id == "@other/a" && text.contains(r#""series":"@other/a""#) && text.contains(r#""id":"@other/z""#));
    let Some(Action::OpenSearch { filters, .. }) = page.page.sections[1].see_all.clone() else { panic!() };
    assert_eq!(core.resolve_search(t(), filters), (other.to_owned(), HashMap::new()));

    // The series stays in its category when the progress of the other tracker is further.
    core.add_category(t(), "Best".into()).unwrap();
    core.set_category_membership(t(), "Best".into(), vec!["@other/a".into()], true).unwrap();
    core.set_tracking(t(), item("d:7:/m/1", "A"), reading("9")).unwrap();
    let best = || core.library_view(t(), LibraryShelf::Category { name: "Best".into() }, String::new(), HashMap::new(), 0, 0).unwrap().series_ids;
    assert_eq!(best(), ["d:7:/m/1"]);
    core.set_category_membership(t(), "Best".into(), best(), false).unwrap();
    assert!(best().is_empty());

    let bookmark = Bookmark { item: item("@other/c", "C"), chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 };
    core.add_bookmark(t(), bookmark).unwrap();
    assert_eq!(core.bookmarks(other.into(), None).unwrap()[0].item.id, "c");
    assert_eq!(core.bookmarks(t(), None).unwrap()[0].item.id, "@other/c");
}

#[test]
fn requeued_download_finishes() {
    #[derive(Default)]
    struct FourPagesRuntime;
    #[async_trait::async_trait]
    impl ExtensionRuntime for FourPagesRuntime {
        async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
                "sources" => json!([{ "id": "7", "name": "One", "language": "en", "settings": true }]),
                "chapters" => json!([{ "url": "/c/2", "name": "Ch.2", "number": 2.0, "known": 2.0, "group": null, "date": 5000 }]),
                "pages" => json!((0..4).map(|i| json!({ "index": i, "url": "", "image": format!("https://x/{i}.jpg") })).collect::<Vec<_>>()),
                "page" => return Ok(b"a picture".to_vec()),
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    publish_extension(&host, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(Arc::new(FourPagesRuntime))).unwrap();
    let place = SourceBackend::Device;
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let ch = Chapter {
        id: "c2".into(), number: Some("2".into()), name: "Chapter 2".into(), ..Default::default()
    };
    block_on(async {
        core.add_extension_repository(place, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(place, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        let link = SourceLink { backend: place, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
        core.link_source("t".into(), "s".into(), link).unwrap();

        core.download_chapters("t".into(), item.clone(), vec![ch.clone()]).unwrap();
        // The first step downloads 3 of 4 pages. The page urls are cached for this folder.
        assert!(core.run_pending_work(IDEAL_CONDITIONS).await.unwrap().has_more_work);
        // The user removes the running download and adds it again.
        core.remove_downloads(Some("t".into()), Some("s".into()), vec!["c2".into()]).unwrap();
        core.download_chapters("t".into(), item, vec![ch]).unwrap();

        let mut steps = 0;
        while core.run_pending_work(IDEAL_CONDITIONS).await.unwrap().has_more_work {
            steps += 1;
            assert!(steps <= 10, "it spun forever with pages={} done={}", core.downloads().unwrap()[0].page_count, core.downloads().unwrap()[0].downloaded_page_count);
        }
        assert_eq!(core.downloads().unwrap()[0].state, DownloadState::Completed);
    });
}

#[test]
fn a_broken_page_does_not_stop_the_download() {
    #[derive(Default)]
    struct BrokenPagesRuntime {
        broken: Mutex<Vec<usize>>,
        requested: Mutex<Vec<usize>>,
    }
    #[async_trait::async_trait]
    impl ExtensionRuntime for BrokenPagesRuntime {
        async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
                "sources" => json!([{ "id": "7", "name": "One", "language": "en", "settings": true }]),
                "chapters" => json!([{ "url": "/c/2", "name": "Ch.2", "number": 2.0, "known": 2.0, "group": null, "date": 5000 }]),
                "pages" => json!((0..12).map(|i| json!({ "index": i, "url": "", "image": format!("https://x/{i}") })).collect::<Vec<_>>()),
                "page" => {
                    let index = request["page"]["image"].as_str().unwrap().trim_start_matches("https://x/").parse().unwrap();
                    self.requested.lock().unwrap().push(index);
                    return Ok(if self.broken.lock().unwrap().contains(&index) { b"<html>".to_vec() } else { b"a picture".to_vec() });
                }
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, host, runtime) = ("a".repeat(64), Arc::new(MockHost::default()), Arc::new(BrokenPagesRuntime::default()));
    publish_extension(&host, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(runtime.clone())).unwrap();
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
    });
    let link = SourceLink { backend: SourceBackend::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source("t".into(), "s".into(), link).unwrap();
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let chapter = Chapter { id: "c2".into(), number: Some("2".into()), name: "Chapter 2".into(), ..Default::default() };
    let requests = |of: usize| std::mem::take(&mut *runtime.requested.lock().unwrap()).into_iter().filter(|i| *i == of).count();
    let download = || core.downloads().unwrap().remove(0);

    *runtime.broken.lock().unwrap() = vec![1, 11];
    core.download_chapters("t".into(), item, vec![chapter.clone()]).unwrap();
    run_all_jobs(&core);
    let DownloadState::Failed { reason } = download().state else { panic!("{:?}", download()) };
    assert_eq!((download().downloaded_page_count, reason.summary.as_str()), (10, "2 pages missing · The source sent something that isn't a picture"));
    assert_eq!(requests(1), 3, "each attempt requests a page once");
    // Without a connection, the others can be read.
    *host.is_offline.lock().unwrap() = true;
    let part = core.partially_downloaded_chapter("t", "s", "c2").unwrap().unwrap();
    assert_eq!(part.files.iter().map(|f| fs::exists(f).unwrap()).collect::<Vec<_>>(), (0..12).map(|i| i != 1 && i != 11).collect::<Vec<_>>());
    *host.is_offline.lock().unwrap() = false;
    runtime.broken.lock().unwrap().clear();
    core.retry_downloads().unwrap();
    run_all_jobs(&core);
    assert_eq!(download().state, DownloadState::Completed);
    assert_eq!(*runtime.requested.lock().unwrap(), [1, 11], "only the missing pages are downloaded again");
    // If all pages fail, it stops early.
    core.remove_downloads(None, None, vec![]).unwrap();
    runtime.requested.lock().unwrap().clear();
    *runtime.broken.lock().unwrap() = (0..12).collect();
    core.download_chapters("t".into(), serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap(), vec![chapter]).unwrap();
    run_all_jobs(&core);
    assert!(runtime.requested.lock().unwrap().iter().all(|i| *i < 6), "{:?}", runtime.requested.lock().unwrap());
}

#[test]
fn removing_downloads_keeps_other_trackers() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = open(&host);
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let ch = Chapter {
        id: "c1".into(), number: Some("1".into()), name: "Chapter 1".into(), ..Default::default()
    };
    core.download_chapters("t1".into(), item.clone(), vec![ch.clone()]).unwrap();
    core.download_chapters("t2".into(), item, vec![ch]).unwrap();
    core.remove_downloads(Some("t1".into()), None, vec![]).unwrap();
    let remaining: Vec<_> = core.downloads().unwrap().into_iter().map(|d| d.tracker).collect();
    assert_eq!(remaining, ["t2"]);
}

#[test]
fn source_chapters_replace_missing_tracker_lists() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let page: SeriesPage = serde_json::from_value(json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [
        { "id": "stats", "component": { "type": "statStrip", "stats": [] } }, { "id": "text", "component": { "type": "expandableText", "text": "B" } },
    ] } })).unwrap();
    let tabs = |p: &SeriesPage| p.page.tabs.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    let before = core.with_chapters_tab(("t", "a"), "t", page.clone()).unwrap();
    assert_eq!(tabs(&before), ["About", "Chapters"]);
    assert_eq!(before.page.sections.iter().map(|s| s.tab.as_deref()).collect::<Vec<_>>(), [None, Some("about"), Some("source.chapters")]);
    assert!(matches!(before.page.sections[2].component, Some(Component::Text(_))));

    let link = SourceLink { backend: SourceBackend::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source("t".into(), "a".into(), link).unwrap();
    let after = core.with_chapters_tab(("t", "a"), "t", page).unwrap();
    assert_eq!(tabs(&after), ["Chapters", "About"]);
    let own = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [{ "id": "c", "component": { "type": "chapterList", "series": "a" } }] } });
    let own: SeriesPage = serde_json::from_value(own).unwrap();
    assert_eq!(core.with_chapters_tab(("t", "a"), "t", own.clone()).unwrap(), own);
}

/// Known chapters must not be lost when a source fails.
#[test]
fn cached_chapters_survive_source_errors() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let link = |source: &str| SourceLink { backend: SourceBackend::Device, source: source.into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    block_on(async {
        let known = core.fetch_source_chapters(link("7"), true).await.unwrap();
        assert_eq!(known.len(), 1);
        *host.has_empty_lists.lock().unwrap() = true;
        // The cache is a day old.
        core.store.backdate_cache(86_400);
        assert_eq!(core.fetch_source_chapters(link("7"), true).await.unwrap(), known);
        *host.has_empty_lists.lock().unwrap() = false;

        let found = core.fetch_chapter_lists(&[link("gone"), link("7")]).await.unwrap();
        assert_eq!((found[0].1.len(), &found[1].1), (0, &known));
        assert!(core.fetch_chapter_lists(&[link("gone")]).await.is_err());
        assert_eq!(core.fetch_chapter_lists(&[]).await.unwrap(), []);
        *host.is_offline.lock().unwrap() = true;
        core.store.backdate_cache(86_400);
        assert!(matches!(core.fetch_chapter_lists(&[link("7"), link("gone")]).await, Err(CoreError::Network { is_offline: true, .. })));
    });
}

#[test]
fn lazy_sections_load_through_the_built_in_tracker() {
    const LAZY: &str = r#"
export default {
  series: (id) => ({
    info: { id, title: "A" },
    page: { tabs: [{ id: "volumes", title: "Volumes" }], sections: [{ id: "volumes:1", tab: "volumes", placeholder: "list" }] },
  }),
  section: (_page, id) => ({ component: { type: "expandableText", text: "Loaded " + id } }),
};"#;
    let f = crate::tests::Fixture::new();
    crate::tests::publish(&f.repository(), "1.0.0", &crate::tests::package_with("1.0.0", LAZY, json!({})));
    let core = f.open();
    block_on(async {
        core.install_tracker("test".into(), None).await.unwrap();
        let page = core.fetch_series(BUILT_IN.into(), "@test/a".into()).await.unwrap();
        let lazy = page.page.sections.iter().find(|s| s.component.is_none()).unwrap();
        let loaded = core.fetch_section(
            BUILT_IN.into(),
            PageRef { id: "series".into(), title: None, params: HashMap::new() },
            lazy.id.clone(),
            HashMap::new(),
            None,
        ).await.expect("lazy section on a relisted series page should route to its tracker");
        assert_eq!(loaded.component, Component::text("Loaded volumes:1"));
    });
}

#[test]
fn merged_series_keep_tracking_in_chapter_view() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    core.store.save_tracker("other", "1.0.0", "", "", "").unwrap();
    let item = |id: &str| SeriesItem { id: id.into(), title: "A".into(), ..Default::default() };
    let reading = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() });
    core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), reading("3")).unwrap();
    core.set_tracking("other".into(), item("a"), reading("10")).unwrap();

    let chapters: Vec<Chapter> = (1..=5).rev().map(|n| Chapter {
        id: format!("c{n}"), number: Some(n.to_string()), name: format!("Chapter {n}"),
        uploads: vec![Upload { id: format!("u{n}"), number: Some(n.to_string()), ..Default::default() }], ..Default::default()
    }).collect();
    let view = core.chapter_list(BUILT_IN.into(), "d:7:/m/1".into(), chapters, ChapterListOptions::default()).unwrap();
    let ch3 = view.items.iter().find(|c| c.id == "c3").unwrap();
    assert!(ch3.is_read, "chapter 3 was read on app.sources, but chapter_list lost tracking after deduplication");
}

#[test]
fn chapters_use_source_links_of_other_trackers() {
    const NO_LIST: &str = r#"
export default {
  series: (id) => ({ info: { id, title: "A" }, page: { sections: [{ id: "d", component: { type: "expandableText", text: "Desc" } }] } }),
};"#;
    let host = Arc::new(MockHost::default());
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    crate::tests::publish(&repo, "1.0.0", &crate::tests::package_with("1.0.0", NO_LIST, json!({})));
    let config = Config { data_dir: dir.path().join("data").to_string_lossy().into(), bundled_repository: Some(repo.to_string_lossy().into()), locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(host.clone())).unwrap();
    let key = "a".repeat(64);
    publish_extension(&host, &key, 1);
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        core.install_tracker("test".into(), None).await.unwrap();

        let item = |id: &str| SeriesItem { id: id.into(), title: "A".into(), ..Default::default() };
        let reading = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() });
        // Only the series in the built-in tracker has a source link, while the progress of the tracker "test" is further.
        core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), reading("1")).unwrap();
        core.set_tracking("test".into(), item("a"), reading("5")).unwrap();
        assert!(!core.source_links(BUILT_IN.into(), "@test/a".into()).unwrap().is_empty());

        let page = core.fetch_series(BUILT_IN.into(), "@test/a".into()).await.unwrap();
        assert!(
            page.page.sections.iter().any(|s| matches!(s.component, Some(Component::Chapters(_)))),
            "series page showed No Source Yet despite source_links returning a linked source"
        );
        let chapters = core.fetch_chapters(BUILT_IN.into(), "@test/a".into(), "en".into()).await.unwrap();
        assert!(!chapters.is_empty(), "chapters() returned empty despite source_links returning a linked source");
    });
}

#[test]
fn migration_resolves_series_of_other_trackers() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    core.store.save_tracker("other", "1.0.0", "", "", "").unwrap();
    let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
    core.set_tracking("other".into(), item, Some(Tracking { status: TrackingStatus::Reading, chapter: Some("20".into()), ..Default::default() })).unwrap();
    let old = SourceLink { backend: SourceBackend::Device, source: "old".into(), source_name: "Old".into(), manga: "/m/old".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    let new = SourceLink { backend: SourceBackend::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source("other".into(), "a".into(), old.clone()).unwrap();

    // Source 7 only has chapters up to 2, while the user has read up to 20.
    let from = core.sources_in_use(BUILT_IN.into(), vec![]).unwrap().remove(0);
    let to = block_on(core.reading_sources(SourceBackend::Device)).unwrap().remove(0);
    let matched = block_on(core.match_for_migration(BUILT_IN.into(), "@other/a".into(), from, Some(to))).unwrap();
    assert!(!matched.is_certain, "the progress of the other tracker was ignored");

    core.migrate_series(BUILT_IN.into(), SourceBackend::Device, "old".into(), vec![SeriesMigration { series: "@other/a".into(), link: new.clone() }], false).unwrap();
    assert_eq!(core.source_links("other".into(), "a".into()).unwrap(), [new], "move_series forgot real() and wrote under app.sources");
}

#[test]
fn bookmarks_of_a_series_keep_its_listed_id() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = open(&host);
    let item = SeriesItem { id: "@other/a".into(), title: "A".into(), ..Default::default() };
    core.add_bookmark(BUILT_IN.into(), Bookmark { item, chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 }).unwrap();
    let list = core.bookmarks(BUILT_IN.into(), Some("@other/a".into())).unwrap();
    assert_eq!(list[0].item.id, "@other/a", "bookmarks(BUILT_IN, Some) did not relist item.id");
}

#[test]
fn offline_search_reports_the_error() {
    struct ManyOfflineRuntime;
    #[async_trait::async_trait]
    impl ExtensionRuntime for ManyOfflineRuntime {
        async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
                "sources" => json!((0..25).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
                "search" => return Err(CoreError::Network { reason: "offline".into(), is_offline: true }),
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    publish_extension(&host, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(Arc::new(ManyOfflineRuntime))).unwrap();
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        let res = core.search(BUILT_IN.into(), "hero".into(), HashMap::new(), None).await;
        assert!(res.is_err(), "offline search across 25 sources returned Ok({res:?}) instead of an error");
    });
}

#[test]
fn slow_sources_are_searched_last() {
    struct OneSlowRuntime;
    #[async_trait::async_trait]
    impl ExtensionRuntime for OneSlowRuntime {
        async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
                "sources" => json!((0..8).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
                "search" => {
                    if request["source"] == "1" {
                        futures_timer::Delay::new(std::time::Duration::from_secs(3)).await;
                    }
                    json!({ "more": false, "items": [{ "url": "/m/1", "title": format!("Story {}", request["source"]), "cover": null }] })
                }
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    publish_extension(&host, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(Arc::new(OneSlowRuntime))).unwrap();
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        let (mut cursor, mut found) = (None, vec![]);
        loop {
            let some = core.search(BUILT_IN.into(), "a".into(), HashMap::new(), cursor).await.unwrap();
            found.push(some.items.into_iter().map(|i| i.subtitle.unwrap()).collect::<Vec<_>>());
            cursor = some.cursor;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(found, [vec!["S0", "S2", "S3", "S4", "S5"], vec!["S6", "S7"], vec!["S1"]]);

        let choices = async || {
            let Filter::Select { options, .. } = core.fetch_search_filters(BUILT_IN.into(), HashMap::new()).await.unwrap().remove(0) else { panic!() };
            options.into_iter().take(2).map(|o| (o.id, o.title)).collect::<Vec<_>>()
        };
        let sources = async |chosen: &str| {
            let filters = HashMap::from([("source".to_owned(), FilterValue::Select { value: chosen.into() })]);
            core.search(BUILT_IN.into(), "a".into(), filters, None).await.unwrap().items.into_iter().map(|i| i.subtitle.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(choices().await[0].1, "All Sources");
        assert_eq!(choices().await[1].1, "S0", "there is no choice for pinned sources without any");
        let options = |on| AppOptions { pinned_sources: vec!["3".into(), "6".into()], searches_pinned_only: on, ..AppOptions::default() };
        core.set_app_options(options(false)).unwrap();
        assert_eq!(choices().await[1], ("pinned".into(), "Pinned Sources".into()));
        assert_eq!((sources("pinned").await, sources("").await.len()), (vec!["S3".to_owned(), "S6".into()], 5));
        core.set_app_options(options(true)).unwrap();
        assert_eq!(choices().await.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["Pinned Sources", "All Sources"]);
        assert_eq!((sources("").await.len(), sources("all").await.len()), (2, 5));
    });
}

#[test]
fn a_search_lists_each_series_once() {
    struct SameSeriesRuntime;
    #[async_trait::async_trait]
    impl ExtensionRuntime for SameSeriesRuntime {
        async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
                "sources" => json!((0..7).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
                "search" => {
                    let source = request["source"].as_str().unwrap();
                    // The last source is in the second batch.
                    let title = match source { "0" => "Paper Boats", "3" => "Paper boats!", "6" => "PAPER BOATS", other => &format!("Story {other}") };
                    json!({ "more": false, "items": [{ "url": "/m/1", "title": title, "cover": null }] })
                }
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, host) = ("a".repeat(64), Arc::new(MockHost::default()));
    publish_extension(&host, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(Arc::new(SameSeriesRuntime))).unwrap();
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
        let search = async |filters: &HashMap<String, FilterValue>| core.search(BUILT_IN.into(), "paper boats".into(), filters.clone(), None).await.unwrap();
        let more = async |filters: &HashMap<String, FilterValue>, shown| core.fetch_more_search_results(BUILT_IN.into(), "paper boats".into(), filters.clone(), shown).await.unwrap();
        let list = |found: &SearchResults| found.items.iter().map(|i| (i.id.clone(), i.subtitle.clone().unwrap())).collect::<Vec<_>>();
        let copies = |found: &SearchResults, id: &str| found.copies[id].iter().map(|c| format!("{} {}", c.title, c.subtitle.as_deref().unwrap())).collect::<Vec<_>>();

        let every = HashMap::new();
        let first = search(&every).await;
        assert_eq!(first.items.len(), 5);
        assert_eq!(list(&first)[0], ("d:0:/m/1".into(), "2 sources: S0, S3".into()));
        assert_eq!(copies(&first, "d:0:/m/1"), ["Paper Boats S0", "Paper boats! S3"]);
        let all = more(&every, first.clone()).await;
        assert_eq!((all.items.len(), all.copies.len(), all.cursor.as_deref()), (5, 1, None));
        assert_eq!(list(&all)[0].1, "3 sources: S0, S3, S6");
        assert_eq!(copies(&all, "d:0:/m/1"), ["Paper Boats S0", "Paper boats! S3", "PAPER BOATS S6"]);

        // The copy in the library is the one that opens, even if a pinned source comes first.
        core.set_app_options(AppOptions { pinned_sources: vec!["0".into()], ..AppOptions::default() }).unwrap();
        core.set_tracking(BUILT_IN.into(), first.copies["d:0:/m/1"][1].clone(), reading("1")).unwrap();
        let first = search(&every).await;
        assert_eq!(list(&first)[0], ("d:3:/m/1".into(), "2 sources: S0, S3".into()));
        assert_eq!(copies(&more(&every, first).await, "d:3:/m/1").len(), 3);

        // A search in one source shows its results as they are, and doesn't repeat its name.
        let one = search(&HashMap::from([("source".to_owned(), FilterValue::Select { value: "d:3".into() })])).await;
        assert_eq!((one.items.len(), one.items[0].id.as_str(), &one.items[0].subtitle, one.copies.len()), (1, "d:3:/m/1", &None, 0));

        let filters = core.fetch_search_filters(BUILT_IN.into(), HashMap::new()).await.unwrap();
        let Filter::MultiSelect { id, options, can_exclude: true, .. } = &filters[1] else { panic!("{filters:?}") };
        assert_eq!((id.as_str(), options.len(), options[1].id.as_str()), ("sources", 7, "d:3"));
        let chosen = async |include: &[&str], exclude: &[&str]| {
            let ids = |names: &[&str]| names.iter().map(|n| format!("d:{n}")).collect();
            search(&HashMap::from([("sources".to_owned(), FilterValue::MultiSelect { include: ids(include), exclude: ids(exclude) })])).await
                .items.into_iter().map(|i| i.subtitle.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(chosen(&["1", "6", "gone"], &[]).await, ["S6", "S1"]);
        assert_eq!(chosen(&[], &["0", "1", "2"]).await, ["2 sources: S3, S6", "S4", "S5"]);
        assert_eq!(chosen(&["gone"], &[]).await.len(), 5, "a source that isn't there anymore limits nothing");
        core.set_app_options(AppOptions { pinned_sources: vec!["2".into()], searches_pinned_only: true, ..AppOptions::default() }).unwrap();
        assert_eq!(chosen(&[], &[]).await, ["S2"]);
        assert_eq!(chosen(&["4"], &[]).await, ["S4"], "the choice counts more than the pinned sources");
    });
}

#[test]
fn downloaded_series_open_offline() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let (t, id) = (|| BUILT_IN.to_owned(), || "d:7:/m/1".to_owned());
    block_on(async {
        let item = core.search(t(), "a".into(), HashMap::new(), None).await.unwrap().items.remove(0);
        core.set_tracking(t(), item.clone(), reading("1")).unwrap();
        let chapters = core.fetch_chapters(t(), id(), "en".into()).await.unwrap();
        core.download_chapters(t(), item, chapters.clone()).unwrap();
        *host.is_offline.lock().unwrap() = true;
        core.clear_cache().unwrap();
        assert!(core.fetch_series(t(), id()).await.is_err(), "nothing is here yet");
        *host.is_offline.lock().unwrap() = false;
        while core.run_pending_work(IDEAL_CONDITIONS).await.unwrap().has_more_work {}
        core.clear_cache().unwrap();
        let filter = |options: &[&str]| HashMap::from([("more".to_owned(), FilterValue::MultiSelect { include: options.iter().map(|o| (*o).to_owned()).collect(), exclude: vec![] })]);
        assert_eq!(core.library_view(t(), LibraryShelf::All, String::new(), filter(&["downloaded"]), 0, 0).unwrap().series_ids, [id()]);
        let downloaded = ChapterListOptions { chapter_filter: Some(FilterValue::MultiSelect { include: vec!["downloaded".into()], exclude: vec![] }), ..Default::default() };
        assert_eq!(core.chapter_list(t(), id(), chapters.clone(), downloaded).unwrap().items.len(), 1);
        *host.is_offline.lock().unwrap() = true;
        let series = core.fetch_series(t(), id()).await.unwrap();
        assert_eq!((series.info.title.as_str(), series.page.sections.len()), ("A", 2));
        assert_eq!(core.fetch_chapters(t(), id(), "en".into()).await.unwrap(), chapters);
        assert!(core.cached_series(t(), id()).is_none(), "the real page comes once there is a connection");
    });
}

#[test]
fn latest_chapter_comes_from_sources_without_tracker_data() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let link = |id: &str| SourceLink { backend: SourceBackend::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: id.into(), cover: None, detail: Some("{}".into()) };
    let item = |id: &str, chapter: Option<&str>| SeriesItem { id: id.into(), title: id.into(), chapter: chapter.map(Into::into), ..Default::default() };
    for (id, chapter) in [("silent", None), ("knows", Some("9")), ("unlinked", None)] {
        core.store.save_edit("t", item(id, chapter), reading("1")).unwrap();
        if id != "unlinked" {
            core.link_source("t".into(), id.into(), link(id)).unwrap();
        }
    }
    let chapters = || {
        let mut all: Vec<_> = core.library("t".into()).unwrap().into_iter().map(|e| (e.item.id, e.item.chapter, e.unread_count)).collect();
        all.sort();
        all
    };
    let expected = |n: &str, unread| [("knows".to_owned(), Some("9".to_owned()), Some(8)), ("silent".into(), Some(n.into()), Some(unread)), ("unlinked".into(), None, None)];
    block_on(async {
        core.check_linked_sources("t", true).await.unwrap();
        assert_eq!(chapters(), expected("2", 1));
        *host.latest_chapter.lock().unwrap() = Some(4.0);
        core.check_linked_sources("t", true).await.unwrap();
        assert_eq!(chapters(), expected("2", 1), "the source was only just asked");
        // Refreshing the tracker's library doesn't remove it.
        let entries: Vec<_> = core.store.library("t").unwrap().into_iter().map(|mut e| { if e.item.id == "silent" { e.item.chapter = None }; e }).collect();
        core.store.replace_library("t", &entries).unwrap();
        assert_eq!(chapters(), expected("2", 1));
        assert_eq!(core.notified_chapters("t").unwrap()["silent"], crate::library::volumes::KnownChapter::Number(2.0));
    });
}

#[test]
fn changed_cover_urls_are_updated() {
    let host = Arc::new(MockHost::default());
    let (core, _dir) = with_source(&host);
    let t = || BUILT_IN.to_owned();
    block_on(async {
        let item = core.search(t(), "a".into(), HashMap::new(), None).await.unwrap().items.remove(0);
        core.set_tracking(t(), item, reading("1")).unwrap();
        let cover = || core.library(t()).unwrap().remove(0).item.cover;
        let old = cover();
        core.sync(t(), true).await.unwrap();
        assert_eq!(cover(), old, "nothing is better than a gap");
        core.clear_cache().unwrap();
        *host.cover.lock().unwrap() = Some("https://y/new".into());
        core.refresh_old_details(&["d:7:/m/1".to_owned()]).await;
        assert!(old.is_some() && cover().is_some() && cover() != old);
    });
}
