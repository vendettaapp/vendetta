//! Login, library and pending changes, against a mock of a tracker with a login server.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use futures::executor::block_on;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::form_urlencoded;

use crate::*;
use crate::store::now;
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
struct MockTracker {
    challenge: Mutex<String>,
    /// The number in the access and refresh tokens that are valid.
    token_number: AtomicU32,
    refresh_count: AtomicU32,
    token_lifetime: AtomicU32,
    denies_write_permission: AtomicBool,
    /// Grants all permissions but sends no refresh token.
    omits_refresh_token: AtomicBool,
    is_offline: AtomicBool,
    /// Some sites answer invalid tokens with status 400.
    sends_bad_request: AtomicBool,
    /// Milliseconds that requests for the library take longer.
    library_delay: AtomicU64,
    /// Runs once, before the next change to an entry is processed.
    before_write: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    log_lines: Mutex<Vec<String>>,
    user: Mutex<String>,
    library: Mutex<BTreeMap<String, Value>>,
    writes: Mutex<Vec<String>>,
    /// The `Authorization` header of every change.
    write_authorizations: Mutex<Vec<String>>,
    secrets: Mutex<HashMap<String, String>>,
}

fn respond(status: u16, body: Value) -> Result<HttpResponse> {
    Ok(HttpResponse { status, headers: HashMap::new(), body: body.to_string().into_bytes() })
}

