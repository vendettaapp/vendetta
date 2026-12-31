//! The demo looks like the app in use, but sends no requests and names no real sources or groups.

use std::collections::HashSet;

use futures::executor::block_on;
use serde_json::json;

use super::*;
use crate::library::statistics::StatisticsPeriod;
use crate::sources::health::SourceState;
use crate::store::now;

const PLUGIN: &str = r#"
export default {
  page: () => ({ sections: [] }),
  search: { query: () => ({ items: [], cursor: null }) },
  section: (page, id, selected, cursor, ctx) => ({ component: { type: "expandableText", text: String(ctx.settings.hidesGroups) } }),
  series: (id) => ({ info: { id, title: "One", latestChapter: "12" }, page: { sections: [] } }),
  chapters: (id) => id === "none" ? null : { uploads: [{ id: "u", number: "3", groups: ["Someone"], url: "https://site.example/3" }] },
  account: () => { throw new Error("the demo must not call this") },
  library: { list: () => { throw new Error("the demo must not call this") }, get: () => { throw new Error("the demo must not call this") }, save: () => { throw new Error("the demo must not call this") }, remove: () => { throw new Error("the demo must not call this") } },
};
"#;

/// Fails when the demo sends a request or uses a secret.
#[derive(Default)]
struct OfflinePlatform(Mutex<Vec<String>>);
#[async_trait::async_trait]
impl Platform for OfflinePlatform {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        panic!("{}", r.url)
    }
    async fn authorize(&self, url: String, _: String) -> Result<String> {
        panic!("{url}")
    }
    fn secret(&self, key: String) -> Option<String> {
        panic!("{key}")
    }
    fn set_secret(&self, key: String, _: Option<String>) -> Result<()> {
        panic!("{key}")
    }
    fn log(&self, _: LogLevel, _: LogArea, m: String) {
        self.0.lock().unwrap().push(m);
    }
}

fn start(dir: &Path) -> Arc<Vendetta> {
    let extra = json!({
        "id": "co.anilist", "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0.5, "max": 10, "step": 0.5 } },
        "auth": { "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done", "authorizeUrl": "https://login.example/a", "tokenUrl": "https://login.example/t", "scopes": [], "attachTo": ["https://api.example/"] },
    });
    let data = package_with("1.0.0", PLUGIN, extra);
    let repo = dir.join("repo");
    publish(&repo, "1.0.0", &data);
    let index = fs::read_to_string(repo.join("index.json")).unwrap().replace(r#""id":"test""#, r#""id":"co.anilist""#);
    fs::write(repo.join("index.json"), index).unwrap();
    let path = |p: &str| dir.join(p).to_string_lossy().into_owned();
    Vendetta::new(Arc::new(OfflinePlatform::default()), Config { data_dir: path("demo"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: true }, None).unwrap()
}
fn tracker() -> String {
    "co.anilist".into()
}

#[test]
fn the_demo_has_a_library_and_keeps_changes_on_the_device() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    assert!(core.demo);
    let info = core.trackers().unwrap().into_iter().find(|t| t.id == tracker()).unwrap();
    assert_eq!(info.account.unwrap().name, "Vendetta");
    let library = core.library(tracker()).unwrap();
    assert!(library.len() > 20 && library.iter().any(|e| e.unread_count.is_some_and(|n| n > 0)));
    assert!(library.iter().any(|e| e.item.status == Some(Publication::Completed) && e.item.description.as_ref().is_some_and(|text| text.ends_with('.'))));
    // The dates are moved so that the history ends today.
    let latest = core.history(tracker(), String::new(), Default::default(), 0, 1).unwrap()[0].progress.read_at;
    assert!((0..2 * 86400).contains(&(now() - latest)), "{latest}");

    // The unread chapters of the library came out lately, and more are expected.
    let days = core.new_releases(tracker(), None, 0).unwrap();
    assert!(days.len() > 3 && days.iter().flat_map(|d| &d.rows).any(|row| !row.is_read), "{days:?}");
    assert!(!core.expected_releases(tracker(), None, 0).unwrap().is_empty());
    // Chapters are named in the language of the app.
    let names = || core.history(tracker(), String::new(), Default::default(), 0, 5).unwrap().into_iter().map(|r| r.progress.name).collect::<Vec<_>>();
    let english = names();
    assert!(english.iter().all(|name| name.starts_with("Chapter ")), "{english:?}");
    for (language, start) in [("de", "Kapitel "), ("ja", "第"), ("en", "Chapter ")] {
        texts::with_language(Some(language), || core.translate_demo()).unwrap();
        assert!(names().iter().all(|name| name.starts_with(start)), "{:?}", names());
    }
    assert_eq!(names(), english);

    block_on(async {
        // A change is kept as if the tracker had saved it.
        let entry = library.iter().find(|e| e.tracking.status == TrackingStatus::Reading).unwrap().clone();
        let edited = Tracking { chapter: Some("5".into()), ..entry.tracking.clone() };
        core.change_tracking(tracker(), vec![TrackingChange { item: entry.item.clone(), tracking: Some(edited.clone()) }]).unwrap();
        core.sync(tracker(), true).await.unwrap();
        let find = || core.library(tracker()).unwrap().into_iter().find(|e| e.item.id == entry.item.id);
        assert_eq!(find().map(|e| (e.tracking, e.is_pending)), Some((edited, false)));
        core.change_tracking(tracker(), vec![TrackingChange { item: entry.item.clone(), tracking: None }]).unwrap();
        core.sync(tracker(), true).await.unwrap();
        assert_eq!(find(), None);

        core.logout(tracker()).await.unwrap();
        assert!(core.library(tracker()).unwrap().is_empty());
        core.login(tracker()).await.unwrap();
        assert_eq!(core.library(tracker()).unwrap().len(), library.len());
    });
    // The changes are still there after a restart.
    let count = core.library(tracker()).unwrap().len();
    drop(core);
    assert_eq!(start(dir.path()).library(tracker()).unwrap().len(), count);
}

#[test]
fn series_outside_of_the_demo_library_open_with_chapters() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let page = block_on(core.fetch_series(tracker(), "outside".into())).unwrap().page;
    assert!(page.sections.iter().any(|s| matches!(s.component, Some(Component::Chapters(_)))));
    assert_eq!(core.cached_series(tracker(), "outside".into()).unwrap().value.info.title, "One");
    let link = core.source_links(tracker(), "outside".into()).unwrap().remove(0);
    assert_eq!((link.title.as_str(), link.detail.as_deref()), ("One", Some("12")), "the demo has as many chapters as the tracker says");
}

