use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;

use crate::net::Net;
use crate::trackers::install;
use crate::trackers::plugin::Plugin;
use super::*;

mod accounts;
mod demo;
mod extensions;
mod repositories;

/// Answers every request with its URL, after a short wait.
#[derive(Default)]
struct Echo {
    requests: AtomicUsize,
    logs: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl Platform for Echo {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        futures_timer::Delay::new(Duration::from_millis(20)).await;
        let status = if r.url.contains("limited") { 429 } else { 200 };
        Ok(HttpResponse {
            status,
            headers: [("retry-after".to_owned(), "7".to_owned())].into(),
            body: json!({ "url": r.url }).to_string().into_bytes(),
        })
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
    fn log(&self, m: String) {
        self.logs.lock().unwrap().push(m);
    }
}

const PLUGIN: &str = r#"
export default {
  page: (ref) => ({ title: ref.id, sections: [{ id: "a" }] }),
  search: { filters: (ctx) => [{ type: "note", text: ctx.locale }] },
  async section(page, id, selected, cursor, ctx) {
    if (id === "hang") while (true) {}
    const url = { elsewhere: "https://evil.example/", limited: "https://api.example/limited" }[id];
    const r = await ctx.http.json(url ?? "https://api.example/x", { query: { a: ["1", "2 3"], b: undefined }, cacheSeconds: 60 });
    const n = await ctx.memo("n", 60, async () => 5);
    return { component: { type: "expandableText", text: `${id} ${r.url} ${n} ${ctx.settings.matureContent}` } };
  },
};
"#;

fn package(version: &str, js: &str) -> Vec<u8> {
    package_with(version, js, json!({}))
}

pub fn package_with(version: &str, js: &str, extra: serde_json::Value) -> Vec<u8> {
    let mut manifest = json!({
        "formatVersion": 1, "id": "test", "name": "Test", "version": version, "minAppVersion": "0.1.0",
        "hosts": ["api.example"],
        "theme": { "light": "a", "dark": "a", "variants": [{ "id": "a", "name": "A", "dark": true, "colors": {} }] }
    });
    manifest.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [("manifest.json", manifest.to_string().as_str()), ("plugin.js", js)] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn repository(dir: &Path, version: &str, js: &str) {
    publish(dir, version, &package(version, js));
}

pub fn publish(dir: &Path, version: &str, data: &[u8]) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("t.vtracker"), data).unwrap();
    let index = json!({ "formatVersion": 1, "name": "R", "plugins": [{ "id": "test", "name": "Test", "versions": [
        { "version": version, "minAppVersion": "0.1.0", "url": "t.vtracker", "sha256": install::sha256(data) },
        { "version": "99.0.0", "minAppVersion": "99.0.0", "url": "none", "sha256": "" },
    ]}]});
    fs::write(dir.join("index.json"), index.to_string()).unwrap();
}

pub struct Fixture {
    dir: tempfile::TempDir,
    echo: Arc<Echo>,
}
impl Fixture {
    pub fn new() -> Self {
        let f = Self { dir: tempfile::tempdir().unwrap(), echo: Arc::default() };
        repository(&f.dir.path().join("repo"), "1.0.0", PLUGIN);
        f
    }
    /// With another plugin as "test".
    pub fn with(plugin: &str) -> Self {
        let f = Self { dir: tempfile::tempdir().unwrap(), echo: Arc::default() };
        repository(&f.dir.path().join("repo"), "1.0.0", plugin);
        f
    }
    /// Where its plugins come from.
    pub fn repository(&self) -> PathBuf {
        self.dir.path().join("repo")
    }
    pub fn open(&self) -> Arc<Vendetta> {
        let path = |p: &str| self.dir.path().join(p).to_string_lossy().into_owned();
        let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
        Vendetta::new(self.echo.clone(), config, None).unwrap()
    }
}

fn home() -> PageRef {
    PageRef { id: "home".into(), title: None, params: HashMap::new() }
}