impl MockTracker {
    fn respond_with_tokens(&self) -> Result<HttpResponse> {
        let n = self.token_number.fetch_add(1, SeqCst) + 1;
        let scope = if self.denies_write_permission.load(SeqCst) { "read" } else { "read write offline_access" };
        let refresh = (!self.omits_refresh_token.load(SeqCst)).then(|| format!("refresh{n}"));
        respond(200, json!({
            "access_token": format!("access{n}"), "refresh_token": refresh,
            "expires_in": self.token_lifetime.load(SeqCst), "scope": scope,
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
impl Platform for MockTracker {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        let is_write = matches!(r.method.as_str(), "PUT" | "PATCH");
        if let Some(before_write) = is_write.then(|| self.before_write.lock().unwrap().take()).flatten() {
            before_write();
        }
        let library_delay = if r.url.contains("/me/library") { self.library_delay.load(SeqCst) } else { 0 };
        futures_timer::Delay::new(Duration::from_millis(3 + library_delay)).await;
        if self.is_offline.load(SeqCst) {
            return Err(CoreError::Network { reason: "offline".into(), is_offline: true });
        }
        let body = String::from_utf8(r.body.clone().unwrap_or_default()).unwrap();
        let n = self.token_number.load(SeqCst);
        if r.url == "https://login.example/session" {
            assert_eq!((r.method.as_str(), r.headers["content-type"].as_str()), ("PUT", "application/json"));
            assert!(r.allowed_hosts.is_empty() && !r.uses_cookies);
            let request: Value = serde_json::from_str(&body).unwrap();
            let is_correct = request == json!({ "username": "user", "password": " pass word" });
            self.token_number.store(1, SeqCst);
            return if is_correct { respond(200, json!({ "context": { "session_token": "access1" } })) } else { respond(401, json!({})) };
        }
        if r.url == "https://login.example/reference" {
            assert_eq!((r.method.as_str(), r.headers["content-type"].as_str()), ("POST", "application/json"));
            let request: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(request, json!({ "request_reference": "r1", "client_secret": "known" }));
            return respond(200, json!({ "secret": "access1", "expiration": 5, "created": 1 }));
        }
        if let Some(action) = r.url.strip_prefix("https://login.example/") {
            let form: HashMap<_, _> = form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            assert_eq!((form["client_id"].as_str(), form["resource"].as_str()), ("me", "library"));
            assert!(r.allowed_hosts.is_empty() && !r.uses_cookies);
            return match (action, form.get("grant_type").map(String::as_str)) {
                ("token", Some("authorization_code")) => {
                    let hash = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
                    let challenge = self.challenge.lock().unwrap().clone();
                    assert_eq!(form["code"], "c0de");
                    assert!(challenge == format!("S256 {hash}") || challenge == format!("plain {}", form["code_verifier"]));
                    self.respond_with_tokens()
                }
                ("token", Some("password")) if form["username"] == "user" && form["password"] == " pass word" => self.respond_with_tokens(),
                ("token", Some("refresh_token")) if form["refresh_token"] == format!("refresh{n}") => {
                    self.refresh_count.fetch_add(1, SeqCst);
                    let response = self.respond_with_tokens();
                    // From here on the old token is invalid, even if the response isn't received.
                    futures_timer::Delay::new(Duration::from_millis(20)).await;
                    response
                }
                ("token", _) => respond(400, json!({ "error": "invalid_grant" })),
                _ => respond(200, json!({})),
            };
        }
        if r.url.ends_with("/public") {
            assert!(!r.headers.contains_key("Authorization") && !r.headers.contains_key("authorization"));
            return respond(200, json!("public"));
        }
        assert!(!r.uses_cookies);
        assert!(r.allowed_hosts.is_empty(), "a signed request must not be redirected");
        if r.headers.get("Authorization") != Some(&format!("Bearer access{n}")) && r.headers.get("auth") != Some(&format!("access{n}")) {
            if self.sends_bad_request.load(SeqCst) {
                return respond(400, json!({ "errors": [{ "message": "Invalid token" }], "code": "auth:token_expired" }));
            }
            return respond(401, json!({}));
        }
        let path = r.url.strip_prefix("https://api.example/me/").unwrap();
        if path == "account" {
            return respond(200, json!({ "id": *self.user.lock().unwrap(), "name": "User" }));
        }
        if path.starts_with("library") && !path.contains('/') {
            let entries: Vec<_> = self.library.lock().unwrap().iter().map(|(id, t)| json!({ "id": id, "tracking": t })).collect();
            let start = if path.contains("cursor=2") { 2 } else { 0 };
            let next = (start == 0 && entries.len() > 2).then_some("2");
            return respond(200, json!({ "data": entries.iter().skip(start).take(2).collect::<Vec<_>>(), "next": next }));
        }
        let Some(id) = path.strip_prefix("library/") else { return respond(200, json!("echo")) };
        if r.method != "GET" {
            self.writes.lock().unwrap().push(format!("{} {id}", r.method));
            self.write_authorizations.lock().unwrap().push(r.headers.get("Authorization").cloned().unwrap_or_default());
        }
        match r.method.as_str() {
            "GET" if self.get(id).is_null() => respond(404, json!({})),
            "GET" => respond(200, json!({ "tracking": self.get(id) })),
            "DELETE" if id == "kept" => respond(422, json!({})),
            "DELETE" => {
                self.library.lock().unwrap().remove(id);
                respond(200, json!({}))
            }
            _ if body.contains("\"999\"") => respond(422, json!({})),
            _ if body.contains("\"888\"") => respond(403, json!({})),
            _ => {
                self.set(id, serde_json::from_str(&body).unwrap());
                respond(200, json!({}))
            }
        }
    }
    async fn authorize(&self, url: String, scheme: String) -> Result<String> {
        assert_eq!(scheme, "app");
        let query: HashMap<_, _> = url::Url::parse(&url).unwrap().query_pairs().into_owned().collect();
        if let Some(client) = query.get("reference") {
            assert_eq!((client.as_str(), query["scope"].as_str()), ("me", "read,write"));
            self.token_number.store(1, SeqCst);
            return Ok("app:/done?reference=r1".into());
        }
        if query["response_type"] == "token" {
            assert!(!query.contains_key("code_challenge"));
            self.token_number.store(1, SeqCst);
            let user = self.user.lock().unwrap().clone();
            return Ok(match user.as_str() {
                "denies" => "app:/done?error=access_denied".into(),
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
    fn log(&self, _: LogLevel, _: LogArea, m: String) {
        assert!(!(0..9).any(|n| m.contains(&format!("access{n}")) || m.contains(&format!("refresh{n}"))), "{m}");
        self.log_lines.lock().unwrap().push(m);
    }
}

fn start() -> (tempfile::TempDir, Arc<MockTracker>, Arc<Vendetta>) {
    start_with(json!({}))
}
/// `auth_changes` replaces parts of the manifest's `auth`.
fn start_with(auth_changes: Value) -> (tempfile::TempDir, Arc<MockTracker>, Arc<Vendetta>) {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(MockTracker { token_lifetime: 900.into(), user: Mutex::new("u1".into()), ..MockTracker::default() });
    let mut extra = json!({
        "auth": {
            "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/done",
            "authorizeUrl": "https://login.example/authorize", "tokenUrl": "https://login.example/token",
            "revokeUrl": "https://login.example/revoke",
            "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" },
                { "id": "offline_access", "name": "Stay connected" }],
            "extraParams": { "resource": "library" }, "attachTo": ["https://api.example/me/"],
        },
        "tracking": { "statuses": ["reading", "completed", "onHold"], "volumes": true },
    });
    for (key, value) in auth_changes.as_object().unwrap() {
        extra["auth"][key] = value.clone();
    }
    publish(&dir.path().join("repo"), "1.0.0", &package_with("1.0.0", PLUGIN, extra));
    let core = open(&dir, &mock);
    (dir, mock, core)
}
fn open(dir: &tempfile::TempDir, mock: &Arc<MockTracker>) -> Arc<Vendetta> {
    let path = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
    let config = Config { data_dir: path("data"), bundled_repository: Some(path("repo")), locale: "en".into(), demo: false };
    let core = Vendetta::new(mock.clone(), config, None).unwrap();
    block_on(core.install_tracker("test".into(), None)).unwrap();
    core
}

fn tracker() -> String {
    "test".into()
}
fn reading_at(chapter: &str) -> Tracking {
    Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() }
}
fn item(id: &str) -> SeriesItem {
    serde_json::from_value(json!({ "id": id, "title": id })).unwrap()
}
async fn section(core: &Vendetta, name: &str) -> Result<String> {
    let page = PageRef { id: "p".into(), title: None, params: HashMap::new() };
    match core.fetch_section(tracker(), page, name.into(), HashMap::new(), None).await?.component {
        Component::Text(t) => Ok(t.text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_token_is_only_sent_to_its_own_urls_and_never_given_to_the_plugin() {
    let (_dir, _site, core) = start();
    block_on(async {
        assert_eq!(section(&core, "inside").await.unwrap_err(), CoreError::LoginRequired);
        assert_eq!(core.login(tracker()).await.unwrap().name, "User");
        assert_eq!(core.trackers().unwrap()[0].account.as_ref().unwrap().id, "u1");
        assert!(!section(&core, "inside").await.unwrap().contains("access1"));
        section(&core, "outside").await.unwrap();
    });
}

#[test]
fn users_can_log_in_with_a_name_and_password() {
    let json_login = json!({ "type": "password", "clientId": "", "scopes": [], "tokenUrl": "https://login.example/session", "revokeUrl": null,
        "passwordFormat": "json", "tokenAt": "context.session_token" });
    for auth_changes in [json!({ "type": "password", "scopes": [], "pageUrl": "https://site.example/join" }), json_login] {
        let (_dir, mock, core) = start_with(auth_changes);
        block_on(async {
            assert!(matches!(core.trackers().unwrap()[0].sign_in, SignIn::Password { .. }));
            assert!(core.login(tracker()).await.is_err());
            let error = core.login_with_credentials(tracker(), "user".into(), "wrong".into()).await.unwrap_err();
            assert_eq!(error, CoreError::plugin("The name or the password is wrong"));
            assert!(mock.secrets.lock().unwrap().is_empty());
            assert_eq!(core.login_with_credentials(tracker(), " user ".into(), " pass word".into()).await.unwrap().name, "User");
            assert!(!mock.secrets.lock().unwrap().values().any(|s| s.contains("pass word")));
            section(&core, "inside").await.unwrap();
        });
    }
}

#[test]
fn users_can_log_in_with_a_pasted_token() {
    let (_dir, mock, core) = start_with(json!({ "type": "token", "clientId": "", "tokenUrl": "", "revokeUrl": null, "scopes": [], "pageUrl": "https://site.example/token" }));
    mock.token_number.store(1, SeqCst);
    block_on(async {
        assert_eq!(core.trackers().unwrap()[0].sign_in, SignIn::Token { page_url: Some("https://site.example/token".into()) });
        for token in ["", "two words", "access7"] {
            assert!(core.login_with_credentials(tracker(), String::new(), token.into()).await.is_err());
            assert!(mock.secrets.lock().unwrap().is_empty(), "{token}");
        }
        assert_eq!(core.login_with_credentials(tracker(), String::new(), " access1\n".into()).await.unwrap().name, "User");
        section(&core, "inside").await.unwrap();
    });
}

#[test]
fn the_login_page_can_return_a_token_directly() {
    let (_dir, mock, core) = start_with(json!({ "type": "oauth2-implicit", "tokenUrl": "", "revokeUrl": null, "scopes": [] }));
    block_on(async {
        for user in ["denies", "attacked"] {
            *mock.user.lock().unwrap() = user.into();
            assert!(core.login(tracker()).await.is_err());
            assert!(mock.secrets.lock().unwrap().is_empty(), "{user}");
        }
        *mock.user.lock().unwrap() = "u1".into();
        assert_eq!(core.login(tracker()).await.unwrap().name, "User");
        mock.set("a", json!(reading_at("1")));
        core.sync(tracker(), true).await.unwrap();
        assert_eq!(core.library(tracker()).unwrap().len(), 1);

        // This kind of token can't be refreshed.
        mock.sends_bad_request.store(true, SeqCst);
        mock.token_number.store(2, SeqCst);
        assert_eq!(core.sync(tracker(), true).await, Err(CoreError::LoginRequired));
        assert!(core.trackers().unwrap()[0].account.is_none());
        assert_eq!(mock.refresh_count.load(SeqCst), 0);
    });
}

#[test]
fn users_can_log_in_with_a_request_reference() {
    let (_dir, mock, core) = start_with(json!({ "type": "reference", "clientSecret": "known", "tokenHeader": "auth", "tokenUrl": "https://login.example/reference",
        "revokeUrl": null, "scopes": [{ "id": "read", "name": "See it" }, { "id": "write", "name": "Change it" }] }));
    block_on(async {
        assert_eq!(core.login(tracker()).await.unwrap().name, "User");
        section(&core, "inside").await.unwrap();
        section(&core, "outside").await.unwrap();
        mock.sends_bad_request.store(true, SeqCst);
        mock.token_number.store(2, SeqCst);
        assert_eq!(core.sync(tracker(), true).await, Err(CoreError::LoginRequired));
    });
}

#[test]
fn a_plain_challenge_equals_the_verifier() {
    let (_dir, mock, core) = start_with(json!({ "codeChallengeMethod": "plain" }));
    block_on(core.login(tracker())).unwrap();
    assert!(mock.challenge.lock().unwrap().starts_with("plain "));
}

#[test]
fn trackers_without_a_client_id_have_no_login() {
    let (_dir, _site, core) = start_with(json!({ "clientId": "" }));
    let info = core.trackers().unwrap().remove(0);
    assert!(!info.can_login && info.tracking.is_none());
    block_on(section(&core, "outside")).unwrap();
    assert!(matches!(block_on(core.login(tracker())), Err(CoreError::Plugin { .. })));
}

#[test]
fn simultaneous_requests_share_one_token_refresh() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.token_lifetime.store(1, SeqCst);
        core.login(tracker()).await.unwrap();
        mock.token_lifetime.store(900, SeqCst);
        mock.refresh_count.store(0, SeqCst);
        let names: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        for r in futures::future::join_all(names.iter().map(|n| section(&core, n))).await {
            r.unwrap();
        }
        assert_eq!(mock.refresh_count.load(SeqCst), 1);
    });
}

#[test]
fn an_expired_login_keeps_pending_changes() {
    let (_dir, mock, core) = start();
    block_on(async {
        core.login(tracker()).await.unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("3"))).unwrap();
        // All tokens of the app are now invalid.
        mock.token_number.fetch_add(1, SeqCst);
        assert_eq!(core.sync(tracker(), true).await, Err(CoreError::LoginRequired));
        assert!(core.trackers().unwrap()[0].account.is_none());
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        assert_eq!(mock.get("a")["chapter"], "3");

        core.set_tracking(tracker(), item("a"), Some(reading_at("4"))).unwrap();
        *mock.user.lock().unwrap() = "u2".into();
        core.login(tracker()).await.unwrap();
        assert!(core.library(tracker()).unwrap().is_empty(), "the changes of another user must not be sent to this account");
    });
}

#[test]
fn denied_permissions_are_named() {
    let (_dir, mock, core) = start();
    mock.denies_write_permission.store(true, SeqCst);
    let error = block_on(core.login(tracker())).unwrap_err();
    assert_eq!(error, CoreError::MissingPermission { names: vec!["Change it".into(), "Stay connected".into()] });
    assert!(mock.secrets.lock().unwrap().is_empty());

    mock.denies_write_permission.store(false, SeqCst);
    mock.omits_refresh_token.store(true, SeqCst);
    let error = block_on(core.login(tracker())).unwrap_err();
    assert_eq!(error, CoreError::MissingPermission { names: vec!["Stay connected".into()] });
}

#[test]
fn a_refreshed_token_is_saved_even_if_the_call_is_cancelled() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.token_lifetime.store(1, SeqCst);
        core.login(tracker()).await.unwrap();
        for _ in 0..3 {
            let before = mock.refresh_count.load(SeqCst);
            let mut sync = Box::pin(core.sync(tracker(), true));
            while mock.refresh_count.load(SeqCst) == before {
                let tick = futures_timer::Delay::new(Duration::from_millis(1));
                assert!(matches!(futures_util::future::select(&mut sync, tick).await, futures_util::future::Either::Right(_)));
            }
            drop(sync);
            core.sync(tracker(), true).await.unwrap();
        }
    });
}

