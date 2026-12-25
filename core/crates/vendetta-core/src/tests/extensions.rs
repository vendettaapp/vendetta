//! Extensions on this device, against an imitation web server and an imitation Java.

use std::sync::Mutex;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::*;
use crate::all_sources::BUILT_IN;

const URL: &str = "https://repo.example/index.pb";
const NAME: &str = "org.example.one";

#[derive(Default)]
struct World {
    files: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<Value>>,
    /// How many pages come out wrong.
    failing: Mutex<usize>,
    offline: Mutex<bool>,
    /// The number of the newest chapter, instead of 2.
    newest: Mutex<Option<f64>>,
}

#[async_trait::async_trait]
impl Platform for World {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        let body = self.files.lock().unwrap().get(&r.url).cloned();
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
    fn log(&self, _: String) {}
}

#[async_trait::async_trait]
impl ExtensionRuntime for World {
    async fn call(&self, request: String) -> Result<Vec<u8>> {
        let request: Value = serde_json::from_str(&request).unwrap();
        self.asked.lock().unwrap().push(request.clone());
        if *self.offline.lock().unwrap() && !matches!(request["do"].as_str(), Some("inspect" | "sources")) {
            return Err(CoreError::Network { reason: "offline".into(), offline: true });
        }
        let answer = match request["do"].as_str().unwrap() {
            "inspect" => {
                // The imitation signature is the key itself.
                let file = fs::read_to_string(request["jar"].as_str().unwrap()).unwrap();
                if file != request["key"].as_str().unwrap() {
                    return Err(CoreError::plugin("not signed"));
                }
                json!({ "package": NAME, "class": "a.B" })
            }
            "sources" => json!([{ "id": "7", "name": "One", "language": "en", "settings": true }]),
            "filters" => json!([{ "type": "Group", "name": "Genres", "filters": [{ "type": "TriState", "name": "Drama" }] }]),
            "details" => json!({ "manga": { "url": "/m/1", "title": "A" }, "author": "X, Y", "artist": "x", "description": "Text", "genres": ["Drama", "Odd"], "status": 1, "site": "https://x/m/1" }),
            "popular" | "latest" => json!({ "more": true, "items": [{ "url": "/m/1", "title": "A", "cover": null }, { "url": "/m/2", "title": "B", "cover": null }] }),
            "search" => json!({ "more": false, "items": [{ "url": "/m/1", "title": "A", "cover": "https://x/ä b?c=d&e", "memo": { "k": 1 } }] }),
            "chapters" => json!([{ "url": "/c/2", "name": "Vol.1 Ch.2", "number": -1.0, "known": self.newest.lock().unwrap().unwrap_or(2.0), "group": null, "date": 5000 }]),
            "pages" => json!([{ "index": 0, "url": "", "image": "https://x/1.jpg?a=b&c" }]),
            "page" => {
                let mut left = self.failing.lock().unwrap();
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
fn index(key: &str, code: u64) -> Vec<u8> {
    let mut version = vec![];
    prost::encoding::uint64::encode(5, &code, &mut version);
    let files = [text(2, "https://x/i.png"), text(501, &format!("https://files.example/{code}.jar"))].concat();
    let source = [text(2, "One"), text(3, "en")].concat();
    let offer = [text(1, "One"), text(2, NAME), bytes(3, &files), text(4, "1.6"), version, text(6, &format!("1.6.{code}")), bytes(8, &source)];
    [text(1, "Repo"), text(3, key), bytes(101, &bytes(1, &offer.concat()))].concat()
}

fn open(world: &Arc<World>) -> (Arc<Vendetta>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    (Vendetta::new(world.clone(), config, Some(world.clone())).unwrap(), dir)
}

fn publish(world: &World, key: &str, code: u64) {
    let mut files = world.files.lock().unwrap();
    files.insert(URL.into(), index(key, code));
    files.insert(format!("https://files.example/{code}.jar"), key.as_bytes().to_vec());
}

#[test]
fn an_extension_is_added_updated_and_removed() {
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    let (core, dir) = open(&world);
    let place = SourcePlace::Device;
    publish(&world, &key, 1);
    block_on(async {
        // People know the address of the older index.
        core.add_extension_repository(place, "https://repo.example/index.min.json".into()).await.unwrap();
        let list = core.extensions(place, false).await.unwrap();
        assert!(list.len() == 1 && !list[0].installed && list[0].language == "en");

        core.change_extension(place, NAME.into(), ExtensionChange::Install).await.unwrap();
        assert_eq!(core.reading_sources(place).await.unwrap()[0].id, "7");

        publish(&world, &key, 2);
        assert!(core.extensions(place, true).await.unwrap()[0].has_update);
        core.change_extension(place, NAME.into(), ExtensionChange::Update).await.unwrap();
        let list = core.extensions(place, false).await.unwrap();
        assert!(list[0].version == "1.6.2" && !list[0].has_update);
        let files = || fs::read_dir(dir.path().join("extensions")).unwrap().count();
        assert_eq!(files(), 1);

        core.remove_extension_repository(place, URL.into()).await.unwrap();
        assert!(core.extensions(place, false).await.unwrap()[0].obsolete);
        core.change_extension(place, NAME.into(), ExtensionChange::Uninstall).await.unwrap();
        assert!(core.reading_sources(place).await.unwrap().is_empty());
        assert_eq!(files(), 0);
    });
}

#[test]
fn only_the_first_key_is_trusted() {
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    let (core, dir) = open(&world);
    let place = SourcePlace::Device;
    publish(&world, &key, 1);
    block_on(async {
        core.add_extension_repository(place, URL.into()).await.unwrap();
        world.files.lock().unwrap().insert("https://files.example/1.jar".into(), b"forged".to_vec());
        assert!(core.change_extension(place, NAME.into(), ExtensionChange::Install).await.is_err());
        assert!(!world.asked.lock().unwrap().iter().any(|r| r["do"] == "sources"), "nothing may run");
        assert_eq!(fs::read_dir(dir.path().join("extensions")).unwrap().count(), 0);

        publish(&world, &"b".repeat(64), 2);
        assert!(core.extensions(place, true).await.is_err());
        assert_eq!(core.extensions(place, false).await.unwrap()[0].version, "1.6.1");
    });
}

#[test]
fn what_an_extension_said_comes_back_to_it() {
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    let (core, _dir) = open(&world);
    let place = SourcePlace::Device;
    publish(&world, &key, 1);
    block_on(async {
        core.add_extension_repository(place, URL.into()).await.unwrap();
        core.change_extension(place, NAME.into(), ExtensionChange::Install).await.unwrap();
        let manga = core.search_source(place, "7".into(), "a".into(), 1).await.unwrap().items.remove(0);
        core.extension_image(manga.cover.clone().unwrap()).await.unwrap();
        let link = SourceLink {
            place,
            source: "7".into(),
            source_name: "One".into(),
            manga: manga.id,
            title: manga.title,
            cover: manga.cover,
            detail: manga.detail,
        };
        core.link_source("t".into(), "s".into(), link.clone()).unwrap();
        assert_eq!(core.source_links("t".into(), "s".into()).unwrap(), std::slice::from_ref(&link));
        let chapter = core.source_chapters(link.clone(), false).await.unwrap().remove(0);
        assert_eq!((chapter.number.as_deref(), chapter.volume.as_deref(), chapter.released_at), (Some("2"), Some("1"), Some(5)));
        let page = core.chapter_pages(link.clone(), chapter.clone()).await.unwrap().remove(0);
        // The reader opens the website of the source, not the tracker's.
        let read: Chapter = serde_json::from_value(json!({ "id": "c", "name": "Chapter 2", "number": "2", "uploads": [{ "id": "u", "url": "https://tracker/c" }] })).unwrap();
        let site = |link, found| core.chapter_website(read.clone(), link, found);
        assert_eq!(site(Some(link.clone()), Some(chapter.clone())).await.as_deref(), Some("https://x/c/2"));
        assert_eq!(site(None, None).await.as_deref(), Some("https://tracker/c"));
        assert_eq!(site(Some(SourceLink { source: "gone".into(), ..link }), Some(chapter)).await.as_deref(), Some("https://tracker/c"));
        core.extension_image(page).await.unwrap();
    });
    let asked = world.asked.lock().unwrap();
    let last = |what: &str| asked.iter().rfind(|r| r["do"] == what).unwrap();
    assert_eq!(last("cover")["url"], "https://x/ä b?c=d&e");
    assert_eq!(last("chapters")["manga"], json!({ "url": "/m/1", "title": "A", "memo": { "k": 1 } }));
    assert_eq!(last("pages")["chapter"]["number"], -1.0);
    assert_eq!(last("page")["page"], json!({ "index": 0, "url": "", "image": "https://x/1.jpg?a=b&c" }));
}

#[test]
fn series_move_to_another_source() {
    let (key, world, t) = ("a".repeat(64), Arc::new(World::default()), || "t".to_owned());
    let (core, _dir) = open(&world);
    let place = SourcePlace::Device;
    publish(&world, &key, 1);
    let old = |title: &str| SourceLink { place, source: "gone".into(), source_name: "Gone".into(), manga: title.into(), title: title.into(), cover: None, detail: None };
    let item = |id: &str, title: &str| serde_json::from_value(json!({ "id": id, "title": title, "otherTitles": ["Ä"] })).unwrap();
    let read = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None });
    block_on(async {
        core.add_extension_repository(place, URL.into()).await.unwrap();
        core.change_extension(place, NAME.into(), ExtensionChange::Install).await.unwrap();
        for (id, title, chapter) in [("1", "a!", "2"), ("2", "A", "5"), ("3", "Other", "1")] {
            core.set_tracking(t(), item(id, title), read(chapter)).unwrap();
            core.link_source(t(), id.into(), old("Old title")).unwrap();
        }
        let used = core.sources_in_use(t()).unwrap();
        assert_eq!((used.len(), used[0].series, used[0].installed), (1, 3, false));
        let series = core.series_on_source(t(), place, "gone".into()).unwrap();
        assert_eq!(series.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["A", "a!", "Other"]);

        let mut found = vec![];
        for id in ["1", "2", "3"] {
            found.push(core.match_on_source(t(), id.into(), place, "7".into()).await.unwrap());
        }
        assert_eq!(found.iter().map(|m| (m.is_certain, m.latest.as_deref())).collect::<Vec<_>>(), [(true, Some("2")), (false, Some("2")), (false, None)]);
    });
    let new = SourceLink { source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), ..old("A") };
    let go = |id: &str, keeps| core.move_series(t(), place, "gone".into(), vec![SourceMove { series: id.into(), link: new.clone() }], keeps).unwrap();
    go("1", true);
    go("2", false);
    let names = |id: &str| core.source_links(t(), id.into()).unwrap().into_iter().map(|l| l.source).collect::<Vec<_>>();
    assert_eq!((names("1"), names("2")), (vec!["7".to_owned(), "gone".to_owned()], vec!["7".to_owned()]));
}

#[test]
fn chapters_are_downloaded() {
    let (key, world, t) = ("a".repeat(64), Arc::new(World::default()), || "t".to_owned());
    let (core, dir) = open(&world);
    let place = SourcePlace::Device;
    publish(&world, &key, 1);
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let chapter = |n: &str| Chapter {
        id: format!("c{n}"), number: Some(n.into()), volume: None, title: None, name: format!("Chapter {n}"), subtitle: None, released_at: None, uploads: vec![], language: String::new(),
    };
    let folders = || fs::read_dir(dir.path().join("downloads")).map_or(0, Iterator::count);
    let states = || core.downloads().unwrap().into_iter().map(|d| (d.chapter, d.state, d.done, d.pages)).collect::<Vec<_>>();
    let run = || block_on(async { while core.continue_downloads().await.unwrap() {} });
    let failed = |reason: &str| DownloadState::Failed { reason: reason.into() };
    block_on(async {
        core.add_extension_repository(place, URL.into()).await.unwrap();
        core.change_extension(place, NAME.into(), ExtensionChange::Install).await.unwrap();
    });
    core.download_chapters(t(), item.clone(), vec![chapter("2"), chapter("3"), chapter("2")]).unwrap();
    run();
    assert_eq!(states()[0], ("c2".into(), failed("No source is linked"), 0, 0));
    let link = SourceLink { place, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source(t(), "s".into(), link).unwrap();
    core.retry_downloads().unwrap();
    *world.failing.lock().unwrap() = 1;
    run();
    assert_eq!(states()[0].1, failed("The source sent something that isn't a picture"));
    core.retry_downloads().unwrap();
    run();
    let all = states();
    assert_eq!((all.len(), &all[0]), (2, &("c2".into(), DownloadState::Done, 1, 1)));
    assert!(matches!(all[1].1, DownloadState::Failed { .. }), "the source has no chapter 3");
    let here = core.downloaded_chapter(t(), "s".into(), "c2".into()).unwrap().unwrap();
    assert_eq!((fs::read(&here.files[0]).unwrap(), here.source.id.as_str()), (b"a picture".to_vec(), "/c/2"));
    assert_eq!(core.downloaded_chapter(t(), "s".into(), "c3".into()).unwrap(), None);

    let reading = Reading { chapter: "c2".into(), name: "2".into(), page: 0, offset: 0.0, pages: 1, finished: true, read_at: 0 };
    core.record_reading(t(), item.clone(), reading, 1).unwrap();
    core.remove_read_downloads(t(), "s".into()).unwrap();
    assert_eq!(states().len(), 2, "only when asked to");
    core.set_app_options(AppOptions { after_reading: crate::AfterReading::Remove, downloads_ahead: 1, ..core.app_options().unwrap() }).unwrap();
    core.remove_read_downloads(t(), "s".into()).unwrap();
    assert_eq!((states().len(), folders()), (1, 0));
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
    core.pause_downloads(true).unwrap();
    assert!(!block_on(core.continue_downloads()).unwrap() && states().iter().all(|s| s.1 == DownloadState::Waiting));
    core.download_next(t(), "s".into(), "c1".into()).unwrap();
    assert_eq!(states()[0].0, "c1");
    core.cancel_downloads().unwrap();
    assert!(states().is_empty() && !core.downloads_paused().unwrap());
}

const HERE: &str = crate::all_sources::BUILT_IN;

fn with_source(world: &Arc<World>) -> (Arc<Vendetta>, tempfile::TempDir) {
    let (core, dir) = open(world);
    publish(world, &"a".repeat(64), 1);
    block_on(async {
        core.add_extension_repository(SourcePlace::Device, URL.into()).await.unwrap();
        core.change_extension(SourcePlace::Device, NAME.into(), ExtensionChange::Install).await.unwrap();
    });
    (core, dir)
}
fn reading(chapter: &str) -> Option<Tracking> {
    Some(serde_json::from_value(json!({ "status": "reading", "chapter": chapter })).unwrap())
}

#[test]
fn works_without_any_tracker() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    let t = || HERE.to_owned();
    block_on(async {
        let home = PageRef { id: "home".into(), title: None, params: HashMap::new() };
        let page = core.page(t(), home.clone()).await.unwrap();
        let rail = page.sections.last().unwrap().clone();
        let Some(Action::OpenPage { page: own }) = rail.see_all.clone() else { panic!() };
        let content = core.section(t(), home, rail.id, HashMap::new(), None).await.unwrap();
        assert!(content.cursor.is_none() && matches!(&content.component, Component::Series(SeriesSet { items, .. }) if items.len() == 2));

        let selected = HashMap::from([("list".to_owned(), "latest".to_owned())]);
        let content = core.section(t(), own.clone(), "list".into(), selected, None).await.unwrap();
        assert_eq!(content.cursor.as_deref(), Some("2"));
        assert_eq!(world.asked.lock().unwrap().last().unwrap()["do"], "latest");

        // Its own filters come with it.
        let chosen = HashMap::from([("source".to_owned(), FilterValue::Select { value: "d:7".into() })]);
        assert_eq!(core.search_filters(t(), HashMap::new()).await.unwrap().len(), 1);
        assert_eq!(core.search_filters(t(), chosen).await.unwrap().len(), 2);

        let found = core.search(t(), "a".into(), HashMap::new(), None).await.unwrap().items.remove(0);
        assert_eq!((found.id.as_str(), found.subtitle.as_deref()), ("d:7:/m/1", Some("One")));
        let series = core.series(t(), found.id.clone()).await.unwrap();
        assert_eq!(series.info.authors, ["X", "Y"]);
        let tags = series.page.sections.iter().find_map(|s| if let Some(Component::Chips(c)) = &s.component { Some(c.groups[0].chips.clone()) } else { None }).unwrap();
        let Some(Action::OpenSearch { query, filters }) = tags[0].action.clone() else { panic!() };
        core.search(t(), query, filters, None).await.unwrap();
        assert_eq!(world.asked.lock().unwrap().last().unwrap()["filters"], json!([{ "path": [0, 0], "state": 1 }]));

        core.set_tracking(t(), found.clone(), reading("1")).unwrap();
        let chapters = core.chapters(t(), found.id.clone(), "en".into()).await.unwrap();
        assert_eq!((chapters[0].name.as_str(), chapters[0].title.as_ref()), ("Chapter 2", None));
        let entry = core.library(t()).unwrap().remove(0);
        assert_eq!((entry.unread, entry.pending, entry.saved_in.len()), (Some(1), false, 1));
        assert_eq!(core.library_rail(t(), LibraryRailKind::NewChapters).unwrap().len(), 1);

        // The chapter opens from the same source without linking anything.
        let next = core.continue_reading(t(), found.id.clone()).await.unwrap().unwrap();
        assert_eq!((next.chapter.id.as_str(), next.links.len()), ("c2", 1));
        let link = next.links[0].clone();
        let lookup = core.find_source_chapter(t(), found.id.clone(), link, next.chapter).await.unwrap();
        assert_eq!(lookup.result, ChapterMatch::Found { index: 0 });
        assert!(core.new_chapters(t()).await.unwrap().is_empty(), "seen in the app already");
    });
}

#[test]
fn one_library_goes_across_trackers() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    let (t, other) = (|| HERE.to_owned(), "other");
    let item = |id: &str, title: &str| SeriesItem { id: id.into(), title: title.into(), ..Default::default() };
    core.store.save_tracker(other, "1.0.0", "", "").unwrap();
    core.set_tracking(other.into(), item("a", "A!"), reading("5")).unwrap();
    core.set_tracking(other.into(), item("c", "C"), reading("1")).unwrap();
    core.set_tracking(t(), item("d:7:/m/1", "A"), reading("2")).unwrap();
    core.set_tracking(t(), item("d:7:/m/2", "B"), reading("2")).unwrap();