#[test]
fn every_series_of_the_demo_can_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    block_on(async {
        for series in ["some", "none"] {
            // It opens from its page, which isn't in the library and knows of no chapters.
            assert_eq!(core.fetch_series(tracker(), series.into()).await.unwrap().info.title, "One");
            assert_eq!(core.cached_series(tracker(), series.into()).unwrap().value.info.title, "One");
            let chapters = core.fetch_chapters(tracker(), series.into(), "en".into()).await.unwrap();
            let chapter = chapters[0].clone();
            assert!(chapter.uploads.iter().all(|u| u.groups.is_empty() && u.url.is_none()));
            assert_eq!(chapters.len(), if series == "none" { 12 } else { 1 }, "the tracker's own chapter list is used if it has one");
            let links = core.source_links(tracker(), series.into()).unwrap();
            assert_eq!(links.iter().map(|l| l.source_name.as_str()).collect::<Vec<_>>(), ["Sample Chapters"]);
            let opened = core.open_chapter(tracker(), series.into(), chapter.clone(), links.clone(), None, false).await.unwrap();
            let OpenedChapter::Found { link, lookup, pages, .. } = opened else { panic!("{opened:?}") };
            assert_eq!((lookup.chapters[0].name.as_str(), pages.len() > 3), (chapter.name.as_str(), true));
            let website = core.chapter_website(chapter, Some(link), Some(lookup.chapters[0].clone())).await.unwrap();
            assert!(pages.iter().map(|p| &p.url).chain([&website]).all(|p| p.starts_with("https://www.peppercarrot.com/")));
        }
        let section = core.fetch_section(tracker(), PageRef { id: "home".into(), title: None, params: HashMap::new() }, "a".into(), HashMap::new(), None).await.unwrap();
        assert!(matches!(section.component, Component::Text(text) if text.text == "true"));
    });
    assert_eq!(core.source_backends().unwrap(), [SourceBackend::Device]);
    assert_eq!(core.change_setting("demo".into(), FormValue::Toggle { is_on: true }, None).unwrap(), SettingChangeEffect::Demo);
}