#[test]
fn a_refused_token_refresh_logs_out_and_logs_the_reason() {
    let (_dir, mock, core) = start();
    block_on(async {
        core.login(tracker()).await.unwrap();
        // The refresh token becomes invalid.
        mock.token_number.fetch_add(1, SeqCst);
        assert_eq!(core.sync(tracker(), true).await.unwrap_err(), CoreError::LoginRequired);
    });
    let lines = mock.log_lines.lock().unwrap();
    for wanted in ["The site refused to renew the login: status 400, invalid_grant", "test doesn't accept the login anymore"] {
        assert_eq!(lines.iter().filter(|line| *line == wanted).count(), 1, "{lines:?}");
    }
    assert!(core.trackers().unwrap()[0].account.is_none());
}

#[test]
fn offline_changes_are_merged_later() {
    let (_dir, mock, core) = start();
    block_on(async {
        for name in ["a", "b", "c", "d"] {
            mock.set(name, json!(reading_at("1")));
        }
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        let entries = || core.library(tracker()).unwrap();
        assert_eq!(entries().len(), 4, "two pages of two");
        assert!(core.is_library_fresh(tracker()) && !core.is_library_fresh("another".into()));
        core.login(tracker()).await.unwrap();
        assert!(!core.is_library_fresh(tracker()), "it can be another account");
        core.sync(tracker(), false).await.unwrap();
        assert!(!core.is_library_fresh(tracker()), "nothing was downloaded");

        mock.is_offline.store(true, SeqCst);
        core.set_tracking(tracker(), item("a"), Some(reading_at("2"))).unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();
        core.set_tracking(tracker(), item("b"), None).unwrap();
        core.set_tracking(tracker(), item("new"), Some(reading_at("9"))).unwrap();
        core.set_tracking(tracker(), item("c"), Some(reading_at("7"))).unwrap();
        core.set_tracking(tracker(), item("c"), Some(reading_at("1"))).unwrap();
        assert!(matches!(core.sync(tracker(), true).await, Err(CoreError::Network { is_offline: true, .. })));
        assert!(!core.is_library_fresh(tracker()));
        let pending: Vec<_> = entries().into_iter().filter(|e| e.is_pending).map(|e| e.item.id).collect();
        assert_eq!(pending, ["a", "new"], "c is unchanged again");
        assert!(entries().iter().all(|e| e.item.id != "b"));

        // The user changed the entry on the website in the meantime.
        mock.set("a", json!({ "status": "completed", "chapter": "1", "score": 8 }));
        mock.is_offline.store(false, SeqCst);
        core.sync(tracker(), false).await.unwrap();
        let expected = Tracking { status: TrackingStatus::Completed, score: Some(8.0), ..reading_at("5") };
        assert_eq!(serde_json::from_value::<Tracking>(mock.get("a")).unwrap(), expected);
        assert_eq!(*mock.writes.lock().unwrap(), ["PATCH a", "DELETE b", "PUT new"]);
        assert!(entries().iter().all(|e| !e.is_pending));
        core.sync(tracker(), false).await.unwrap();
        assert_eq!(mock.writes.lock().unwrap().len(), 3, "nothing is sent twice");
    });
}