    let ids = || core.library(t()).unwrap().into_iter().map(|e| e.item.id).collect::<Vec<_>>();
    assert_eq!(ids(), ["@other/a", "@other/c", "d:7:/m/2"], "A is there once, from where it was read further");
    let several = HashMap::from([("saved".to_owned(), FilterValue::MultiSelect { include: vec!["several".into()], exclude: vec![] })]);
    assert_eq!(core.library_view(t(), LibraryShelf::All, String::new(), several).unwrap().shown, ["@other/a"]);
    assert!(core.linked_series(t()).unwrap().contains(&"@other/a".to_owned()), "it can be read from the source that has it");
    assert_eq!(core.source_links(t(), "@other/a".into()).unwrap()[0].manga, "/m/1");

    // Changes go to whoever has it.
    core.set_tracking(t(), item("@other/a", "A"), reading("6")).unwrap();
    assert_eq!(core.library(other.into()).unwrap()[0].tracking.chapter.as_deref(), Some("6"));

    // Its pages open here too, with ids that say whose they are.
    let rail = json!({ "type": "coverRail", "items": [{ "id": "z", "title": "Z" }] });
    let page = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [
        { "id": "c", "component": { "type": "chapterList", "series": "a" } }, { "id": "r", "component": rail, "seeAll": { "type": "openSearch", "query": "z" } },
    ] } });
    core.store.cache_page(other, &core.cache_key(other, "series", &("a",)).unwrap(), &page.to_string()).unwrap();
    let page = core.cached_series(t(), "@other/a".into()).unwrap().value;
    let text = serde_json::to_string(&page).unwrap();
    assert!(page.info.id == "@other/a" && text.contains(r#""series":"@other/a""#) && text.contains(r#""id":"@other/z""#));
    let Some(Action::OpenSearch { filters, .. }) = page.page.sections[1].see_all.clone() else { panic!() };
    assert_eq!(core.real_search(t(), filters), (other.to_owned(), HashMap::new()));

    // A category keeps it when the other place gets ahead.
    core.add_category(t(), "Best".into()).unwrap();
    core.categorize(t(), "Best".into(), vec!["@other/a".into()], true).unwrap();
    core.set_tracking(t(), item("d:7:/m/1", "A"), reading("9")).unwrap();
    let best = || core.library_view(t(), LibraryShelf::Category { name: "Best".into() }, String::new(), HashMap::new()).unwrap().shown;
    assert_eq!(best(), ["d:7:/m/1"]);
    core.categorize(t(), "Best".into(), best(), false).unwrap();
    assert!(best().is_empty());

    let bookmark = Bookmark { item: item("@other/c", "C"), chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 };
    core.add_bookmark(t(), bookmark).unwrap();
    assert_eq!(core.bookmarks(other.into(), None).unwrap()[0].item.id, "c");
    assert_eq!(core.bookmarks(t(), None).unwrap()[0].item.id, "@other/c");
}

#[test]
fn review_requeued_download_loops_forever() {
    #[derive(Default)]
    struct FourPageRuntime;
    #[async_trait::async_trait]
    impl ExtensionRuntime for FourPageRuntime {
        async fn call(&self, request: String) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": NAME, "class": "a.B" }),
                "sources" => json!([{ "id": "7", "name": "One", "language": "en", "settings": true }]),
                "chapters" => json!([{ "url": "/c/2", "name": "Ch.2", "number": 2.0, "known": 2.0, "group": null, "date": 5000 }]),
                "pages" => json!((0..4).map(|i| json!({ "index": i, "url": "", "image": format!("https://x/{i}.jpg") })).collect::<Vec<_>>()),
                "page" => return Ok(b"a picture".to_vec()),
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    publish(&world, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(world.clone(), config, Some(Arc::new(FourPageRuntime))).unwrap();
    let place = SourcePlace::Device;
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let ch = Chapter {
        id: "c2".into(), number: Some("2".into()), volume: None, title: None, name: "Chapter 2".into(), subtitle: None, released_at: None, uploads: vec![], language: String::new(),
    };
    block_on(async {
        core.add_extension_repository(place, URL.into()).await.unwrap();
        core.change_extension(place, NAME.into(), ExtensionChange::Install).await.unwrap();
        let link = SourceLink { place, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
        core.link_source("t".into(), "s".into(), link).unwrap();

        core.download_chapters("t".into(), item.clone(), vec![ch.clone()]).unwrap();
        // First step fetches 3 of 4 pages, leaving `downloader.addresses` cached for this folder.
        assert!(core.continue_downloads().await.unwrap());
        // Reader removes the in-progress download and re-queues it.
        core.remove_downloads(Some("t".into()), Some("s".into()), vec!["c2".into()]).unwrap();
        core.download_chapters("t".into(), item, vec![ch]).unwrap();

        let mut steps = 0;
        while core.continue_downloads().await.unwrap() {
            steps += 1;
            assert!(steps <= 10, "continue_downloads spun forever with pages={} done={}", core.downloads().unwrap()[0].pages, core.downloads().unwrap()[0].done);
        }
        assert_eq!(core.downloads().unwrap()[0].state, DownloadState::Done);
    });
}

#[test]
fn review_remove_downloads_for_one_tracker_wipes_others() {
    let world = Arc::new(World::default());
    let (core, _dir) = open(&world);
    let item: SeriesItem = serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap();
    let ch = Chapter {
        id: "c1".into(), number: Some("1".into()), volume: None, title: None, name: "Chapter 1".into(), subtitle: None, released_at: None, uploads: vec![], language: String::new(),
    };
    core.download_chapters("t1".into(), item.clone(), vec![ch.clone()]).unwrap();
    core.download_chapters("t2".into(), item, vec![ch]).unwrap();
    core.remove_downloads(Some("t1".into()), None, vec![]).unwrap();
    let remaining: Vec<_> = core.downloads().unwrap().into_iter().map(|d| d.tracker).collect();
    assert_eq!(remaining, ["t2"]);
}

#[test]
fn trackers_without_chapter_lists_show_those_of_the_source() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    let page: SeriesPage = serde_json::from_value(json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [
        { "id": "stats", "component": { "type": "statStrip", "stats": [] } }, { "id": "text", "component": { "type": "expandableText", "text": "B" } },
    ] } })).unwrap();
    let tabs = |p: &SeriesPage| p.page.tabs.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    let before = core.with_chapters(("t", "a"), "t", page.clone()).unwrap();
    assert_eq!(tabs(&before), ["About", "Chapters"]);
    assert_eq!(before.page.sections.iter().map(|s| s.tab.as_deref()).collect::<Vec<_>>(), [None, Some("about"), Some("source.chapters")]);
    assert!(matches!(before.page.sections[2].component, Some(Component::Text(_))));

    let link = SourceLink { place: SourcePlace::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source("t".into(), "a".into(), link).unwrap();
    let after = core.with_chapters(("t", "a"), "t", page).unwrap();
    assert_eq!(tabs(&after), ["Chapters", "About"]);
    let own = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [{ "id": "c", "component": { "type": "chapterList", "series": "a" } }] } });
    let own: SeriesPage = serde_json::from_value(own).unwrap();
    assert_eq!(core.with_chapters(("t", "a"), "t", own.clone()).unwrap(), own);
}

