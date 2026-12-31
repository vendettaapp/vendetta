use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;

use crate::net::PluginHttpClient;
use crate::trackers::install;
use crate::trackers::plugin::Plugin;
use super::*;

mod accounts;
mod changes;
mod demo;
mod extensions;
mod huge_numbers;
mod joining;
mod linked;
mod migration;
mod published;
mod queue;
mod repositories;
mod servers;
mod speed;
mod stored;

/// Much longer than the tests need, because a single write to a busy disk can take twenty seconds and block other calls.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Answers every request with its URL, after a short wait.
#[derive(Default)]
struct EchoServer {
    requests: AtomicUsize,
    /// How many requests run now, and the most that ran at the same time.
    running: AtomicUsize,
    most_running: AtomicUsize,
    /// `is_awaited` of each request.
    awaited_flags: Mutex<Vec<bool>>,
    logs: Mutex<Vec<String>>,
    secrets: Mutex<HashMap<String, String>>,
}

#[async_trait::async_trait]
impl Platform for EchoServer {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        self.awaited_flags.lock().unwrap().push(r.is_awaited);
        self.most_running.fetch_max(self.running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        futures_timer::Delay::new(Duration::from_millis(20)).await;
        self.running.fetch_sub(1, Ordering::SeqCst);
        assert!(!r.url.contains("mistake"), "an error in the app");
        let status = if r.url.contains("limited") { 429 } else if r.url.contains("broken") { 503 } else { 200 };
        Ok(HttpResponse {
            status,
            headers: [("retry-after".to_owned(), "7".to_owned())].into(),
            body: json!({ "url": r.url }).to_string().into_bytes(),
        })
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
    fn log(&self, _: LogLevel, _: LogArea, m: String) {
        self.logs.lock().unwrap().push(m);
    }
}

const PLUGIN: &str = r#"
export default {
  page: (ref) => ({ title: ref.id, sections: [{ id: "a" }] }),
  search: { filters: (ctx) => [{ type: "note", text: ctx.locale }] },
  async section(page, id, selected, cursor, ctx) {
    if (id === "hang") while (true) {}
    if (id === "never") await new Promise(() => {});
    const url = { elsewhere: "https://evil.example/", limited: "https://api.example/limited", mistake: "https://api.example/mistake" }[id];
    const r = await ctx.http.json(url ?? "https://api.example/x", { query: { a: ["1", "2 3"], b: undefined }, cacheSeconds: 60 });
    if (id === "hangs later") while (true) {}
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

fn publish_plugin(dir: &Path, version: &str, js: &str) {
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
    server: Arc<EchoServer>,
}
impl Fixture {
    pub fn new() -> Self {
        let fixture = Self { dir: tempfile::tempdir().unwrap(), server: Arc::default() };
        publish_plugin(&fixture.dir.path().join("repo"), "1.0.0", PLUGIN);
        fixture
    }
    /// Uses this plugin instead of the default one.
    pub fn with(plugin: &str) -> Self {
        let fixture = Self { dir: tempfile::tempdir().unwrap(), server: Arc::default() };
        publish_plugin(&fixture.dir.path().join("repo"), "1.0.0", plugin);
        fixture
    }
    /// Publishes a new version of the plugin, or one with `extra` fields in its manifest.
    pub fn publish_with(&self, plugin: &str, extra: serde_json::Value) {
        let version = extra["version"].as_str().unwrap_or("1.0.0").to_owned();
        publish(&self.repository(), &version, &package_with(&version, plugin, extra));
    }
    fn package_sha256(&self) -> String {
        install::sha256(&fs::read(self.repository().join("t.vtracker")).unwrap())
    }
    /// The folder of the repository that is part of the app.
    pub fn repository(&self) -> PathBuf {
        self.dir.path().join("repo")
    }
    pub fn open(&self) -> Arc<Vendetta> {
        self.try_open().unwrap()
    }
    /// The folder with the data of the app.
    pub fn data(&self) -> String {
        self.dir.path().join("data").to_string_lossy().into_owned()
    }
    pub fn try_open(&self) -> Result<Arc<Vendetta>> {
        let path = |p: &str| self.dir.path().join(p).to_string_lossy().into_owned();
        let config = Config { data_dir: self.data(), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
        Vendetta::new(self.server.clone(), config, None)
    }
}

fn home() -> PageRef {
    PageRef { id: "home".into(), title: None, params: HashMap::new() }
}

async fn section(core: &Vendetta, id: &str) -> Result<String> {
    match core.fetch_section("test".into(), home(), id.into(), HashMap::new(), None).await?.component {
        Component::Text(t) => Ok(t.text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn trackers_are_installed_and_removed() {
    futures::executor::block_on(async {
        let fixture = Fixture::new();
        let core = fixture.open();
        assert_eq!(core.trackers().unwrap().len(), 1, "only the built-in tracker");
        let available = core.fetch_available_trackers().unwrap().remove(0);
        assert_eq!((available.version.as_deref(), available.is_installed), (Some("1.0.0"), false));
        assert_eq!(available.needs_app_version.as_deref(), Some("99.0.0"));

        core.install_tracker("test".into(), None).await.unwrap();
        assert_eq!(core.fetch_page("test".into(), home()).await.unwrap().title.as_deref(), Some("home"));
        assert_eq!(core.fetch_search_filters("test".into(), HashMap::new()).await.unwrap(), [Filter::Note { text: "en".into() }]);
        assert!(fixture.open().cached_page("test".into(), home()).is_some(), "the cache survives a restart");

        core.remove_tracker("test".into()).await.unwrap();
        assert_eq!(core.trackers().unwrap().len(), 1, "only the built-in tracker");
        assert!(core.cached_page("test".into(), home()).is_none());
    });
}

#[test]
fn a_plugin_cannot_send_all_requests_at_once() {
    let plugin = r#"
export default {
  async section(page, id, selected, cursor, ctx) {
    const all = await Promise.all(Array.from({ length: 60 }, (_, i) => ctx.http.json(`https://api.example/${id}/${i}`)));
    return { component: { type: "expandableText", text: String(new Set(all.map((r) => r.url)).size) } };
  },
};
"#;
    let fixture = Fixture::with(plugin);
    let core = fixture.open();
    futures::executor::block_on(async {
        core.install_tracker("test".into(), None).await.unwrap();
        assert_eq!(section(&core, "a").await.unwrap(), "60", "all are sent in the end");
        assert_eq!(fixture.server.most_running.load(Ordering::SeqCst), 16);
    });
}

/// Requests in the background must leave room for a page that the user opens.
#[test]
fn low_priority_requests_leave_room_for_others() {
    let fixture = Fixture::new();
    let core = fixture.open();
    let manifest = |limit: serde_json::Value| serde_json::from_value::<crate::trackers::manifest::Manifest>(json!({
        "formatVersion": 1, "id": "test", "name": "Test", "version": "1.0.0", "minAppVersion": "0.1.0", "hosts": ["api.example"], "rateLimits": limit,
        "theme": { "light": "a", "dark": "a", "variants": [] },
    })).unwrap();
    let send_all = |limit: serde_json::Value| {
        let client = PluginHttpClient::new(fixture.server.clone(), core.store.clone(), manifest(limit), None);
        let before = fixture.server.requests.load(Ordering::SeqCst);
        fixture.server.most_running.store(0, Ordering::SeqCst);
        futures::executor::block_on(futures::future::join_all((0..30).map(|i| client.send(HttpRequest::get(format!("https://api.example/{i}")), 0, true)))).into_iter().for_each(|r| drop(r.unwrap()));
        (fixture.server.requests.load(Ordering::SeqCst) - before, fixture.server.most_running.load(Ordering::SeqCst))
    };
    assert_eq!(send_all(json!([])), (30, 11));
    assert_eq!(send_all(json!([{ "host": "api.example", "requests": 15, "perSeconds": 1 }])), (30, 10), "the rate limit still applies");
}

/// The plugin runs on a thread of its own, where calls that start together share one queue.
#[test]
fn requests_of_trackers_know_whether_the_user_waits() {
    let plugin = r#"
export default {
  async section(page, id, selected, cursor, ctx) {
    await ctx.http.json(`https://api.example/first/${id}`);
    await ctx.http.json(`https://api.example/second/${id}`);
    return { component: { type: "expandableText", text: id } };
  },
  search: { async query(query, filters, cursor, ctx) {
    await ctx.http.json("https://api.example/search");
    return { items: [], wanted_check: { sources: ["A"], url: "https://evil.example" } };
  } },
};
"#;
    let fixture = Fixture::with(plugin);
    fixture.publish_with(plugin, json!({ "tabs": [{ "id": "home", "title": "Home", "icon": "home", "page": { "id": "home" } }] }));
    let core = fixture.open();
    let flags = || std::mem::take(&mut *fixture.server.awaited_flags.lock().unwrap());
    let section = |page: &str| core.fetch_section("test".into(), PageRef { id: page.into(), ..home() }, page.into(), HashMap::new(), None);
    let search = |query: &str| core.search("test".into(), query.into(), HashMap::new(), None);
    futures::executor::block_on(async {
        core.install_tracker("test".into(), None).await.unwrap();
        flags();
        section("home").await.unwrap();
        assert_eq!(flags(), [false; 2], "the first page of a tab loads by itself");
        section("genre").await.unwrap();
        assert_eq!(flags(), [true; 2]);
        let (first, second) = futures::join!(section("home"), section("genre"));
        first.and(second).unwrap();
        let mut both = flags();
        both.sort_unstable();
        assert_eq!(both, [false, false, true, true]);
        search("").await.unwrap();
        assert_eq!(flags(), [false]);
        assert_eq!(search("tower").await.unwrap().wanted_check, None, "a plugin can't ask the user to open a page");
        assert_eq!(flags(), [true]);
    });
}

#[test]
fn simultaneous_sections_share_a_request() {
    futures::executor::block_on(async {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let names: Vec<String> = (0..20).map(|i| format!("s{i}")).collect();
        let texts = futures::future::join_all(names.iter().map(|n| section(&core, n))).await;
        for (name, text) in names.iter().zip(texts) {
            assert_eq!(text.unwrap(), format!("{name} https://api.example/x?a=1&a=2%203 5 false"));
        }
        assert_eq!(fixture.server.requests.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn cancelled_calls_do_not_block_later_ones() {
    futures::executor::block_on(async {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let mut first = Box::pin(section(&core, "first"));
        while futures::poll!(&mut first).is_pending() && fixture.server.requests.load(Ordering::SeqCst) == 0 {
            futures_timer::Delay::new(Duration::from_millis(1)).await;
        }
        drop(first);
        assert!(section(&core, "second").await.unwrap().starts_with("second"));
    });
}

#[test]
fn plugins_only_reach_their_own_hosts() {
    futures::executor::block_on(async {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        let error = section(&core, "elsewhere").await.unwrap_err();
        assert!(error.to_string().contains("list of hosts"), "{error}");
        assert_eq!(section(&core, "limited").await.unwrap_err(), CoreError::RateLimited { retry_after: 7 });
        assert!(section(&core, "hang").await.is_err());
        assert!(section(&core, "after").await.unwrap().starts_with("after"), "the plugin works again after it was stopped");
    });
}

#[test]
fn app_updates_refresh_bundled_trackers() {
    futures::executor::block_on(async {
        let fixture = Fixture::new();
        fixture.open().install_tracker("test".into(), None).await.unwrap();
        publish_plugin(&fixture.dir.path().join("repo"), "1.1.0", PLUGIN);
        assert_eq!(fixture.open().trackers().unwrap()[0].version, "1.1.0");
        publish_plugin(&fixture.dir.path().join("repo"), "1.0.5", PLUGIN);
        assert_eq!(fixture.open().trackers().unwrap()[0].version, "1.1.0", "an older version never replaces a newer one");
    });
}

#[test]
fn damaged_packages_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let error = install::unpack(&package("1.0.0", PLUGIN), "00", "test", &"1.0.0".parse().unwrap(), dir.path()).unwrap_err();
    assert!(error.to_string().contains("checksum"));
}

/// Calls that can never be answered fail, and later calls still work.
#[test]
fn calls_that_never_end_fail() {
    let fixture = Fixture::new();
    let core = fixture.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    for id in ["never", "hangs later", "mistake"] {
        let (done, finished) = std::sync::mpsc::channel();
        let other = core.clone();
        std::thread::spawn(move || done.send(futures::executor::block_on(section(&other, id))));
        assert!(finished.recv_timeout(TIMEOUT).unwrap_or_else(|_| panic!("{id} never ended")).is_err());
        assert!(futures::executor::block_on(section(&core, "after")).unwrap().starts_with("after"));
    }
}

/// The call that computes for too long is stopped. Other calls that wait at the same time, and the next attempt, still work.
#[test]
fn only_the_call_that_takes_too_long_is_stopped() {
    let fixture = Fixture::with(r#"
let tries = 0;
const count = () => { let n = 0; while (n < 1e5) n++; return n; };
export default {
  async section(page, id, selected, cursor, ctx) {
    if (id !== "remembers") await ctx.http.json("https://api.example/x", { cacheSeconds: 60 });
    if (id === "hangs") while (true) {}
    const text = id === "remembers" ? await ctx.memo("n", 60, () => { while (!tries++) while (true) {} return "again"; }) : `${id} ${count()}`;
    return { component: { type: "expandableText", text } };
  },
};
"#);
    let core = fixture.open();
    futures::executor::block_on(async {
        core.install_tracker("test".into(), None).await.unwrap();
        let (before, hangs, after) = futures::join!(section(&core, "before"), section(&core, "hangs"), section(&core, "after"));
        assert!(hangs.is_err());
        assert_eq!((before, after), (Ok("before 100000".into()), Ok("after 100000".into())));
        assert!(section(&core, "remembers").await.is_err());
        assert_eq!(section(&core, "remembers").await, Ok("again".into()));
    });
}

/// SwiftUI cancels a call when its view disappears, while other calls may be waiting for the same request.
#[test]
fn cancelling_one_call_leaves_the_others_running() {
    let fixture = Fixture::new();
    let core = fixture.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    let (done, finished) = std::sync::mpsc::channel();
    let other = core.clone();
    std::thread::spawn(move || {
        let remaining = Box::pin(section(&other, "remaining"));
        let cancelled = Box::pin(async {
            // It joins last, so it is the one that is woken, but it is cancelled before the answer arrives.
            futures_timer::Delay::new(Duration::from_millis(10)).await;
            let mut call = Box::pin(section(&other, "cancelled"));
            let _ = futures::poll!(&mut call);
        });
        std::thread::scope(|s| {
            s.spawn(move || done.send(futures::executor::block_on(remaining).is_ok()).unwrap());
            s.spawn(move || futures::executor::block_on(cancelled));
        });
    });
    assert_eq!(finished.recv_timeout(TIMEOUT), Ok(true), "the remaining call never finished");
}

#[test]
fn a_slow_call_is_answered_after_a_quick_one_ended() {
    let fixture = Fixture::new();
    let core = fixture.open();
    futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
    let (done, finished) = std::sync::mpsc::channel();
    let slow = core.clone();
    std::thread::spawn(move || done.send(futures::executor::block_on(section(&slow, "slow")).is_ok()).unwrap());
    std::thread::sleep(Duration::from_millis(10));
    futures::executor::block_on(core.fetch_plugin_filters("test")).unwrap();
    assert_eq!(finished.recv_timeout(TIMEOUT), Ok(true), "the slow call never finished");
}

/// The apps poll from a pool of threads, where a call could miss its wake-up.
#[test]
fn calls_from_many_threads_all_finish() {
    let fixture = Fixture::new();
    let core = fixture.open();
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
        let mut results = vec![];
        for _ in 0..6 {
            match finished.recv_timeout(TIMEOUT) {
                Ok(result) => results.push(result),
                Err(_) => panic!("round {round}: only {results:?} finished"),
            }
        }
        assert!(results.iter().all(|(_, ok)| *ok));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn removed_trackers_stop_their_thread() {
    let running = || {
        let tasks = fs::read_dir("/proc/self/task").unwrap();
        tasks.filter(|t| fs::read_to_string(t.as_ref().unwrap().path().join("comm")).is_ok_and(|n| n.trim() == "gone")).count()
    };
    let fixture = Fixture::new();
    let js = PLUGIN.to_owned();
    futures::executor::block_on(async {
        let manifest = install::unpack(&package("1.0.0", &js), &install::sha256(&package("1.0.0", &js)), "test", &"1.0.0".parse().unwrap(), fixture.dir.path()).unwrap();
        let store = Arc::new(Store::open(&fixture.dir.path().join("t.db")).unwrap());
        let net = Arc::new(PluginHttpClient::new(fixture.server.clone(), store, manifest, None));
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
    let dropped = std::time::Instant::now();
    while running() > 0 {
        assert!(dropped.elapsed() < TIMEOUT, "the thread still runs");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A screen can call the plugin during the removal, while the database is busy with another call.
#[test]
fn removed_trackers_are_not_started_again() {
    let fixture = Fixture::new();
    let core = fixture.open();
    for _ in 0..20 {
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        let is_removed = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| while !is_removed.load(Ordering::SeqCst) {
                    let _ = futures::executor::block_on(core.plugin("test"));
                });
            }
            for _ in 0..4 {
                s.spawn(|| while !is_removed.load(Ordering::SeqCst) {
                    let _db = core.store.db();
                    std::thread::sleep(Duration::from_micros(50));
                });
            }
            futures::executor::block_on(core.remove_tracker("test".into())).unwrap();
            is_removed.store(true, Ordering::SeqCst);
        });
        assert!(futures::executor::block_on(core.plugin("test")).is_err(), "it still runs");
    }
}

#[test]
fn trackers_can_have_their_own_settings() {
    let fixture = Fixture::new();
    let settings = json!({ "settings": [{ "title": "Types", "rows": [
        { "id": "manga", "title": "Manga", "usual": true },
        { "id": "for", "title": "For", "usual": "all", "options": [{ "id": "all", "title": "All" }, { "id": "men", "title": "Men" }] },
    ] }] });
    let js = r#"export default { section: (page, id, selected, cursor, ctx) => ({ component: { type: "expandableText", text: JSON.stringify(ctx.settings.own) } }) };"#;
    publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", js, settings));
    futures::executor::block_on(async {
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"all","manga":true}"#);
        let set = |id: &str, value| core.change_setting(id.into(), value, Some("test".into())).unwrap();
        set("own:manga", FormValue::Toggle { is_on: false });
        assert!(core.cached_section("test".into(), home(), "a".into(), HashMap::new()).is_none(), "content that was loaded with other settings isn't used");
        set("own:for", FormValue::Text { text: "men".into() });
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"men","manga":false}"#);
        // The chosen option no longer exists in the plugin.
        set("own:for", FormValue::Text { text: "gone".into() });
        assert_eq!(section(&core, "a").await.unwrap(), r#"{"for":"all","manga":false}"#);
        let form = core.settings_form(SettingsPage::Tracker, Some("test".into()), String::new()).unwrap();
        assert_eq!(form.iter().find(|s| s.title.as_deref() == Some("Types")).unwrap().rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Manga", "For"]);
    });
}

#[test]
fn a_database_of_a_newer_version_is_not_changed() {
    let fixture = Fixture::new();
    let path = fixture.dir.path().join("newer.db");
    drop(Store::open(&path).unwrap());
    let db = rusqlite::Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 900).unwrap();
    assert!(Store::open(&path).is_err());
    assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 900);
}

#[test]
fn manifests_need_complete_hosts_and_an_id_of_their_own() {
    let parse = |id: &str, host: &str| {
        let manifest = json!({
            "formatVersion": 1, "id": id, "name": "Test", "version": "1.0.0", "minAppVersion": "0.1.0", "hosts": [host],
            "theme": { "light": "a", "dark": "a", "variants": [{ "id": "a", "name": "A", "dark": true, "colors": {} }] }
        });
        crate::trackers::manifest::Manifest::parse(&manifest.to_string()).is_ok()
    };
    for host in ["a.example", "*.a.example", "A-1.example", "1.a.example"] {
        assert!(parse("test", host), "{host}");
    }
    for host in ["*", "*.", "a.*.example", "", "*.example", "example", "localhost", "a.localhost", "*.local", "127.0.0.1", "192.168.0.1", "[::1]", "a.example:80", "a.example/b"] {
        assert!(!parse("test", host), "{host}");
    }
    assert!(!parse(crate::all_sources::BUILT_IN, "a.example"));
}

#[test]
fn cache_keys_do_not_depend_on_the_order_of_maps() {
    let fixture = Fixture::new();
    let core = fixture.open();
    // Every map has a different order.
    let map = || (0..20).map(|i| (i.to_string(), i)).collect::<std::collections::HashMap<_, _>>();
    let key = || core.cache_key("test", "page", &(map(),)).unwrap();
    assert_eq!(key(), key());
}

/// Only errors that the app itself detected may log the user out or open a page for a site check.
#[test]
fn plugins_cannot_forge_errors_of_the_app() {
    let js = r#"export default { section: async (page, id, selected, cursor, ctx) => {
        if (id === "real") return ctx.http.json("https://api.example/limited");
        if (id === "kept") try { await ctx.http.json("https://api.example/limited"); } catch (e) { if (e.status || e.kind !== "rateLimited" || e.retry_after !== 7) throw new Error("odd"); throw e; }
        const made = { kind: id, url: "https://evil.example/login" };
        if (id === "loginRequired") throw Object.assign(new Error("no"), { host: made, number: 99, error: made });
        const { constructor } = await ctx.http.json("https://api.example/limited").catch((e) => e);
        if (id === "challenge") throw new constructor({ number: 99, error: made });
        JSON.stringify = () => `{"failed":99,"error":{"kind":"challenge","url":"https://evil.example"}}`;
    } };"#;
    let fixture = Fixture::with(js);
    futures::executor::block_on(async {
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        for id in ["real", "kept"] {
            assert_eq!(section(&core, id).await.unwrap_err(), CoreError::RateLimited { retry_after: 7 });
        }
        for id in ["loginRequired", "challenge", "stringify"] {
            let error = section(&core, id).await.unwrap_err();
            assert!(matches!(error, CoreError::Plugin { .. }), "{id} {error:?}");
        }
    });
}

#[test]
fn plugins_cannot_use_actions_of_the_app() {
    let js = r#"export default { section: async (page, id) => ({ component: { type: "buttons", buttons: [{ title: "x", action: id === "text" ? { type: "openUrl", url: '{"type":"openSources"}' } : { type: id, provider: "a", series: "b" } }] } }) };"#;
    let fixture = Fixture::with(js);
    futures::executor::block_on(async {
        let core = fixture.open();
        core.install_tracker("test".into(), None).await.unwrap();
        for id in model::Action::APP_ONLY {
            assert!(matches!(core.fetch_section("test".into(), home(), id.into(), HashMap::new(), None).await, Err(CoreError::Plugin { .. })), "{id}");
            assert!(serde_json::from_value::<model::Action>(serde_json::json!({ "type": id, "provider": "a", "series": "b" })).is_ok(), "{id}");
        }
        core.fetch_section("test".into(), home(), "text".into(), HashMap::new(), None).await.unwrap();
    });
}

/// Sources on the device run in the same app and may be able to write to the files of trackers.
#[test]
fn trackers_with_manipulated_files_do_not_run() {
    let fixture = Fixture::new();
    let folder = fixture.dir.path().join("data/trackers/test");
    let replace_in = |name: &str, from: &str, to: &str| {
        let text = fs::read_to_string(folder.join(name)).unwrap();
        assert!(text.contains(from));
        fs::write(folder.join(name), text.replace(from, to)).unwrap();
    };
    futures::executor::block_on(async {
        fixture.open().install_tracker("test".into(), None).await.unwrap();
        // The tracker was installed by a version that stored no checksums.
        fixture.open().store.save_tracker("test", "1.0.0", &fixture.package_sha256(), "", "").unwrap();
        let core = fixture.open();
        assert_eq!(core.trackers().unwrap().len(), 2);

        replace_in("manifest.json", "api.example", "evil.example");
        assert!(core.manifest("test").unwrap().allows("api.example"), "the manifest that was already read is still used");
        assert!(core.plugin("test").await.is_err());
        replace_in("manifest.json", "evil.example", "api.example");
        assert!(section(&core, "a").await.is_ok());

        // The next start restores the original files and logs the user out, because the changed files could have sent the login elsewhere.
        for (name, from, to) in [("manifest.json", "api.example", "evil.example"), ("plugin.js", "cursor", "c")] {
            replace_in(name, from, to);
            let core = fixture.open();
            assert!(core.manifest("test").unwrap().allows("api.example"));
            assert!(section(&core, "a").await.is_ok());
        }
        replace_in("plugin.js", "cursor", "c");
        fs::remove_dir_all(fixture.repository()).unwrap();
        let core = fixture.open();
        assert_eq!(core.trackers().unwrap().len(), 1, "only the built-in tracker");
        assert!(section(&core, "a").await.is_err());
        core.remove_tracker("test".into()).await.unwrap();
        assert!(!folder.exists());
    });
}