#[test]
fn a_refused_change_is_undone_and_the_others_are_sent() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.set("a", json!(reading_at("1")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("999"))).unwrap();
        core.set_tracking(tracker(), item("b"), Some(reading_at("2"))).unwrap();
        assert_eq!(core.sync(tracker(), false).await, Err(CoreError::Http { status: 422 }));
        assert_eq!(mock.get("b")["chapter"], "2");
        let chapters: Vec<_> = core.library(tracker()).unwrap().into_iter().map(|e| e.tracking.chapter.unwrap()).collect();
        assert_eq!(chapters, ["1", "2"]);
    });
}

#[test]
fn a_refused_change_sent_again_keeps_newer_progress() {
    let (_dir, mock, core) = start();
    let refused = || core.sync_activity().unwrap().refused.len();
    block_on(async {
        mock.set("a", json!(reading_at("10")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        let rated = Tracking { score: Some(8.0), ..reading_at("999") };
        core.set_tracking(tracker(), item("a"), Some(rated.clone())).unwrap();
        core.sync(tracker(), true).await.unwrap_err();
        assert_eq!((core.tracking_of("test", "a").unwrap(), refused()), (Some(reading_at("10")), 1));

        // Unchanged since: the whole change is made again.
        core.redo_refused_change(tracker(), "a".into()).await.unwrap();
        assert_eq!((core.tracking_of("test", "a").unwrap(), refused()), (Some(rated), 0));
        core.sync(tracker(), true).await.unwrap_err();

        // Another device read on. The library here doesn't know that yet.
        mock.set("a", json!(reading_at("1005")));
        mock.is_offline.store(true, SeqCst);
        core.redo_refused_change(tracker(), "a".into()).await.unwrap_err();
        assert_eq!(refused(), 1, "it can be sent again later");
        mock.is_offline.store(false, SeqCst);
        core.redo_refused_change(tracker(), "a".into()).await.unwrap();
        core.sync(tracker(), false).await.unwrap();
        let expected = Tracking { score: Some(8.0), ..reading_at("1005") };
        assert_eq!(serde_json::from_value::<Tracking>(mock.get("a")).unwrap(), expected);
        assert_eq!((core.tracking_of("test", "a").unwrap(), refused()), (Some(expected), 0));
    });
}

#[test]
fn a_refused_removal_is_not_repeated_on_a_series_added_again() {
    let (_dir, mock, core) = start();
    let is_refused = || !core.sync_activity().unwrap().refused.is_empty();
    block_on(async {
        core.login(tracker()).await.unwrap();
        for changed_since in [None, Some(reading_at("2")), Some(Tracking { status: TrackingStatus::Planned, ..Default::default() })] {
            mock.set("kept", json!(reading_at("1")));
            core.sync(tracker(), true).await.unwrap();
            core.set_tracking(tracker(), item("kept"), None).unwrap();
            assert_eq!(core.sync(tracker(), true).await, Err(CoreError::Http { status: 422 }));
            assert!(is_refused() && core.tracking_of("test", "kept").unwrap().is_some());
            if let Some(tracking) = &changed_since {
                mock.set("kept", json!(tracking));
            }
            core.redo_refused_change(tracker(), "kept".into()).await.unwrap();
            assert_eq!((core.pending_change_count(tracker()).unwrap() == 0, is_refused()), (changed_since.is_some(), false));
            core.sync(tracker(), false).await.ok();
        }

        // It was removed in another way and then added again with the same progress.
        mock.set("kept", json!(reading_at("1")));
        core.sync(tracker(), true).await.unwrap();
        core.set_tracking(tracker(), item("kept"), None).unwrap();
        core.sync(tracker(), true).await.unwrap_err();
        mock.library.lock().unwrap().remove("kept");
        core.sync(tracker(), true).await.unwrap();
        mock.set("kept", json!(reading_at("1")));
        core.sync(tracker(), true).await.unwrap();
        core.redo_refused_change(tracker(), "kept".into()).await.unwrap();
        assert_eq!((core.pending_change_count(tracker()).unwrap(), is_refused()), (0, false));
    });
}

#[test]
fn changes_are_only_pending_while_logged_in() {
    let (_dir, mock, core) = start();
    let pending = || core.library(crate::all_sources::BUILT_IN.into()).unwrap()[0].is_pending;
    block_on(async {
        core.set_tracking(tracker(), item("a"), Some(reading_at("1"))).unwrap();
        assert!(core.library(tracker()).unwrap()[0].is_pending && !pending());
        mock.is_offline.store(true, SeqCst);
        core.store.save_account("test", &serde_json::from_value(json!({ "id": "me", "name": "User" })).unwrap()).unwrap();
        assert!(pending());
    });
}

#[test]
fn a_postponed_change_does_not_block_the_others() {
    let (_dir, mock, core) = start();
    block_on(async {
        core.login(tracker()).await.unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("888"))).unwrap();
        core.set_tracking(tracker(), item("b"), Some(reading_at("2"))).unwrap();
        assert_eq!(core.sync(tracker(), true).await, Err(CoreError::Http { status: 403 }));
        assert!(core.is_library_fresh(tracker()), "it isn't asked again whenever the app comes to the front");
        assert_eq!(mock.get("b")["chapter"], "2");
        let pending: Vec<_> = core.library(tracker()).unwrap().into_iter().filter(|e| e.is_pending).map(|e| e.item.id).collect();
        assert_eq!(pending, ["a"]);
    });
}