#[test]
fn review2_series_lazy_section_fails_under_built_in() {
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
        let page = core.series(BUILT_IN.into(), "@test/a".into()).await.unwrap();
        let lazy = page.page.sections.iter().find(|s| s.component.is_none()).unwrap();
        let loaded = core.section(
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
fn review2_chapter_view_loses_tracking_for_merged_built_in_series() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    core.store.save_tracker("other", "1.0.0", "", "").unwrap();
    let item = |id: &str| SeriesItem { id: id.into(), title: "A".into(), ..Default::default() };
    let reading = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None });
    core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), reading("3")).unwrap();
    core.set_tracking("other".into(), item("a"), reading("10")).unwrap();

    let chapters: Vec<Chapter> = (1..=5).rev().map(|n| Chapter {
        id: format!("c{n}"), number: Some(n.to_string()), volume: None, title: None, name: format!("Chapter {n}"), subtitle: None, released_at: None,
        uploads: vec![Upload { id: format!("u{n}"), number: Some(n.to_string()), volume: None, title: None, groups: vec![], official: false, released_at: None, url: None, stats: vec![] }], language: String::new(),
    }).collect();
    let view = core.chapter_view(BUILT_IN.into(), "d:7:/m/1".into(), chapters, ChapterFilter::All).unwrap();
    let ch3 = view.shown.iter().find(|c| c.id == "c3").unwrap();
    assert!(ch3.is_read, "chapter 3 was read on app.sources, but chapter_view lost tracking after deduplication");
}

