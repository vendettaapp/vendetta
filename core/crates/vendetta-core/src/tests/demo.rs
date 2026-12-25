//! A demo looks like the app in use, and neither sends nor names anything.

use futures::executor::block_on;
use serde_json::json;

use super::*;
use crate::store::now;

const LISTS: &str = r#"
export default {
  page: () => ({ sections: [] }),
  search: { query: () => ({ items: [], cursor: null }) },
  section: (page, id, selected, cursor, ctx) => ({ component: { type: "expandableText", text: String(ctx.settings.hidesGroups) } }),
  series: (id) => ({ info: { id, title: "One" }, page: { sections: [] } }),
  chapters: (id) => id === "none" ? null : { uploads: [{ id: "u", number: "3", groups: ["Someone"], url: "https://site.example/3" }] },
  account: () => { throw new Error("nobody asks") },
  library: { list: () => { throw new Error("nobody asks") }, get: () => { throw new Error("nobody asks") }, save: () => { throw new Error("nobody asks") }, remove: () => { throw new Error("nobody asks") } },
};
"#;

/// Whatever it is asked for, it must not be a login.
#[derive(Default)]
struct Device(Mutex<Vec<String>>);
#[async_trait::async_trait]
impl Platform for Device {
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
    fn log(&self, m: String) {
        self.0.lock().unwrap().push(m);
    }
}

fn start(dir: &Path) -> Arc<Vendetta> {
    let extra = json!({
        "id": "co.anilist", "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0.5, "max": 10, "step": 0.5 } },
        "auth": { "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done", "authorizeUrl": "https://login.example/a", "tokenUrl": "https://login.example/t", "scopes": [], "attachTo": ["https://api.example/"] },
    });
    let data = package_with("1.0.0", LISTS, extra);
    let repo = dir.join("repo");
    publish(&repo, "1.0.0", &data);
    let index = fs::read_to_string(repo.join("index.json")).unwrap().replace(r#""id":"test""#, r#""id":"co.anilist""#);
    fs::write(repo.join("index.json"), index).unwrap();
    let path = |p: &str| dir.join(p).to_string_lossy().into_owned();
    Vendetta::new(Arc::new(Device::default()), Config { data_dir: path("demo"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: true }, None).unwrap()
}
fn t() -> String {
    "co.anilist".into()
}

#[test]
fn a_demo_is_full_and_tells_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    assert!(core.demo);
    let tracker = core.trackers().unwrap().into_iter().find(|x| x.id == t()).unwrap();
    assert_eq!(tracker.account.unwrap().name, "Vendetta");
    let library = core.library(t()).unwrap();
    assert!(library.len() > 20 && library.iter().any(|e| e.unread.is_some_and(|n| n > 0)));
    // It ends about today, however old the file is.
    let latest = core.history(t(), String::new(), 0, 1).unwrap()[0].reading.read_at;
    assert!((0..2 * 86400).contains(&(now() - latest)), "{latest}");

    block_on(async {
        // An edit stays, as if the tracker had it.
        let entry = library.iter().find(|e| e.tracking.status == TrackingStatus::Reading).unwrap().clone();
        let edited = Tracking { chapter: Some("5".into()), ..entry.tracking.clone() };
        core.change_tracking(t(), vec![TrackingChange { item: entry.item.clone(), tracking: Some(edited.clone()) }]).unwrap();
        core.sync(t(), true).await.unwrap();
        let find = || core.library(t()).unwrap().into_iter().find(|e| e.item.id == entry.item.id);
        assert_eq!(find().map(|e| (e.tracking, e.pending)), Some((edited, false)));
        core.change_tracking(t(), vec![TrackingChange { item: entry.item.clone(), tracking: None }]).unwrap();
        core.sync(t(), true).await.unwrap();
        assert_eq!(find(), None);

        core.logout(t()).await.unwrap();
        assert!(core.library(t()).unwrap().is_empty());
        core.login(t()).await.unwrap();
        assert_eq!(core.library(t()).unwrap().len(), library.len());
    });
    // The next time, it is as it was left.
    let count = core.library(t()).unwrap().len();
    drop(core);
    assert_eq!(start(dir.path()).library(t()).unwrap().len(), count);
}

#[test]
fn any_series_of_a_demo_can_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let core = start(dir.path());
    block_on(async {
        for series in ["some", "none"] {
            let chapters = core.chapters(t(), series.into(), "en".into()).await.unwrap();
            let chapter = chapters[0].clone();
            assert!(chapter.uploads.iter().all(|u| u.groups.is_empty() && u.url.is_none()));
            assert_eq!(chapters.len() > 20, series == "none", "a list of its own counts");
            let links = core.source_links(t(), series.into()).unwrap();
            assert_eq!(links.iter().map(|l| l.source_name.as_str()).collect::<Vec<_>>(), ["Sample Chapters"]);
            let opened = core.open_chapter(t(), series.into(), chapter.clone(), links.clone(), None, false).await.unwrap();
            let OpenedChapter::Found { link, lookup, pages, .. } = opened else { panic!("{opened:?}") };
            assert_eq!((lookup.chapters[0].name.as_str(), pages.len() > 3), (chapter.name.as_str(), true));
            let site = core.chapter_website(chapter, Some(link), Some(lookup.chapters[0].clone())).await.unwrap();
            assert!(pages.iter().chain([&site]).all(|p| p.starts_with("https://www.peppercarrot.com/")));
        }
        let section = core.section(t(), PageRef { id: "home".into(), title: None, params: HashMap::new() }, "a".into(), HashMap::new(), None).await.unwrap();
        assert!(matches!(section.component, Component::Text(x) if x.text == "true"));
    });
    assert!(core.reading_places().unwrap().is_empty());
    assert_eq!(core.change_setting("demo".into(), FormValue::On { on: true }, None).unwrap(), SettingEffect::Demo);
}