#[test]
fn removing_a_tracker_deletes_the_login_and_library() {
    let (_dir, mock, core) = start();
    block_on(async {
        core.login(tracker()).await.unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("1"))).unwrap();
        core.remove_tracker(tracker()).await.unwrap();
        assert!(mock.secrets.lock().unwrap().is_empty());
        assert!(core.library(tracker()).unwrap().is_empty());
    });
}

#[test]
fn a_chapter_marked_as_read_in_a_notification_keeps_the_volume() {
    let (_dir, mock, core) = start();
    block_on(async {
        let at = |chapter: &str| Tracking { volume: Some("3".into()), ..reading_at(chapter) };
        mock.set("a", json!(at("20")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        for up_to in ["21", "19"] {
            core.mark_notified_chapters_read(tracker(), "a".into(), up_to.into()).await.unwrap();
            assert_eq!(serde_json::from_value::<Tracking>(mock.get("a")).unwrap(), at("21"));
        }
    });
}

#[test]
fn new_chapters_are_reported_once() {
    let (_dir, mock, core) = start();
    let reading = |read: &str, latest: &str| json!({ "status": "reading", "chapter": read, "latest": latest });
    block_on(async {
        mock.set("behind", reading("3", "10"));
        mock.set("done", json!({ "status": "completed", "chapter": "1", "latest": "10" }));
        mock.set("even", reading("10", "10"));
        core.login(tracker()).await.unwrap();
        assert_eq!(core.fetch_new_chapters(tracker(), vec![]).await.unwrap().chapters, [], "there is nothing to compare with yet");
        core.mark_new_chapters_notified(tracker()).unwrap();

        for (name, read) in [("behind", "3"), ("even", "10"), ("added", "1")] {
            mock.set(name, reading(read, "12"));
        }
        mock.set("done", json!({ "status": "completed", "chapter": "1", "latest": "12" }));
        let texts = async || core.fetch_new_chapters(tracker(), vec![]).await.unwrap().chapters.into_iter().map(|n| (n.item.id, n.text)).collect::<Vec<_>>();
        let news = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let expected = [news("behind", "Chapters 11 and 12 are out"), news("even", "Chapters 11 and 12 are out")];
        assert_eq!(texts().await, expected);
        // The system may have closed the app before the notification was shown. A change that the tracker refuses doesn't prevent notifications either.
        core.set_tracking(tracker(), item("added"), Some(reading_at("888"))).unwrap();
        assert_eq!(texts().await, expected);
        core.mark_series_notified("test", "behind").unwrap();
        assert_eq!(texts().await, expected[1..], "only the opened series is left out");
        core.mark_new_chapters_notified(tracker()).unwrap();
        assert_eq!(texts().await, []);
        core.set_tracking(tracker(), item("added"), Some(reading_at("1"))).unwrap();

        core.change_setting("notifiesCaughtUp".into(), FormValue::Toggle { is_on: true }, None).unwrap();
        mock.set("behind", reading("3", "13"));
        mock.set("even", reading("12", "13"));
        assert_eq!(texts().await, [news("even", "Chapter 13 is out")]);
        core.mark_new_chapters_notified(tracker()).unwrap();

        mock.set("even", reading("13", "14"));
        core.sync(tracker(), true).await.unwrap();
        assert_eq!(texts().await, [], "the chapter was already on screen");
    });
}

/// Earlier versions saved the date of a chapter as progress. It can still wait to be sent.
#[test]
fn a_date_is_never_sent_as_progress() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.set("a", json!(reading_at("7")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        for series in ["a", "b"] {
            core.store.save_edit(&tracker(), item(series), Some(Tracking { score: Some(8.0), ..reading_at("20240131") })).unwrap();
        }
        core.sync(tracker(), true).await.unwrap();
        assert_eq!((&mock.get("a")["chapter"], &mock.get("a")["score"]), (&json!("7"), &json!(8)));
        assert_eq!((&mock.get("b")["chapter"], &mock.get("b")["score"]), (&Value::Null, &json!(8)));
    });
}

#[test]
fn a_change_that_is_reverted_during_a_sync_is_sent_again() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.set("a", json!(reading_at("1")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();

        // The user goes back to chapter 1 while chapter 5 is being sent.
        core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();
        let other = core.clone();
        *mock.before_write.lock().unwrap() = Some(Box::new(move || other.set_tracking(tracker(), item("a"), Some(reading_at("1"))).unwrap()));
        core.sync(tracker(), false).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        assert_eq!(mock.get("a")["chapter"], "1");
        assert_eq!(core.library(tracker()).unwrap()[0].tracking.chapter.as_deref(), Some("1"));
    });
}