#[test]
fn review2_with_chapters_and_chapters_ignore_cross_tracker_links() {
    const NO_LIST: &str = r#"
export default {
  series: (id) => ({ info: { id, title: "A" }, page: { sections: [{ id: "d", component: { type: "expandableText", text: "Desc" } }] } }),
};"#;
    let world = Arc::new(World::default());
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    crate::tests::publish(&repo, "1.0.0", &crate::tests::package_with("1.0.0", NO_LIST, json!({})));
    let config = Config { data_dir: dir.path().join("data").to_string_lossy().into(), bundled_repository: Some(repo.to_string_lossy().into()), locale: "en".into(), demo: false };
    let core = Vendetta::new(world.clone(), config, Some(world.clone())).unwrap();
    let key = "a".repeat(64);
    publish(&world, &key, 1);
    block_on(async {
        core.add_extension_repository(SourcePlace::Device, URL.into()).await.unwrap();
        core.change_extension(SourcePlace::Device, NAME.into(), ExtensionChange::Install).await.unwrap();
        core.install_tracker("test".into(), None).await.unwrap();

        let item = |id: &str| SeriesItem { id: id.into(), title: "A".into(), ..Default::default() };
        let reading = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None });
        // Source link exists on app.sources, while tracker "test" (no chapter list) is further ahead.
        core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), reading("1")).unwrap();
        core.set_tracking("test".into(), item("a"), reading("5")).unwrap();
        assert!(!core.source_links(BUILT_IN.into(), "@test/a".into()).unwrap().is_empty());

        let page = core.series(BUILT_IN.into(), "@test/a".into()).await.unwrap();
        assert!(
            page.page.sections.iter().any(|s| matches!(s.component, Some(Component::Chapters(_)))),
            "series page showed No Source Yet despite source_links returning a linked source"
        );
        let chapters = core.chapters(BUILT_IN.into(), "@test/a".into(), "en".into()).await.unwrap();
        assert!(!chapters.is_empty(), "chapters() returned empty despite source_links returning a linked source");
    });
}

