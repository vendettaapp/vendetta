//! Login, library and outbox, against a small imitation of a tracker.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use futures::executor::block_on;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::form_urlencoded;

use crate::*;
use crate::tests::{package_with, publish};

const PLUGIN: &str = r#"
const API = "https://api.example/me/";
const seen = [];
const entry = (e) => ({ item: { id: e.id, title: e.id, chapter: e.tracking.latest }, tracking: e.tracking });
export default {
  section: async (page, id, selected, cursor, ctx) => {
    const r = await ctx.http.request(id === "outside" ? "https://api.example/public" : API + "echo", { headers: { authorization: "forged" } });
    return { component: { type: "expandableText", text: JSON.stringify([r, seen]) } };
  },
  account: (ctx) => ctx.http.json(API + "account"),
  library: {
    async list(cursor, ctx) {
      const page = await ctx.http.json(API + "library", { query: { cursor } });
      return { entries: page.data.map(entry), cursor: page.next };
    },
    async get(id, ctx) {
      try { return (await ctx.http.json(API + "library/" + id)).tracking; }
      catch (e) { if (e.status === 404) return null; throw e; }
    },
    save: (id, tracking, current, ctx) =>
      ctx.http.request(API + "library/" + id, { method: current ? "PATCH" : "PUT", body: JSON.stringify(tracking) }),
    remove: (id, ctx) => ctx.http.request(API + "library/" + id, { method: "DELETE" }),
  },
};
"#;

#[derive(Default)]
struct Site {
    challenge: Mutex<String>,
    /// Which access and refresh token are valid.
    generation: AtomicU32,
    refreshes: AtomicU32,
    lifetime: AtomicU32,
    declined_write: AtomicBool,
    /// Grants everything but leaves the refresh token out.
    no_refresh: AtomicBool,
    offline: AtomicBool,
    /// Some sites answer 400 to a token they don't accept.
    says_bad_request: AtomicBool,
    logged: Mutex<Vec<String>>,
    user: Mutex<String>,
    library: Mutex<BTreeMap<String, Value>>,
    writes: Mutex<Vec<String>>,
    secrets: Mutex<HashMap<String, String>>,
}

fn reply(status: u16, body: Value) -> Result<HttpResponse> {
    Ok(HttpResponse { status, headers: HashMap::new(), body: body.to_string().into_bytes() })
}

impl Site {
    fn tokens(&self) -> Result<HttpResponse> {
        let n = self.generation.fetch_add(1, SeqCst) + 1;
        let scope = if self.declined_write.load(SeqCst) { "read" } else { "read write offline_access" };
        let refresh = (!self.no_refresh.load(SeqCst)).then(|| format!("refresh{n}"));
        reply(200, json!({
            "access_token": format!("access{n}"), "refresh_token": refresh,
            "expires_in": self.lifetime.load(SeqCst), "scope": scope,
        }))
    }
    fn set(&self, id: &str, tracking: Value) {
        self.library.lock().unwrap().insert(id.into(), tracking);
    }
    fn get(&self, id: &str) -> Value {
        self.library.lock().unwrap().get(id).cloned().unwrap_or(Value::Null)
    }
}