/// The series of the demo that are linked to made-up sources.
const LINKED: [(&str, &str); 6] = [("finished", "101517"), ("usual", "30013"), ("lost", "86635"), ("locked", "74347"), ("dates", "106130"), ("volumes", "132029")];

#[test]
fn where_the_demo_continues_fits_the_pages_of_the_chapter() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let (series, chapter) = ("101517", "272");
    let rows = core.history(tracker(), String::new(), Default::default(), 0, 100).unwrap();
    assert!(rows.iter().all(|row| row.progress.page < row.progress.page_count && (row.progress.is_finished || row.progress.page + 1 < row.progress.page_count)));
    let progress = rows.into_iter().map(|row| row.progress).find(|p| p.chapter == format!("c{chapter}") && !p.is_finished).unwrap();
    let chapter = Chapter { id: progress.chapter.clone(), name: progress.name.clone(), number: Some(chapter.into()), ..Default::default() };
    let links = core.source_links(tracker(), series.into()).unwrap();
    let opened = block_on(core.open_chapter(tracker(), series.into(), chapter, links, None, false)).unwrap();
    let OpenedChapter::Found { pages, .. } = opened else { panic!("{opened:?}") };
    assert_eq!((progress.page, progress.page_count as usize), (3, pages.len()));
}

#[test]
fn the_sources_of_the_demo_show_what_sources_can_do() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let id = |name: &str| LINKED.iter().find(|(n, _)| *n == name).unwrap().1.to_owned();
    // The plugin of this test only lists no chapters for one series, so the chapters come from the sources directly.
    let chapters = |name: &str| {
        let links = core.source_links(tracker(), id(name)).unwrap();
        let lists = block_on(core.fetch_chapter_lists_of(&tracker(), &id(name), &links)).unwrap();
        let list = core.merge_chapter_lists(&tracker(), &id(name), &lists).unwrap();
        core.add_downloaded_chapters(&tracker(), &id(name), "en", core.group_and_migrate(&tracker(), &id(name), list).unwrap()).unwrap()
    };
    let open = |name: &str, chapter: &Chapter, link: &SourceLink| block_on(core.open_chapter(tracker(), id(name), chapter.clone(), vec![link.clone()], None, true));

    // Two sources have the same chapter with other pages, and a third one is broken.
    let (links, finished) = (core.source_links(tracker(), id("finished")).unwrap(), chapters("finished"));
    let names: Vec<_> = links.iter().map(|l| l.source_name.as_str()).collect();
    assert_eq!(names, ["Example Source", "Second Example", "Broken Example"]);
    let page_count = |link: &SourceLink| match open("finished", &finished[0], link) {
        Ok(OpenedChapter::Found { pages, .. }) => Some(pages.len()),
        Ok(other) => panic!("{other:?}"),
        Err(e) => { assert!(matches!(e, CoreError::Source { fault: SourceFault::Unreachable, .. }), "{e:?}"); None }
    };
    let counts: Vec<_> = links.iter().map(&page_count).collect();
    assert_eq!(counts[0].unwrap(), counts[1].unwrap() + 1);
    assert_eq!(counts[2], None);
    let last_read = &core.history(tracker(), String::new(), Default::default(), 0, 1).unwrap()[0];
    assert_eq!((last_read.item.id.as_str(), &last_read.progress.chapter), ("101517", &finished[0].id), "the demo continues with a chapter that can be compared");
    let usual = chapters("usual");
    assert!(matches!(open("usual", &usual[0], &core.source_links(tracker(), id("usual")).unwrap()[1]), Ok(OpenedChapter::Unmatched { .. })), "the second source is behind");
    assert!(usual.iter().any(|c| c.uploads.len() == 2) && usual.iter().flat_map(|c| &c.uploads).all(|u| u.groups.iter().all(|g| g.name.contains("Example"))));

    let locked = chapters("locked");
    assert_eq!(locked.iter().filter(|c| c.is_locked).map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c152", "c151"]);
    let error = block_on(core.open_chapter(tracker(), id("locked"), locked[0].clone(), core.source_links(tracker(), id("locked")).unwrap(), None, true)).unwrap_err();
    let details = describe_error(error);
    assert_eq!(details.title, "Locked at Example Source", "although another source lacks the chapter");
    assert!(matches!(details.suggested_action.unwrap().target, RecoveryTarget::Website { .. }));

    // The second source still has the series that the first one has lost. No other page there counts as the new one.
    assert!(!chapters("lost").is_empty());
    assert_eq!(core.source_without_series(tracker(), id("lost")).unwrap().as_deref(), Some("Example Source"));
    assert_eq!(core.refresh_problems(tracker()).unwrap().iter().map(|p| (p.source_name.as_str(), p.series.len())).collect::<Vec<_>>(), [("Example Source", 1)]);

    assert!(chapters("dates").iter().all(|c| c.number.as_ref().is_some_and(|n| n.len() == 8 && n.starts_with("20"))));
    let volumes = chapters("volumes");
    assert!(volumes.iter().filter(|c| c.number.as_deref() == Some("1")).count() > 3);
    assert_eq!(volumes.iter().map(|c| &c.id).collect::<HashSet<_>>().len(), volumes.len());

    // Series without a link can be linked, and their source is searched.
    let sources = block_on(core.reading_sources(SourceBackend::Device)).unwrap();
    let states: Vec<_> = sources.iter().map(|source| block_on(core.test_source(source.clone())).unwrap().state).collect();
    assert_eq!(states, [SourceState::Working, SourceState::Working, SourceState::Working, SourceState::Failing], "the slow one only takes its time outside of tests");
    let found = block_on(core.suggest_source_manga(SourceBackend::Device, "example".into(), vec!["Monster".into()])).unwrap();
    assert_eq!(found[0].title, "Monster");
    core.link_source(tracker(), "30001".into(), sources[0].link(found[0].clone())).unwrap();
    assert_eq!(core.source_links(tracker(), "30001".into()).unwrap()[0].source_name, "Example Source");
    // The samples aren't added again, so what the user changes stays.
    links.iter().for_each(|link| core.unlink_source(tracker(), id("finished"), link.clone()).unwrap());
    drop(core);
    let core = start(dir.path());
    assert_eq!(core.source_links(tracker(), id("finished")).unwrap()[0].source_name, "Sample Chapters");
    let names = core.source_names_by_series(&tracker()).unwrap();
    assert!(names[&id("finished")].contains("Sample Chapters") && names[&id("dates")].contains("Example Source"));
}