#[test]
fn review2_move_series_forgets_real_id() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    core.store.save_tracker("other", "1.0.0", "", "").unwrap();
    let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
    core.set_tracking("other".into(), item, Some(Tracking { status: TrackingStatus::Reading, chapter: Some("20".into()), volume: None, score: None })).unwrap();
    let old = SourceLink { place: SourcePlace::Device, source: "old".into(), source_name: "Old".into(), manga: "/m/old".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    let new = SourceLink { place: SourcePlace::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: "A".into(), cover: None, detail: Some("{}".into()) };
    core.link_source("other".into(), "a".into(), old.clone()).unwrap();

    // Source 7 only has up to chapter 2, while reader is on chapter 20.
    let matched = block_on(core.match_on_source(BUILT_IN.into(), "@other/a".into(), SourcePlace::Device, "7".into())).unwrap();
    assert!(!matched.is_certain, "match_on_source forgot real() and ignored tracked chapter 20");

    core.move_series(BUILT_IN.into(), SourcePlace::Device, "old".into(), vec![SourceMove { series: "@other/a".into(), link: new.clone() }], false).unwrap();
    assert_eq!(core.source_links("other".into(), "a".into()).unwrap(), [new], "move_series forgot real() and wrote under app.sources");
}

#[test]
fn review2_bookmarks_for_series_forgets_relist() {
    let world = Arc::new(World::default());
    let (core, _dir) = open(&world);
    let item = SeriesItem { id: "@other/a".into(), title: "A".into(), ..Default::default() };
    core.add_bookmark(BUILT_IN.into(), Bookmark { item, chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 }).unwrap();
    let list = core.bookmarks(BUILT_IN.into(), Some("@other/a".into())).unwrap();
    assert_eq!(list[0].item.id, "@other/a", "bookmarks(BUILT_IN, Some) did not relist item.id");
}