#[test]
fn a_change_during_a_sync_keeps_the_progress_from_another_device() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.set("a", json!(reading_at("1")));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();

        // Another device has reached chapter 10. This one changes the status and, while that is being sent, the score.
        mock.set("a", json!(reading_at("10")));
        let on_hold = Tracking { status: TrackingStatus::OnHold, ..reading_at("1") };
        core.set_tracking(tracker(), item("a"), Some(on_hold.clone())).unwrap();
        let other = core.clone();
        *mock.before_write.lock().unwrap() = Some(Box::new(move || other.set_tracking(tracker(), item("a"), Some(Tracking { score: Some(8.0), ..on_hold })).unwrap()));
        core.sync(tracker(), false).await.unwrap();
        assert_eq!(mock.get("a")["chapter"], "10");
        core.sync(tracker(), false).await.unwrap();
        assert_eq!(mock.get("a")["chapter"], "10", "the progress of the other device was overwritten");
        assert_eq!(mock.get("a")["score"], 8.0);
    });
}

#[test]
fn logging_out_during_a_sync_leaves_no_library() {
    let (_dir, mock, core) = start();
    block_on(async {
        mock.set("a", json!(reading_at("42")));
        mock.library_delay.store(40, SeqCst);
        core.login(tracker()).await.unwrap();
        let logout = async {
            futures_timer::Delay::new(Duration::from_millis(5)).await;
            core.logout(tracker()).await.unwrap();
        };
        let (synced, ()) = futures::future::join(core.sync(tracker(), true), logout).await;
        // On a busy computer, the user may be logged out before the request begins.
        assert!(matches!(synced, Ok(_) | Err(CoreError::LoginRequired)), "{synced:?}");
        assert!(core.library(tracker()).unwrap().is_empty(), "the library of the logged out user came back");
    });
}