#[test]
fn a_chapter_number_that_is_a_date_is_no_count_of_chapters() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let id = || "106130".to_owned();
    let example = core.source_links(tracker(), id()).unwrap();
    let lists = block_on(core.fetch_chapter_lists_of(&tracker(), &id(), &example)).unwrap();
    let listed = lists[0].1.len();
    // As when the series opens: the library then has the number of its latest chapter from the source.
    core.save_latest_source_chapter(&tracker(), &id(), &lists).unwrap();
    let latest = core.store.entry(&tracker(), &id()).unwrap().unwrap().item.chapter.unwrap();
    assert!(latest.len() == 8 && latest.starts_with("20"), "{latest}");

    let from = core.sources_in_use(tracker(), vec![id()]).unwrap().remove(0);
    let second = block_on(core.reading_sources(SourceBackend::Device)).unwrap().into_iter().find(|s| s.name == "Second Example").unwrap();
    let found = block_on(core.match_for_migration(tracker(), id(), from, Some(second))).unwrap();
    let chapters = block_on(core.fetch_source_chapters(found.candidates[0].clone(), false)).unwrap();
    assert!(chapters.len() > 30 && (listed / 2..listed).contains(&chapters.len()), "{} of {listed}", chapters.len());
    // The same without a source, for the made-up friends, and when the demo opens again.
    let sample = core.demo_link(&tracker(), &id()).unwrap();
    assert!(sample.detail.as_ref().is_some_and(|count| count.len() <= 3), "{sample:?}");
    assert!(block_on(core.fetch_source_chapters(SourceLink { detail: Some("1000000000".into()), ..sample }, false)).unwrap().len() < 1000);
    drop(core);
    let core = start(dir.path());
    let released: Vec<_> = core.new_releases(tracker(), None, 0).unwrap().into_iter().flat_map(|day| day.rows).filter(|row| row.item.id == id()).collect();
    assert!(released.len() < 50, "{}", released.len());
}