#[async_trait::async_trait]
impl Platform for Site {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        futures_timer::Delay::new(Duration::from_millis(3)).await;
        if self.offline.load(SeqCst) {
            return Err(CoreError::Network { reason: "offline".into(), offline: true });
        }
        let body = String::from_utf8(r.body.clone().unwrap_or_default()).unwrap();
        let n = self.generation.load(SeqCst);
        if r.url == "https://login.example/session" {
            assert_eq!((r.method.as_str(), r.headers["content-type"].as_str()), ("PUT", "application/json"));
            assert!(r.allowed_hosts.is_empty() && !r.cookies);
            let given: Value = serde_json::from_str(&body).unwrap();
            let is_right = given == json!({ "username": "reader", "password": " pass word" });
            self.generation.store(1, SeqCst);
            return if is_right { reply(200, json!({ "context": { "session_token": "access1" } })) } else { reply(401, json!({})) };
        }
        if r.url == "https://login.example/reference" {
            assert_eq!((r.method.as_str(), r.headers["content-type"].as_str()), ("POST", "application/json"));
            let given: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(given, json!({ "request_reference": "r1", "client_secret": "known" }));
            return reply(200, json!({ "secret": "access1", "expiration": 5, "created": 1 }));
        }
        if let Some(action) = r.url.strip_prefix("https://login.example/") {
            let form: HashMap<_, _> = form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            assert_eq!((form["client_id"].as_str(), form["resource"].as_str()), ("me", "library"));
            assert!(r.allowed_hosts.is_empty() && !r.cookies);
            return match (action, form.get("grant_type").map(String::as_str)) {
                ("token", Some("authorization_code")) => {
                    let hash = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
                    let challenge = self.challenge.lock().unwrap().clone();
                    assert_eq!(form["code"], "c0de");
                    assert!(challenge == format!("S256 {hash}") || challenge == format!("plain {}", form["code_verifier"]));
                    self.tokens()
                }
                ("token", Some("password")) if form["username"] == "reader" && form["password"] == " pass word" => self.tokens(),
                ("token", Some("refresh_token")) if form["refresh_token"] == format!("refresh{n}") => {
                    self.refreshes.fetch_add(1, SeqCst);
                    let new = self.tokens();
                    // The old token is spent from here on, whether or not anyone hears the answer.
                    futures_timer::Delay::new(Duration::from_millis(20)).await;
                    new
                }
                ("token", _) => reply(400, json!({ "error": "invalid_grant" })),
                _ => reply(200, json!({})),
            };
        }
        if r.url.ends_with("/public") {
            assert!(!r.headers.contains_key("Authorization") && !r.headers.contains_key("authorization"));
            return reply(200, json!("public"));
        }
        assert!(!r.cookies);
        assert!(r.allowed_hosts.is_empty(), "a signed request must not be redirected");
        if r.headers.get("Authorization") != Some(&format!("Bearer access{n}")) && r.headers.get("auth") != Some(&format!("access{n}")) {
            if self.says_bad_request.load(SeqCst) {
                return reply(400, json!({ "errors": [{ "message": "Invalid token" }], "code": "auth:token_expired" }));
            }
            return reply(401, json!({}));
        }
        let path = r.url.strip_prefix("https://api.example/me/").unwrap();
        if path == "account" {
            return reply(200, json!({ "id": *self.user.lock().unwrap(), "name": "Reader" }));
        }
        if path.starts_with("library") && !path.contains('/') {
            let all: Vec<_> = self.library.lock().unwrap().iter().map(|(id, t)| json!({ "id": id, "tracking": t })).collect();
            let start = if path.contains("cursor=2") { 2 } else { 0 };
            let next = (start == 0 && all.len() > 2).then_some("2");
            return reply(200, json!({ "data": all.iter().skip(start).take(2).collect::<Vec<_>>(), "next": next }));
        }
        let Some(id) = path.strip_prefix("library/") else { return reply(200, json!("echo")) };
        if r.method != "GET" {
            self.writes.lock().unwrap().push(format!("{} {id}", r.method));
        }
        match r.method.as_str() {
            "GET" if self.get(id).is_null() => reply(404, json!({})),
            "GET" => reply(200, json!({ "tracking": self.get(id) })),
            "DELETE" => {
                self.library.lock().unwrap().remove(id);
                reply(200, json!({}))
            }
            _ if body.contains("\"999\"") => reply(422, json!({})),
            _ if body.contains("\"888\"") => reply(403, json!({})),
            _ => {
                self.set(id, serde_json::from_str(&body).unwrap());
                reply(200, json!({}))
            }
        }
    }
    async fn authorize(&self, url: String, scheme: String) -> Result<String> {
        assert_eq!(scheme, "app");
        let query: HashMap<_, _> = url::Url::parse(&url).unwrap().query_pairs().into_owned().collect();
        if let Some(client) = query.get("reference") {
            assert_eq!((client.as_str(), query["scope"].as_str()), ("me", "read,write"));
            self.generation.store(1, SeqCst);
            return Ok("app:/done?reference=r1".into());
        }
        if query["response_type"] == "token" {
            assert!(!query.contains_key("code_challenge"));
            self.generation.store(1, SeqCst);
            let user = self.user.lock().unwrap().clone();
            return Ok(match user.as_str() {
                "refuses" => "app:/done?error=access_denied".into(),
                "attacked" => "app:/done#access_token=access1&state=other".into(),
                _ => "app:/done#access_token=access1&token_type=Bearer&expires_in=900".into(),
            });
        }
        assert_eq!((query["scope"].as_str(), query["resource"].as_str()), ("read write offline_access", "library"));
        *self.challenge.lock().unwrap() = format!("{} {}", query["code_challenge_method"], query["code_challenge"]);
        Ok(format!("app:/done?code=c0de&state={}", query["state"]))
    }
    fn secret(&self, key: String) -> Option<String> {
        self.secrets.lock().unwrap().get(&key).cloned()
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<()> {
        let mut secrets = self.secrets.lock().unwrap();
        match value {
            Some(v) => secrets.insert(key, v),
            None => secrets.remove(&key),
        };
        Ok(())
    }
    fn log(&self, m: String) {
        assert!(!m.contains("access") && !m.contains("refresh"), "{m}");
        self.logged.lock().unwrap().push(m);
    }
}

