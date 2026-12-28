//! The demo looks like the app in use, but sends no requests and names no sources or groups.

use futures::executor::block_on;
use serde_json::json;

use super::*;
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
    assert!(core.source_backends().unwrap().is_empty());
    assert_eq!(core.change_setting("demo".into(), FormValue::Toggle { is_on: true }, None).unwrap(), SettingChangeEffect::Demo);
}