#[test]
fn a_removed_series_of_the_demo_comes_back_as_it_was() {
    // Chapters with dates as numbers, chapters of volumes, and ordinary ones.
    for id in ["106130", "132029", "105778"] {
        let dir = tempfile::tempdir().unwrap();
        let mut core = start(dir.path());
        let links = core.source_links(tracker(), id.into()).unwrap();
        let lists = block_on(core.fetch_chapter_lists_of(&tracker(), id, &links)).unwrap();
        core.save_latest_source_chapter(&tracker(), id, &lists).unwrap();
        let shown = |core: &Vendetta| core.library(tracker()).unwrap().into_iter().find(|e| e.item.id == id);
        let item = shown(&core).unwrap().item;
        let chapters = core.cached_chapters(tracker(), id.into(), "en".into()).unwrap().value;
        core.mark_read_up_to(tracker(), item.clone(), chapters[9].clone()).unwrap();
        let before = shown(&core);
        assert_eq!(before.as_ref().unwrap().unread_count, Some(9), "{id}");
        for restarts in [false, true] {
            core.change_tracking(tracker(), vec![TrackingChange { item: item.clone(), tracking: None }]).unwrap();
            assert_eq!(shown(&core), None);
            if restarts {
                drop(core);
                core = start(dir.path());
            }
            core.undo_change(core.recent_changes().unwrap()[0].id).unwrap();
            assert_eq!(shown(&core), before, "{id}, {restarts}");
        }
    }
}

#[test]
fn one_download_of_the_demo_waits_and_one_has_failed() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let states = || core.downloads().unwrap().into_iter().map(|d| (d.item.title, d.state)).collect::<Vec<_>>();
    let all = states();
    assert!(matches!(&all[..], [(failed, DownloadState::Failed { .. }), (waiting, DownloadState::Queued { reason: Some(_) })] if failed == "Chainsaw Man" && waiting == "Vinland Saga"), "{all:?}");
    // The queue leaves both as they are, and requests nothing.
    let device = DeviceConditions { is_offline: false, is_metered: false, is_hot: false, is_charging: true, free_bytes: None, is_reading: false };
    assert!(!block_on(core.run_pending_work(device)).unwrap().did_work);
    assert_eq!(states(), all);

    // The page of the failed one doesn't load in the reader either.
    let links = core.source_links(tracker(), "105778".into()).unwrap();
    let chapter = block_on(core.fetch_source_chapters(links[0].clone(), false)).unwrap().into_iter().find(|c| c.number.as_deref() == Some("222")).unwrap();
    let pages = block_on(core.fetch_chapter_pages(links[0].clone(), chapter)).unwrap();
    let broken: Vec<_> = pages.iter().filter(|p| !p.starts_with("https://www.peppercarrot.com/")).collect();
    let [address] = broken[..] else { panic!("{broken:?}") };
    let error = block_on(core.fetch_extension_image(address.clone(), true)).unwrap_err();
    assert!(matches!(error, CoreError::Source { fault: SourceFault::NotFound, .. }), "{error:?}");
}

#[test]
fn the_demo_has_friends_authors_and_earlier_statistics() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    let page = block_on(core.fetch_series(tracker(), "some".into())).unwrap().page;
    let section = page.sections.into_iter().find(|s| s.id.starts_with("friends")).unwrap();
    let series = PageRef { id: "series".into(), title: None, params: HashMap::new() };
    let loaded = block_on(core.fetch_section(tracker(), series.clone(), section.id.clone(), HashMap::new(), None)).unwrap();
    assert_eq!(core.cached_section(tracker(), series, section.id, HashMap::new()).unwrap().value, loaded);
    let Component::People(people) = loaded.component else { panic!("not people") };
    assert_eq!(people.items[0].note.as_deref(), Some("Ch. 11 · ★\u{a0}9"));

    assert!(core.categories(tracker()).unwrap().iter().any(|c| c.name == "Favorites"), "in the spelling of the app");
    let library = core.library(tracker()).unwrap();
    assert!(library.iter().filter(|e| !e.item.authors.is_empty()).count() * 2 > library.len());
    for period in [StatisticsPeriod::Week, StatisticsPeriod::Month] {
        let now = core.reading_statistics(tracker(), period, 0, vec![]).unwrap();
        let earlier = core.reading_statistics(tracker(), period, 1, vec![]).unwrap();
        assert!(now.seconds > 0 && earlier.seconds > 0 && now.change_seconds.is_some() && now.has_earlier);
        assert!(now.breakdowns.iter().any(|b| b.title == t::series_page::AUTHORS.get()));
    }
}