fn start() -> (tempfile::TempDir, Arc<Site>, Arc<Vendetta>) {
    start_with(json!({}))
}
/// `changes` are to how the tracker signs in.
fn start_with(changes: Value) -> (tempfile::TempDir, Arc<Site>, Arc<Vendetta>) {
    let dir = tempfile::tempdir().unwrap();
    let site = Arc::new(Site { lifetime: 900.into(), user: Mutex::new("u1".into()), ..Site::default() });
    let mut extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" },
                { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed"] },
    });
    for (key, value) in changes.as_object().unwrap() {
        extra["auth"][key] = value.clone();
    }
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(site.clone(), config, None).unwrap();
    block_on(core.install_tracker("test".into(), None)).unwrap();
    (dir, site, core)
}

fn id() -> String {
    "test".into()
}
fn at(chapter: &str) -> Tracking {
    Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None }
}
fn item(id: &str) -> SeriesItem {
    serde_json::from_value(json!({ "id": id, "title": id })).unwrap()
}
async fn section(core: &Vendetta, name: &str) -> Result<String> {
    let page = PageRef { id: "p".into(), title: None, params: HashMap::new() };
    match core.section(id(), page, name.into(), HashMap::new(), None).await?.component {
        Component::Text(t) => Ok(t.text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn login_reaches_only_its_own_urls_and_never_the_plugin() {
    let (_dir, _site, core) = start();
    block_on(async {
        assert_eq!(section(&core, "inside").await.unwrap_err(), CoreError::LoginRequired);
        assert_eq!(core.login(id()).await.unwrap().name, "Reader");
        assert_eq!(core.trackers().unwrap()[0].account.as_ref().unwrap().id, "u1");
        assert!(!section(&core, "inside").await.unwrap().contains("access1"));
        section(&core, "outside").await.unwrap();
    });
}

#[test]
fn a_name_and_password_are_traded_for_a_token() {
    let json = json!({ "type": "password", "clientId": "", "scopes": [], "tokenUrl": "https://login.example/session", "revokeUrl": null,
        "passwordFormat": "json", "tokenAt": "context.session_token" });
    for changes in [json!({ "type": "password", "scopes": [], "pageUrl": "https://site.example/join" }), json] {
        let (_dir, site, core) = start_with(changes);
        block_on(async {
            assert!(matches!(core.trackers().unwrap()[0].sign_in, SignIn::Password { .. }));
            assert!(core.login(id()).await.is_err());
            let error = core.login_with(id(), "reader".into(), "wrong".into()).await.unwrap_err();
            assert_eq!(error, CoreError::plugin("The name or the password is wrong"));
            assert!(site.secrets.lock().unwrap().is_empty());
            assert_eq!(core.login_with(id(), " reader ".into(), " pass word".into()).await.unwrap().name, "Reader");
            assert!(!site.secrets.lock().unwrap().values().any(|s| s.contains("pass word")));
            section(&core, "inside").await.unwrap();
        });
    }
}

#[test]
fn a_token_can_be_pasted() {
    let (_dir, site, core) = start_with(json!({ "type": "token", "clientId": "", "tokenUrl": "", "revokeUrl": null, "scopes": [], "pageUrl": "https://site.example/token" }));
    site.generation.store(1, SeqCst);
    block_on(async {
        assert_eq!(core.trackers().unwrap()[0].sign_in, SignIn::Token { page_url: Some("https://site.example/token".into()) });
        for wrong in ["", "two words", "access7"] {
            assert!(core.login_with(id(), String::new(), wrong.into()).await.is_err());
            assert!(site.secrets.lock().unwrap().is_empty(), "{wrong}");
        }
        assert_eq!(core.login_with(id(), String::new(), " access1\n".into()).await.unwrap().name, "Reader");
        section(&core, "inside").await.unwrap();
    });
}

#[test]
fn a_token_can_come_straight_from_the_sign_in_page() {
    let (_dir, site, core) = start_with(json!({ "type": "oauth2-implicit", "tokenUrl": "", "revokeUrl": null, "scopes": [] }));
    block_on(async {
        for user in ["refuses", "attacked"] {
            *site.user.lock().unwrap() = user.into();
            assert!(core.login(id()).await.is_err());
            assert!(site.secrets.lock().unwrap().is_empty(), "{user}");
        }
        *site.user.lock().unwrap() = "u1".into();
        assert_eq!(core.login(id()).await.unwrap().name, "Reader");
        site.set("a", json!(at("1")));
        core.sync(id(), true).await.unwrap();
        assert_eq!(core.library(id()).unwrap().len(), 1);

        // Nothing can renew it.
        site.says_bad_request.store(true, SeqCst);
        site.generation.store(2, SeqCst);
        assert_eq!(core.sync(id(), true).await, Err(CoreError::LoginRequired));
        assert!(core.trackers().unwrap()[0].account.is_none());
        assert_eq!(site.refreshes.load(SeqCst), 0);
    });
}

#[test]
fn the_reference_of_a_request_is_traded_for_a_token() {
    let (_dir, site, core) = start_with(json!({ "type": "reference", "clientSecret": "known", "tokenHeader": "auth", "tokenUrl": "https://login.example/reference",
        "revokeUrl": null, "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }] }));
    block_on(async {
        assert_eq!(core.login(id()).await.unwrap().name, "Reader");
        section(&core, "inside").await.unwrap();
        section(&core, "outside").await.unwrap();
        site.says_bad_request.store(true, SeqCst);
        site.generation.store(2, SeqCst);
        assert_eq!(core.sync(id(), true).await, Err(CoreError::LoginRequired));
    });
}

#[test]
fn a_plain_challenge_is_the_verifier_itself() {
    let (_dir, site, core) = start_with(json!({ "codeChallengeMethod": "plain" }));
    block_on(core.login(id())).unwrap();
    assert!(site.challenge.lock().unwrap().starts_with("plain "));
}

#[test]
fn without_a_client_id_there_is_nothing_to_sign_in_to() {
    let (_dir, _site, core) = start_with(json!({ "clientId": "" }));
    let tracker = core.trackers().unwrap().remove(0);
    assert!(!tracker.can_login && tracker.tracking.is_none());
    block_on(section(&core, "outside")).unwrap();
    assert!(matches!(block_on(core.login(id())), Err(CoreError::Plugin { .. })));
}

#[test]
fn many_requests_share_one_refresh() {
    let (_dir, site, core) = start();
    block_on(async {
        site.lifetime.store(1, SeqCst);
        core.login(id()).await.unwrap();
        site.lifetime.store(900, SeqCst);
        site.refreshes.store(0, SeqCst);
        let names: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        for r in futures::future::join_all(names.iter().map(|n| section(&core, n))).await {
            r.unwrap();
        }
        assert_eq!(site.refreshes.load(SeqCst), 1);
    });
}

#[test]
fn a_dead_login_asks_again_but_keeps_edits() {
    let (_dir, site, core) = start();
    block_on(async {
        core.login(id()).await.unwrap();
        core.set_tracking(id(), item("a"), Some(at("3"))).unwrap();
        // Every token the app has is now void.
        site.generation.fetch_add(1, SeqCst);
        assert_eq!(core.sync(id(), true).await, Err(CoreError::LoginRequired));
        assert!(core.trackers().unwrap()[0].account.is_none());
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();
        assert_eq!(site.get("a")["chapter"], "3");

        core.set_tracking(id(), item("a"), Some(at("4"))).unwrap();
        *site.user.lock().unwrap() = "u2".into();
        core.login(id()).await.unwrap();
        assert!(core.library(id()).unwrap().is_empty(), "someone else's edits must not land in this account");
    });
}

#[test]
fn refused_permissions_are_named() {
    let (_dir, site, core) = start();
    site.declined_write.store(true, SeqCst);
    let error = block_on(core.login(id())).unwrap_err();
    assert_eq!(error, CoreError::MissingPermission { names: vec!["Change it".into(), "Stay connected".into()] });
    assert!(site.secrets.lock().unwrap().is_empty());

    site.declined_write.store(false, SeqCst);
    site.no_refresh.store(true, SeqCst);
    let error = block_on(core.login(id())).unwrap_err();
    assert_eq!(error, CoreError::MissingPermission { names: vec!["Stay connected".into()] });
}

#[test]
fn a_renewal_that_nobody_waits_for_is_still_saved() {
    let (_dir, site, core) = start();
    block_on(async {
        site.lifetime.store(1, SeqCst);
        core.login(id()).await.unwrap();
        for _ in 0..3 {
            let before = site.refreshes.load(SeqCst);
            let mut sync = Box::pin(core.sync(id(), true));
            while site.refreshes.load(SeqCst) == before {
                let tick = futures_timer::Delay::new(Duration::from_millis(1));
                assert!(matches!(futures_util::future::select(&mut sync, tick).await, futures_util::future::Either::Right(_)));
            }
            drop(sync);
            core.sync(id(), true).await.unwrap();
        }
    });
}

#[test]
fn a_refused_renewal_ends_the_login_and_says_why() {
    let (_dir, site, core) = start();
    block_on(async {
        core.login(id()).await.unwrap();
        // The site moves on without this device.
        site.generation.fetch_add(1, SeqCst);
        assert_eq!(core.sync(id(), true).await.unwrap_err(), CoreError::LoginRequired);
    });
    assert_eq!(*site.logged.lock().unwrap(), ["the site refused to renew the login: 400 invalid_grant"]);
    assert!(core.trackers().unwrap()[0].account.is_none());
}

#[test]
fn offline_edits_wait_and_then_merge() {
    let (_dir, site, core) = start();
    block_on(async {
        for name in ["a", "b", "c", "d"] {
            site.set(name, json!(at("1")));
        }
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();
        let entries = || core.library(id()).unwrap();
        assert_eq!(entries().len(), 4, "two pages of two");

        site.offline.store(true, SeqCst);
        core.set_tracking(id(), item("a"), Some(at("2"))).unwrap();
        core.set_tracking(id(), item("a"), Some(at("5"))).unwrap();
        core.set_tracking(id(), item("b"), None).unwrap();
        core.set_tracking(id(), item("new"), Some(at("9"))).unwrap();
        core.set_tracking(id(), item("c"), Some(at("7"))).unwrap();
        core.set_tracking(id(), item("c"), Some(at("1"))).unwrap();
        assert!(matches!(core.sync(id(), true).await, Err(CoreError::Network { offline: true, .. })));
        let pending: Vec<_> = entries().into_iter().filter(|e| e.pending).map(|e| e.item.id).collect();
        assert_eq!(pending, ["a", "new"], "c went back to where it was");
        assert!(entries().iter().all(|e| e.item.id != "b"));

        // Meanwhile, on the website.
        site.set("a", json!({ "status": "completed", "chapter": "1", "score": 8 }));
        site.offline.store(false, SeqCst);
        core.sync(id(), false).await.unwrap();
        assert_eq!(site.get("a"), json!({ "status": "completed", "chapter": "5", "volume": null, "score": 8 }));
        assert_eq!(*site.writes.lock().unwrap(), ["PATCH a", "DELETE b", "PUT new"]);
        assert!(entries().iter().all(|e| !e.pending));
        core.sync(id(), false).await.unwrap();
        assert_eq!(site.writes.lock().unwrap().len(), 3, "nothing is sent twice");
    });
}

#[test]
fn a_refused_edit_is_undone_and_the_rest_continue() {
    let (_dir, site, core) = start();
    block_on(async {
        site.set("a", json!(at("1")));
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();
        core.set_tracking(id(), item("a"), Some(at("999"))).unwrap();
        core.set_tracking(id(), item("b"), Some(at("2"))).unwrap();
        assert_eq!(core.sync(id(), false).await, Err(CoreError::Http { status: 422 }));
        assert_eq!(site.get("b")["chapter"], "2");
        let chapters: Vec<_> = core.library(id()).unwrap().into_iter().map(|e| e.tracking.chapter.unwrap()).collect();
        assert_eq!(chapters, ["1", "2"]);
    });
}

#[test]
fn signed_out_nothing_waits_to_be_sent() {
    let (_dir, site, core) = start();
    let pending = || core.library(crate::all_sources::BUILT_IN.into()).unwrap()[0].pending;
    block_on(async {
        core.set_tracking(id(), item("a"), Some(at("1"))).unwrap();
        assert!(core.library(id()).unwrap()[0].pending && !pending());
        site.offline.store(true, SeqCst);
        core.store.save_account("test", &serde_json::from_value(json!({ "id": "me", "name": "Someone" })).unwrap()).unwrap();
        assert!(pending());
    });
}

#[test]
fn an_edit_that_has_to_wait_does_not_hold_up_the_others() {
    let (_dir, site, core) = start();
    block_on(async {
        core.login(id()).await.unwrap();
        core.set_tracking(id(), item("a"), Some(at("888"))).unwrap();
        core.set_tracking(id(), item("b"), Some(at("2"))).unwrap();
        assert_eq!(core.sync(id(), true).await, Err(CoreError::Http { status: 403 }));
        assert_eq!(site.get("b")["chapter"], "2");
        let waiting: Vec<_> = core.library(id()).unwrap().into_iter().filter(|e| e.pending).map(|e| e.item.id).collect();
        assert_eq!(waiting, ["a"]);
    });
}

#[test]
fn removing_a_tracker_forgets_the_reader() {
    let (_dir, site, core) = start();
    block_on(async {
        core.login(id()).await.unwrap();
        core.set_tracking(id(), item("a"), Some(at("1"))).unwrap();
        core.remove_tracker(id()).await.unwrap();
        assert!(site.secrets.lock().unwrap().is_empty());
        assert!(core.library(id()).unwrap().is_empty());
    });
}

#[test]
fn new_chapters_are_news_once() {
    let (_dir, site, core) = start();
    let reading = |read: &str, latest: &str| json!({ "status": "reading", "chapter": read, "latest": latest });
    block_on(async {
        site.set("behind", reading("3", "10"));
        site.set("done", json!({ "status": "completed", "chapter": "1", "latest": "10" }));
        site.set("even", reading("10", "10"));
        core.login(id()).await.unwrap();
        assert_eq!(core.new_chapters(id()).await.unwrap(), [], "nothing to compare with yet");

        for (name, read) in [("behind", "3"), ("even", "10"), ("added", "1")] {
            site.set(name, reading(read, "12"));
        }
        site.set("done", json!({ "status": "completed", "chapter": "1", "latest": "12" }));
        let texts = async || core.new_chapters(id()).await.unwrap().into_iter().map(|n| (n.item.id, n.text)).collect::<Vec<_>>();
        let out = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        assert_eq!(texts().await, [out("behind", "Chapters 11 and 12 are out"), out("even", "Chapters 11 and 12 are out")]);
        assert_eq!(texts().await, []);

        core.change_setting("notifiesCaughtUp".into(), FormValue::On { on: true }, None).unwrap();
        site.set("behind", reading("3", "13"));
        site.set("even", reading("12", "13"));
        assert_eq!(texts().await, [out("even", "Chapter 13 is out")]);

        site.set("even", reading("13", "14"));
        core.sync(id(), true).await.unwrap();
        assert_eq!(texts().await, [], "it was on screen");
    });
}

#[test]
fn review_revert_during_sync_is_lost() {
    struct Hook {
        site: Arc<Site>,
        on_put_or_patch: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }
    #[async_trait::async_trait]
    impl Platform for Hook {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            if matches!(r.method.as_str(), "PATCH" | "PUT")
                && let Some(f) = self.on_put_or_patch.lock().unwrap().take()
            {
                f();
            }
            self.site.http(r).await
        }
        async fn authorize(&self, u: String, s: String) -> Result<String> { self.site.authorize(u, s).await }
        fn secret(&self, k: String) -> Option<String> { self.site.secret(k) }
        fn set_secret(&self, k: String, v: Option<String>) -> Result<()> { self.site.set_secret(k, v) }
        fn log(&self, m: String) { self.site.log(m) }
    }
    let dir = tempfile::tempdir().unwrap();
    let site = Arc::new(Site { lifetime: 900.into(), user: Mutex::new("u1".into()), ..Site::default() });
    let hook = Arc::new(Hook { site: site.clone(), on_put_or_patch: Mutex::new(None) });
    let extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }, { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed"] },
    });
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(hook.clone(), config, None).unwrap();
    block_on(async {
        core.install_tracker(id(), None).await.unwrap();
        site.set("a", json!(at("1")));
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();

        // Reader changes ch 1 -> ch 5, then reverts ch 5 -> ch 1 while sync is sending ch 5.
        core.set_tracking(id(), item("a"), Some(at("5"))).unwrap();
        let c = core.clone();
        *hook.on_put_or_patch.lock().unwrap() = Some(Box::new(move || {
            c.set_tracking(id(), item("a"), Some(at("1"))).unwrap();
        }));
        core.sync(id(), false).await.unwrap();
        core.sync(id(), true).await.unwrap();
        assert_eq!(site.get("a")["chapter"], "1", "revert to chapter 1 was lost");
        assert_eq!(core.library(id()).unwrap()[0].tracking.chapter.as_deref(), Some("1"));
    });
}

#[test]
fn review_concurrent_field_edit_during_sync_clobbers_remote_progress() {
    struct Hook {
        site: Arc<Site>,
        on_patch: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }
    #[async_trait::async_trait]
    impl Platform for Hook {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            if r.method == "PATCH"
                && let Some(f) = self.on_patch.lock().unwrap().take()
            {
                f();
            }
            self.site.http(r).await
        }
        async fn authorize(&self, u: String, s: String) -> Result<String> { self.site.authorize(u, s).await }
        fn secret(&self, k: String) -> Option<String> { self.site.secret(k) }
        fn set_secret(&self, k: String, v: Option<String>) -> Result<()> { self.site.set_secret(k, v) }
        fn log(&self, m: String) { self.site.log(m) }
    }
    let dir = tempfile::tempdir().unwrap();
    let site = Arc::new(Site { lifetime: 900.into(), user: Mutex::new("u1".into()), ..Site::default() });
    let hook = Arc::new(Hook { site: site.clone(), on_patch: Mutex::new(None) });
    let extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }, { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed", "onHold"] },
    });
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(hook.clone(), config, None).unwrap();
    block_on(async {
        core.install_tracker(id(), None).await.unwrap();
        site.set("a", json!(at("1")));
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();

        // Another device advances chapter to 10.
        site.set("a", json!(at("10")));
        // This device sets status to OnHold.
        core.set_tracking(id(), item("a"), Some(Tracking { status: TrackingStatus::OnHold, chapter: Some("1".into()), volume: None, score: None })).unwrap();
        // While sync sends merged {OnHold, ch 10}, user scores it 8.
        let c = core.clone();
        *hook.on_patch.lock().unwrap() = Some(Box::new(move || {
            c.set_tracking(id(), item("a"), Some(Tracking { status: TrackingStatus::OnHold, chapter: Some("1".into()), volume: None, score: Some(8.0) })).unwrap();
        }));
        core.sync(id(), false).await.unwrap();
        assert_eq!(site.get("a")["chapter"], "10");
        core.sync(id(), false).await.unwrap();
        assert_eq!(site.get("a")["chapter"], "10", "remote chapter 10 was clobbered back to 1");
        assert_eq!(site.get("a")["score"], 8.0);
    });
}

