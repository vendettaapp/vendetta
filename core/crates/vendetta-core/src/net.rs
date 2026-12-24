//! HTTP policy: which hosts, how often, and what to remember. The platform only moves the bytes.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use url::Url;

use crate::error::{CoreError, Result};
use crate::store::Store;
use crate::trackers::auth::Session;
use crate::trackers::manifest::{Manifest, RateLimit};

#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: Option<Vec<u8>>,
    /// Redirects to any other host must be refused. `*` stands for all.
    pub allowed_hosts: Vec<String>,
    /// Off for anything that belongs to a login, which must not mix with what a site remembers about the device.
    pub cookies: bool,
    /// How long to wait for a sign of life; 0 leaves it to the platform.
    pub timeout_seconds: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpResponse {
    pub status: u16,
    /// Names in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Turns failures into errors.
    pub fn check(self, url: &str) -> Result<Self> {
        let header = |name: &str| self.headers.get(name).map(String::as_str);
        match self.status {
            200..=299 => Ok(self),
            429 => Err(CoreError::RateLimited {
                retry_after: header("retry-after").and_then(|v| v.trim().parse().ok()).unwrap_or(60),
            }),
            403 | 503 if header("cf-mitigated") == Some("challenge") => Err(CoreError::Challenge { url: url.to_owned() }),
            status => Err(CoreError::Http { status }),
        }
    }
}

/// What the host platform provides.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait Platform: Send + Sync {
    async fn http(&self, request: HttpRequest) -> Result<HttpResponse, CoreError>;
    /// Shows a sign-in page in the system browser and returns the address it finally opens under `callback_scheme`.
    async fn authorize(&self, url: String, callback_scheme: String) -> Result<String, CoreError>;
    /// Secure storage, such as the Keychain.
    fn secret(&self, key: String) -> Option<String>;
    fn set_secret(&self, key: String, value: Option<String>) -> Result<(), CoreError>;
    fn log(&self, message: String);
}

type Gates = Mutex<HashMap<String, Arc<async_lock::Mutex<()>>>>;

/// One download that others may wait for. Whoever is the last to leave, also by being cancelled, takes it away.
struct Gate<'a> {
    all: &'a Gates,
    key: &'a str,
    own: Arc<async_lock::Mutex<()>>,
}
impl Drop for Gate<'_> {
    fn drop(&mut self) {
        let mut all = self.all.lock().unwrap();
        // The list has one, and this is the other.
        if Arc::strong_count(&self.own) <= 2 {
            all.remove(self.key);
        }
    }
}

/// `limit` is a host, or a host and the start of a path.
fn is_limited(url: &str, limit: &str) -> bool {
    let target = url.trim_start_matches("https://");
    target.strip_prefix(limit).is_some_and(|rest| limit.contains('/') || rest.is_empty() || rest.starts_with(['/', '?', '#', ':']))
}

pub struct Net {
    pub platform: Arc<dyn Platform>,
    pub store: Arc<Store>,
    tracker: String,
    hosts: Vec<String>,
    manifest: Manifest,
    pub session: Option<Arc<Session>>,
    windows: Mutex<HashMap<String, VecDeque<Instant>>>,
    in_flight: Gates,
}

impl Net {
    pub fn new(platform: Arc<dyn Platform>, store: Arc<Store>, manifest: Manifest, session: Option<Arc<Session>>) -> Self {
        Self {
            platform,
            store,
            tracker: manifest.id.clone(),
            hosts: manifest.hosts.clone(),
            manifest,
            session,
            windows: Mutex::default(),
            in_flight: Mutex::default(),
        }
    }