#[test]
fn planned_notifications_grow_until_they_are_out() {
    let (_dir, mock, core) = start();
    let reading = |latest: &str| json!({ "status": "reading", "chapter": "10", "latest": latest });
    block_on(async {
        mock.set("a", reading("10"));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        core.mark_new_chapters_notified(tracker()).unwrap();
        core.set_app_options(AppOptions { notifies_new_chapters: true, notification_time: NotificationTime::Daily, digest_hour: 0, ..AppOptions::default() }).unwrap();
        let check = async || core.fetch_new_chapters(tracker(), vec![]).await.unwrap();

        mock.set("a", reading("11"));
        let news = check().await;
        assert!(news.due_at.is_some_and(|at| at > now()) && news.digest.is_none(), "told today already: {news:?}");
        core.plan_notifications(tracker(), news.due_at.unwrap()).unwrap();
        mock.set("a", reading("12"));
        assert_eq!(check().await.chapters[0].text, "Chapters 11 and 12 are out");

        // The system showed them.
        core.plan_notifications(tracker(), now() - 1).unwrap();
        assert_eq!(check().await.chapters, []);
        // These were taken back before that.
        mock.set("a", reading("13"));
        core.plan_notifications(tracker(), now() - 1).unwrap();
        core.forget_planned_notifications().unwrap();
        assert_eq!(check().await.chapters[0].text, "Chapter 13 is out");
    });
}

#[test]
fn chapters_that_a_simultaneous_sync_has_shown_are_not_reported() {
    let (_dir, mock, core) = start();
    let entry = |latest: &str| json!({ "status": "reading", "chapter": "10", "latest": latest });
    block_on(async {
        mock.set("a", entry("10"));
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();

        mock.set("a", entry("12"));
        let (synced, new_chapters) = futures::future::join(core.sync(tracker(), true), core.fetch_new_chapters(tracker(), vec![])).await;
        synced.unwrap();
        assert_eq!(new_chapters.unwrap().chapters, []);
    });
}