#[test]
fn review_logout_during_sync_restores_signed_out_library() {
    struct SlowList(Arc<Site>);
    #[async_trait::async_trait]
    impl Platform for SlowList {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            if r.url.contains("/me/library") {
                futures_timer::Delay::new(Duration::from_millis(40)).await;
            }
            self.0.http(r).await
        }
        async fn authorize(&self, u: String, s: String) -> Result<String> { self.0.authorize(u, s).await }
        fn secret(&self, k: String) -> Option<String> { self.0.secret(k) }
        fn set_secret(&self, k: String, v: Option<String>) -> Result<()> { self.0.set_secret(k, v) }
        fn log(&self, m: String) { self.0.log(m) }
    }
    let dir = tempfile::tempdir().unwrap();
    let site = Arc::new(Site { lifetime: 900.into(), user: Mutex::new("u1".into()), ..Site::default() });
    let extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }, { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed"] },
    });
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(Arc::new(SlowList(site.clone())), config, None).unwrap();
    block_on(async {
        core.install_tracker(id(), None).await.unwrap();
        site.set("secret-manga", json!(at("42")));
        core.login(id()).await.unwrap();
        let sync_fut = core.sync(id(), true);
        let logout_fut = async {
            futures_timer::Delay::new(Duration::from_millis(5)).await;
            core.logout(id()).await.unwrap();
        };
        let (sync_res, ()) = futures::future::join(sync_fut, logout_fut).await;
        sync_res.unwrap();
        assert!(core.library(id()).unwrap().is_empty(), "signed-out user's library came back after logout");
    });
}