#[test]
fn review2_offline_search_over_many_sources_swallows_error() {
    struct ManyOffline;
    #[async_trait::async_trait]
    impl ExtensionRuntime for ManyOffline {
        async fn call(&self, request: String) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": NAME, "class": "a.B" }),
                "sources" => json!((0..25).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
                "search" => return Err(CoreError::Network { reason: "offline".into(), offline: true }),
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    publish(&world, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(world.clone(), config, Some(Arc::new(ManyOffline))).unwrap();
    block_on(async {
        core.add_extension_repository(SourcePlace::Device, URL.into()).await.unwrap();
        core.change_extension(SourcePlace::Device, NAME.into(), ExtensionChange::Install).await.unwrap();
        let res = core.search(BUILT_IN.into(), "hero".into(), HashMap::new(), None).await;
        assert!(res.is_err(), "offline search across 25 sources returned Ok({res:?}) instead of an error");
    });
}

#[test]
fn a_slow_source_is_asked_again_after_the_others() {
    struct OneSlow;
    #[async_trait::async_trait]
    impl ExtensionRuntime for OneSlow {
        async fn call(&self, request: String) -> Result<Vec<u8>> {
            let request: Value = serde_json::from_str(&request).unwrap();
            let answer = match request["do"].as_str().unwrap() {
                "inspect" => json!({ "package": NAME, "class": "a.B" }),
                "sources" => json!((0..8).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
                "search" => {
                    if request["source"] == "1" {
                        futures_timer::Delay::new(std::time::Duration::from_secs(3)).await;
                    }
                    json!({ "more": false, "items": [{ "url": "/m/1", "title": "A", "cover": null }] })
                }
                _ => Value::Null,
            };
            Ok(answer.to_string().into_bytes())
        }
    }
    let (key, world) = ("a".repeat(64), Arc::new(World::default()));
    publish(&world, &key, 1);
    let dir = tempfile::tempdir().unwrap();
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(world.clone(), config, Some(Arc::new(OneSlow))).unwrap();
    block_on(async {
        core.add_extension_repository(SourcePlace::Device, URL.into()).await.unwrap();
        core.change_extension(SourcePlace::Device, NAME.into(), ExtensionChange::Install).await.unwrap();
        let (mut cursor, mut found) = (None, vec![]);
        loop {
            let some = core.search(HERE.into(), "a".into(), HashMap::new(), cursor).await.unwrap();
            found.push(some.items.into_iter().map(|i| i.subtitle.unwrap()).collect::<Vec<_>>());
            cursor = some.cursor;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(found, [vec!["S0", "S2", "S3", "S4", "S5"], vec!["S6", "S7"], vec!["S1"]]);
    });
}

#[test]
fn downloads_open_without_a_connection() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    let (t, id) = (|| HERE.to_owned(), || "d:7:/m/1".to_owned());
    block_on(async {
        let item = core.search(t(), "a".into(), HashMap::new(), None).await.unwrap().items.remove(0);
        core.set_tracking(t(), item.clone(), reading("1")).unwrap();
        let chapters = core.chapters(t(), id(), "en".into()).await.unwrap();
        core.download_chapters(t(), item, chapters.clone()).unwrap();
        *world.offline.lock().unwrap() = true;
        core.clear_cache().unwrap();
        assert!(core.series(t(), id()).await.is_err(), "nothing is here yet");
        *world.offline.lock().unwrap() = false;
        while core.continue_downloads().await.unwrap() {}
        core.clear_cache().unwrap();
        let filter = |options: &[&str]| HashMap::from([("more".to_owned(), FilterValue::MultiSelect { include: options.iter().map(|o| (*o).to_owned()).collect(), exclude: vec![] })]);
        assert_eq!(core.library_view(t(), LibraryShelf::All, String::new(), filter(&["downloaded"])).unwrap().shown, [id()]);
        assert_eq!(core.chapter_view(t(), id(), chapters.clone(), ChapterFilter::Downloaded).unwrap().shown.len(), 1);
        *world.offline.lock().unwrap() = true;
        let series = core.series(t(), id()).await.unwrap();
        assert_eq!((series.info.title.as_str(), series.page.sections.len()), ("A", 2));
        assert_eq!(core.chapters(t(), id(), "en".into()).await.unwrap(), chapters);
        assert!(core.cached_series(t(), id()).is_none(), "the real page comes once there is a connection");
    });
}

#[test]
fn sources_say_what_is_new_when_the_tracker_does_not() {
    let world = Arc::new(World::default());
    let (core, _dir) = with_source(&world);
    let link = |id: &str| SourceLink { place: SourcePlace::Device, source: "7".into(), source_name: "One".into(), manga: "/m/1".into(), title: id.into(), cover: None, detail: Some("{}".into()) };
    let item = |id: &str, chapter: Option<&str>| SeriesItem { id: id.into(), title: id.into(), chapter: chapter.map(Into::into), ..Default::default() };
    for (id, chapter) in [("silent", None), ("knows", Some("9")), ("unlinked", None)] {
        core.store.edit("t", item(id, chapter), reading("1")).unwrap();
        if id != "unlinked" {
            core.link_source("t".into(), id.into(), link(id)).unwrap();
        }
    }
    let chapters = || {
        let mut all: Vec<_> = core.library("t".into()).unwrap().into_iter().map(|e| (e.item.id, e.item.chapter, e.unread)).collect();
        all.sort();
        all
    };
    let expected = |n: &str, unread| [("knows".to_owned(), Some("9".to_owned()), Some(8)), ("silent".into(), Some(n.into()), Some(unread)), ("unlinked".into(), None, None)];
    block_on(async {
        core.ask_sources("t").await.unwrap();
        assert_eq!(chapters(), expected("2", 1));
        *world.newest.lock().unwrap() = Some(4.0);
        core.ask_sources("t").await.unwrap();
        assert_eq!(chapters(), expected("2", 1), "it was asked just now");
        // The tracker's own list doesn't take it away again.
        let entries: Vec<_> = core.store.library("t").unwrap().into_iter().map(|mut e| { if e.item.id == "silent" { e.item.chapter = None }; e }).collect();
        core.store.replace_library("t", &entries).unwrap();
        assert_eq!(chapters(), expected("2", 1));
        assert_eq!(core.latest("t").unwrap()["silent"], 2.0);
    });
}