#[test]
fn pending_changes_are_never_sent_with_the_token_of_another_account() {
    let (_dir, mock, core) = start();
    block_on(async {
        core.login(tracker()).await.unwrap();
        core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();

        // The other user logs in while the sync still waits for the entry.
        mock.library_delay.store(40, SeqCst);
        let login = async {
            futures_timer::Delay::new(Duration::from_millis(5)).await;
            *mock.user.lock().unwrap() = "u2".into();
            core.login(tracker()).await.unwrap()
        };
        let (_, account) = futures::future::join(core.sync(tracker(), false), login).await;
        assert_eq!(account.id, "u2");
        let authorizations = mock.write_authorizations.lock().unwrap().clone();
        assert!(!authorizations.contains(&"Bearer access2".to_owned()), "{authorizations:?}");
    });
}

/// The library was signed out because the login on the device is for somebody else.
#[test]
fn changes_wait_without_an_account_even_if_nobody_knows_whose_login_it_is() {
    let (dir, mock, core) = start();
    block_on(core.login(tracker())).unwrap();
    core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();
    drop(core);
    // The phone crashed while it was written.
    std::fs::write(dir.path().join("data/device.json"), "").unwrap();
    let core = open(&dir, &mock);
    assert!(core.trackers().unwrap()[0].account.is_none(), "the login could be anybody's");
    core.set_tracking(tracker(), item("b"), Some(reading_at("6"))).unwrap();
    assert_eq!(block_on(core.sync(tracker(), false)), Err(CoreError::LoginRequired));
    assert!(mock.library.lock().unwrap().is_empty());
    assert_eq!(core.store.pending_edits("test").unwrap().len(), 2);
    block_on(core.login(tracker())).unwrap();
    block_on(core.sync(tracker(), false)).unwrap();
    assert_eq!((mock.get("a")["chapter"].as_str(), mock.get("b")["chapter"].as_str()), (Some("5"), Some("6")));
}

#[test]
fn a_new_library_never_uses_the_login_of_the_one_before() {
    let (dir, mock, core) = start();
    block_on(core.login(tracker())).unwrap();
    let login = mock.secrets.lock().unwrap().clone();
    drop(core);
    crate::backup::set_aside::move_library_aside(dir.path().join("data").to_string_lossy().into_owned()).unwrap();
    let core = open(&dir, &mock);
    // Installing the tracker again deletes the login, but one that comes with the app can still have it.
    *mock.secrets.lock().unwrap() = login;
    core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();
    assert_eq!(block_on(core.sync(tracker(), false)), Err(CoreError::LoginRequired));
    assert!(mock.library.lock().unwrap().is_empty() && core.library(tracker()).unwrap()[0].is_pending);
}

#[test]
fn a_login_is_only_saved_if_its_owner_can_be_recorded() {
    let (dir, mock, core) = start();
    block_on(core.login(tracker())).unwrap();
    core.set_tracking(tracker(), item("a"), Some(reading_at("5"))).unwrap();
    let login = mock.secrets.lock().unwrap().clone();
    // Writing the file fails, as on a full device.
    std::fs::create_dir(dir.path().join("data/device.json.draft")).unwrap();
    *mock.user.lock().unwrap() = "u2".into();
    assert!(block_on(core.login(tracker())).is_err());
    assert_eq!(*mock.secrets.lock().unwrap(), login, "the library still has the account of before");
}

#[test]
fn categories_turn_notifications_off() {
    let (_dir, mock, core) = start();
    let set_latest = |latest: &str| ["free", "muted", "own", "unchecked"].iter().for_each(|id| mock.set(id, json!({ "status": "reading", "chapter": "10", "latest": latest })));
    block_on(async {
        set_latest("10");
        core.login(tracker()).await.unwrap();
        core.sync(tracker(), true).await.unwrap();
        core.mark_new_chapters_notified(tracker()).unwrap();
        for (name, series) in [("Quiet", &["muted", "own"][..]), ("Finished", &["unchecked"])] {
            core.add_category(tracker(), name.into()).unwrap();
            core.set_category_membership(tracker(), name.into(), series.iter().map(|s| (*s).to_owned()).collect(), true).unwrap();
        }
        core.change_category(tracker(), "Quiet".into(), "notifies".into(), FormValue::Toggle { is_on: false }).unwrap();
        core.change_category(tracker(), "Finished".into(), "checksChapters".into(), FormValue::Toggle { is_on: false }).unwrap();
        core.set_series_options(tracker(), "own".into(), SeriesOptions::default().with_notification_rule(NotificationRule::Each)).unwrap();
        set_latest("11");
        let news = core.fetch_new_chapters(tracker(), vec![]).await.unwrap().chapters.into_iter().map(|n| n.item.id).collect::<Vec<_>>();
        assert_eq!(news, ["free", "own"]);
    });
}