#[test]
fn review_new_chapters_notifies_twice_when_overlapping_sync() {
    let (_dir, site, core) = start();
    let reading = |read: &str, latest: &str| json!({ "status": "reading", "chapter": read, "latest": latest });
    block_on(async {
        site.set("a", reading("10", "10"));
        core.login(id()).await.unwrap();
        core.sync(id(), true).await.unwrap();

        // Chapter 12 comes out; on-screen sync and background new_chapters overlap.
        site.set("a", reading("10", "12"));
        let (sync_res, news_res) = futures::future::join(core.sync(id(), true), core.new_chapters(id())).await;
        sync_res.unwrap();
        assert_eq!(news_res.unwrap(), [], "on-screen sync already showed chapter 12");
    });
}

#[test]
fn review2_login_during_sync_sends_edits_to_new_account() {
    struct Hook {
        site: Arc<Site>,
        writes_by_token: Mutex<Vec<(String, String)>>,
    }
    #[async_trait::async_trait]
    impl Platform for Hook {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            // Slow down u1's library.get so u2's login overlaps the in-flight sync.
            if r.method == "GET" && r.url.contains("/me/library/") {
                futures_timer::Delay::new(Duration::from_millis(40)).await;
            }
            if matches!(r.method.as_str(), "PUT" | "PATCH" | "DELETE") && r.url.contains("/me/library/") {
                let auth = r.headers.get("Authorization").cloned().unwrap_or_default();
                self.writes_by_token.lock().unwrap().push((auth, r.url.clone()));
            }
            self.site.http(r).await
        }
        async fn authorize(&self, u: String, s: String) -> Result<String> { self.site.authorize(u, s).await }
        fn secret(&self, k: String) -> Option<String> { self.site.secret(k) }
        fn set_secret(&self, k: String, v: Option<String>) -> Result<()> { self.site.set_secret(k, v) }
        fn log(&self, m: String) { self.site.log(m) }
    }
    let dir = tempfile::tempdir().unwrap();
    let site = Arc::new(Site { lifetime: 900.into(), user: Mutex::new("u1".into()), ..Site::default() });
    let hook = Arc::new(Hook { site: site.clone(), writes_by_token: Mutex::new(vec![]) });
    let extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }, { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed"] },
    });
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(hook.clone(), config, None).unwrap();
    block_on(async {
        core.install_tracker(id(), None).await.unwrap();
        core.login(id()).await.unwrap();
        // u1 makes a pending edit.
        core.set_tracking(id(), item("u1-secret"), Some(at("5"))).unwrap();

        let sync_fut = core.sync(id(), false);
        let login_u2_fut = async {
            futures_timer::Delay::new(Duration::from_millis(5)).await;
            *site.user.lock().unwrap() = "u2".into();
            core.login(id()).await.unwrap()
        };
        let (_sync_res, account) = futures::future::join(sync_fut, login_u2_fut).await;
        assert_eq!(account.id, "u2");
        let writes = hook.writes_by_token.lock().unwrap().clone();
        assert!(
            !writes.iter().any(|(auth, _)| auth == "Bearer access2"),
            "u1's edit was sent using u2's token: {writes:?}"
        );
    });
}