    /// `cache_seconds` above zero keeps a successful GET, and lets identical requests share one download.
    pub async fn send(&self, mut request: HttpRequest, cache_seconds: u32) -> Result<HttpResponse> {
        let url = Url::parse(&request.url).map_err(|e| CoreError::plugin(format!("Bad URL {}: {e}", request.url)))?;
        let host = url.host_str().unwrap_or_default().to_owned();
        if url.scheme() != "https" || !self.manifest.allows(&host) {
            return Err(CoreError::plugin(format!("{} is not in this plugin's list of hosts", request.url)));
        }
        request.url = url.to_string();
        let own = self.session.as_ref().map(|s| s.header("").0);
        request.headers.retain(|name, _| !name.eq_ignore_ascii_case("authorization") && !own.as_ref().is_some_and(|own| name.eq_ignore_ascii_case(own)));
        if let Some(session) = self.session.as_ref().filter(|s| s.covers(&request.url)) {
            return self.send_signed(request, session).await;
        }
        request.allowed_hosts = self.hosts.clone();

        if cache_seconds == 0 || request.method != "GET" {
            return self.fetch(request).await;
        }
        let key = request.url.clone();
        let gate = Gate { all: &self.in_flight, key: &key, own: self.in_flight.lock().unwrap().entry(key.clone()).or_default().clone() };
        let _turn = gate.own.lock().await;
        if let Some(body) = self.store.http_cached(&self.tracker, &key)? {
            return Ok(HttpResponse { status: 200, headers: HashMap::new(), body });
        }
        let response = self.fetch(request).await?;
        self.store.cache_http(&self.tracker, &key, &response.body, cache_seconds)?;
        Ok(response)
    }

    /// Whether the login was refused. Not every site has 401 for that.
    fn refuses_login(response: &HttpResponse) -> bool {
        let says_so = || {
            let text = String::from_utf8_lossy(&response.body[..response.body.len().min(500)]).to_lowercase();
            ["invalid token", "invalid_token", "token_expired"].iter().any(|code| text.contains(code))
        };
        response.status == 401 || response.status == 400 && says_so()
    }

    /// Never cached, and never redirected: the login must not travel anywhere else.
    async fn send_signed(&self, mut request: HttpRequest, session: &Arc<Session>) -> Result<HttpResponse> {
        request.allowed_hosts = vec![];
        request.cookies = false;
        let mut token = session.token(None).await?;
        for last in [false, true] {
            request.headers.extend([session.header(&token)]);
            match self.answer(request.clone()).await? {
                r if !Self::refuses_login(&r) => return r.check(&request.url),
                _ if last => return Err(CoreError::LoginRequired),
                _ => token = session.token(Some(&token)).await?,
            }
        }
        unreachable!("the second attempt always returns")
    }

    async fn fetch(&self, request: HttpRequest) -> Result<HttpResponse> {
        let url = request.url.clone();
        self.answer(request).await?.check(&url)
    }

    async fn answer(&self, request: HttpRequest) -> Result<HttpResponse> {
        for limit in self.manifest.rate_limits.iter().filter(|l| is_limited(&request.url, &l.host)) {
            while let Some(wait) = self.reserve(limit) {
                futures_timer::Delay::new(wait).await;
            }
        }
        self.platform.http(request).await
    }

    /// Takes a slot in the sliding window, or says how long to wait for one.
    fn reserve(&self, limit: &RateLimit) -> Option<Duration> {
        let period = Duration::from_secs(limit.per_seconds.into());
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(limit.host.clone()).or_default();
        let now = Instant::now();
        while window.front().is_some_and(|t| now.duration_since(*t) >= period) {
            window.pop_front();
        }
        if window.len() < limit.requests.max(1) as usize {
            window.push_back(now);
            return None;
        }
        window.front().map(|t| period - now.duration_since(*t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_for_whole_hosts() {
        assert!(is_limited("https://api.example/a", "api.example"));
        assert!(is_limited("https://api.example", "api.example"));
        assert!(!is_limited("https://api.example.org/a", "api.example"));
        assert!(is_limited("https://api.example/comic/a", "api.example/comic"));
        assert!(!is_limited("https://api.example/a", "api.example/comic"));
    }
}