async fn section(core: &Vendetta, id: &str) -> Result<String> {
    match core.section("test".into(), home(), id.into(), HashMap::new(), None).await?.component {
        Component::Text(t) => Ok(t.text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn nothing_is_installed_until_asked() {
    futures::executor::block_on(async {
        let f = Fixture::new();
        let core = f.open();
        assert_eq!(core.trackers().unwrap().len(), 1, "only the one that is part of the app");
        let available = core.available_trackers().unwrap().remove(0);
        assert_eq!((available.version.as_deref(), available.installed), (Some("1.0.0"), false));
        assert_eq!(available.needs_app_version.as_deref(), Some("99.0.0"));

        core.install_tracker("test".into(), None).await.unwrap();
        assert_eq!(core.page("test".into(), home()).await.unwrap().title.as_deref(), Some("home"));
        assert_eq!(core.search_filters("test".into(), HashMap::new()).await.unwrap(), [Filter::Note { text: "en".into() }]);
        assert!(f.open().cached_page("test".into(), home()).is_some(), "the cache survives a restart");

        core.remove_tracker("test".into()).await.unwrap();
        assert_eq!(core.trackers().unwrap().len(), 1, "only the one that is part of the app");
        assert!(core.cached_page("test".into(), home()).is_none());
    });
}

#[test]
fn sections_run_together_and_share_downloads() {
    futures::executor::block_on(async {
        let f = Fixture::new();
        let core = f.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let names: Vec<String> = (0..20).map(|i| format!("s{i}")).collect();
        let texts = futures::future::join_all(names.iter().map(|n| section(&core, n))).await;
        for (name, text) in names.iter().zip(texts) {
            assert_eq!(text.unwrap(), format!("{name} https://api.example/x?a=1&a=2%203 5 false"));
        }
        assert_eq!(f.echo.requests.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn abandoned_calls_do_not_block_later_ones() {
    futures::executor::block_on(async {
        let f = Fixture::new();
        let core = f.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let mut first = Box::pin(section(&core, "first"));
        assert!(futures::poll!(&mut first).is_pending());
        futures_timer::Delay::new(Duration::from_millis(5)).await;
        let _ = futures::poll!(&mut first);
        drop(first);
        assert!(section(&core, "second").await.unwrap().starts_with("second"));
    });
}

#[test]
fn plugins_stay_in_their_sandbox() {
    futures::executor::block_on(async {
        let f = Fixture::new();
        let core = f.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let refused = section(&core, "elsewhere").await.unwrap_err();
        assert!(refused.to_string().contains("list of hosts"), "{refused}");
        assert_eq!(section(&core, "limited").await.unwrap_err(), CoreError::RateLimited { retry_after: 7 });
        assert!(section(&core, "hang").await.is_err());
        assert!(section(&core, "after").await.unwrap().starts_with("after"), "a stopped plugin still works");
    });
}

#[test]
fn app_updates_refresh_bundled_trackers() {
    futures::executor::block_on(async {
        let f = Fixture::new();
        f.open().install_tracker("test".into(), None).await.unwrap();
        repository(&f.dir.path().join("repo"), "1.1.0", PLUGIN);
        assert_eq!(f.open().trackers().unwrap()[0].version, "1.1.0");
        repository(&f.dir.path().join("repo"), "1.0.5", PLUGIN);
        assert_eq!(f.open().trackers().unwrap()[0].version, "1.1.0", "never goes back");
    });
}

#[test]
fn damaged_packages_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let error = install::unpack(&package("1.0.0", PLUGIN), "00", "test", &"1.0.0".parse().unwrap(), dir.path()).unwrap_err();
    assert!(error.to_string().contains("checksum"));
}

/// SwiftUI cancels work whenever a view goes away, and others may be waiting for the same download.
#[test]
fn cancelling_one_call_leaves_the_others_running() {
    let f = Fixture::new();
    let core = f.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    let (done, finished) = std::sync::mpsc::channel();
    let other = core.clone();
    std::thread::spawn(move || {
        let stays = Box::pin(section(&other, "stays"));
        let leaves = Box::pin(async {
            // Joins last, so it is the one that gets woken, and gives up before the answer arrives.
            futures_timer::Delay::new(Duration::from_millis(10)).await;
            let mut call = Box::pin(section(&other, "leaves"));
            let _ = futures::poll!(&mut call);
        });
        std::thread::scope(|s| {
            s.spawn(move || done.send(futures::executor::block_on(stays).is_ok()).unwrap());
            s.spawn(move || futures::executor::block_on(leaves));
        });
    });
    assert_eq!(finished.recv_timeout(Duration::from_secs(3)), Ok(true), "the remaining call never finished");
}

/// The runtime wakes only whoever looked at it last. A quick call that is over by then must not swallow the answer.
#[test]
fn a_quick_call_does_not_swallow_the_answer_to_a_slow_one() {
    let f = Fixture::new();
    let core = f.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    let (done, finished) = std::sync::mpsc::channel();
    let slow = core.clone();
    std::thread::spawn(move || done.send(futures::executor::block_on(section(&slow, "slow")).is_ok()).unwrap());
    std::thread::sleep(Duration::from_millis(10));
    futures::executor::block_on(core.plugin_filters("test")).unwrap();
    assert_eq!(finished.recv_timeout(Duration::from_secs(3)), Ok(true), "the slow call never finished");
}

/// Native apps poll from a pool of threads. No call may miss its wake-up.
#[test]
fn calls_from_many_threads_all_finish() {
    let f = Fixture::new();
    let core = f.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    for round in 0..40 {
        core.clear_cache().unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        for i in 0..6 {
            let (core, done) = (core.clone(), done.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(i * 7));
                let ok = futures::executor::block_on(section(&core, &format!("r{round}t{i}"))).is_ok();
                done.send((i, ok)).unwrap();
            });
        }
        let mut seen = vec![];
        for _ in 0..6 {
            match finished.recv_timeout(Duration::from_secs(3)) {
                Ok(result) => seen.push(result),
                Err(_) => panic!("round {round}: only {seen:?} finished"),
            }
        }
        assert!(seen.iter().all(|(_, ok)| *ok));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn removed_trackers_stop_their_thread() {
    let running = || {
        let tasks = fs::read_dir("/proc/self/task").unwrap();
        tasks.filter(|t| fs::read_to_string(t.as_ref().unwrap().path().join("comm")).is_ok_and(|n| n.trim() == "gone")).count()
    };
    let f = Fixture::new();
    let js = PLUGIN.to_owned();
    futures::executor::block_on(async {
        let manifest = install::unpack(&package("1.0.0", &js), &install::sha256(&package("1.0.0", &js)), "test", &"1.0.0".parse().unwrap(), f.dir.path()).unwrap();
        let store = Arc::new(Store::open(&f.dir.path().join("t.db")).unwrap());
        let net = Arc::new(Net::new(f.echo.clone(), store, manifest, None));
        let plugin = Plugin::load("gone", js, net, None).await.unwrap();
        // A new thread takes a moment to get its name.
        for _ in 0..100 {
            if running() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(running(), 1);
        drop(plugin);
    });
    for _ in 0..100 {
        if running() == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the thread still runs");
}

#[test]
fn trackers_bring_their_own_settings() {
    let f = Fixture::new();
    let settings = json!({ "settings": [{ "title": "Types", "rows": [
        { "id": "manga", "title": "Manga", "usual": true },
        { "id": "for", "title": "For", "usual": "all", "options": [{ "id": "all", "title": "All" }, { "id": "men", "title": "Men" }] },
    ] }] });
    let js = r#"export default { section: (page, id, selected, cursor, ctx) => ({ component: { type: "expandableText", text: JSON.stringify(ctx.settings.own) } }) };"#;
    publish(&f.repository(), "1.0.0", &package_with("1.0.0", js, settings));
    futures::executor::block_on(async {
        let core = f.open();
        core.install_tracker("test".into(), None).await.unwrap();
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"all","manga":true}"#);
        let set = |id: &str, value| core.change_setting(id.into(), value, Some("test".into())).unwrap();
        set("own:manga", FormValue::On { on: false });
        assert!(core.cached_section("test".into(), home(), "a".into(), HashMap::new()).is_none(), "what was made with other settings doesn't count");
        set("own:for", FormValue::Text { text: "men".into() });
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"men","manga":false}"#);
        // A plugin that no longer has an option.
        set("own:for", FormValue::Text { text: "gone".into() });
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"all","manga":false}"#);
        let form = core.settings_form(SettingsPage::Tracker, Some("test".into()), String::new()).unwrap();
        assert_eq!(form.iter().find(|s| s.title.as_deref() == Some("Types")).unwrap().rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Manga", "For"]);
    });
}

#[test]
fn data_from_a_newer_version_is_left_alone() {
    let f = Fixture::new();
    let path = f.dir.path().join("newer.db");
    drop(Store::open(&path).unwrap());
    let db = rusqlite::Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 900).unwrap();
    assert!(Store::open(&path).is_err());
    assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 900);
}

#[test]
fn plugins_name_whole_hosts_and_leave_the_apps_id_alone() {
    let parse = |id: &str, host: &str| {
        let manifest = json!({
            "formatVersion": 1, "id": id, "name": "Test", "version": "1.0.0", "minAppVersion": "0.1.0", "hosts": [host],
            "theme": { "light": "a", "dark": "a", "variants": [{ "id": "a", "name": "A", "dark": true, "colors": {} }] }
        });
        crate::trackers::manifest::Manifest::parse(&manifest.to_string()).is_ok()
    };
    assert!(parse("test", "a.example") && parse("test", "*.a.example"));
    for (id, host) in [("test", "*"), ("test", "*."), ("test", "a.*.example"), ("test", ""), (crate::all_sources::BUILT_IN, "a.example")] {
        assert!(!parse(id, host), "{id} {host}");
    }
}

#[test]
fn what_is_remembered_is_found_whatever_order_a_map_has() {
    let fixture = Fixture::new();
    let core = fixture.open();
    // Every map has an order of its own.
    let map = || (0..20).map(|i| (i.to_string(), i)).collect::<std::collections::HashMap<_, _>>();
    let key = || core.cache_key("test", "page", &(map(),)).unwrap();
    assert_eq!(key(), key());
}
