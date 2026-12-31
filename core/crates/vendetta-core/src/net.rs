//! HTTP requests of plugins: allowed hosts, rate limits, logins and caching. The platform only sends the requests.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_lock::Semaphore;
use url::Url;

use crate::awaited::is_awaited;
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogLevel};
use crate::settings::options::DnsProvider;
use crate::store::Store;
use crate::trackers::auth::Session;
use crate::trackers::manifest::Manifest;

/// Whether a host is in the local network, which needs a permission on some systems. Doesn't include this device itself and VPNs.
#[uniffi::export]
pub fn is_local_network_host(host: String) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_lowercase();
    // Android adds the network interface, as in "fe80::1%wlan0".
    match host.split('%').next().unwrap_or_default().parse() {
        Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_unicast_link_local() || ip.is_unique_local() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_private()),
        Err(_) => host != "localhost" && !host.is_empty() && (!host.contains('.') || [".local", ".lan", ".home", ".home.arpa", ".internal"].iter().any(|end| host.ends_with(end))),
    }
}

/// Whether unencrypted requests to a host are safe: in the local network, on this device, or in Tailscale, which encrypts the connection.
pub(crate) fn is_private_host(host: &str) -> bool {
    let name = host.trim_matches(['[', ']']).trim_end_matches('.').to_lowercase();
    is_local_network_host(name.clone()) || match name.parse() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.octets()[0] == 100 && ip.octets()[1] >> 6 == 1,
        Ok(IpAddr::V6(ip)) => ip.is_loopback(),
        Err(_) => name == "localhost" || name.ends_with(".ts.net"),
    }
}

/// A DNS server that is used through HTTPS.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DnsServer {
    pub url: String,
    /// The IP addresses of the server itself, so that they don't have to be looked up.
    pub addresses: Vec<String>,
}
/// `None` for the DNS of the system.
#[uniffi::export]
pub fn dns_server(lookup: DnsProvider) -> Option<DnsServer> {
    let (host, addresses) = match lookup {
        DnsProvider::System => return None,
        DnsProvider::Cloudflare => ("cloudflare-dns.com", ["1.1.1.1", "1.0.0.1", "2606:4700:4700::1111", "2606:4700:4700::1001"]),
        DnsProvider::Google => ("dns.google", ["8.8.8.8", "8.8.4.4", "2001:4860:4860::8888", "2001:4860:4860::8844"]),
        DnsProvider::Quad9 => ("dns.quad9.net", ["9.9.9.9", "149.112.112.112", "2620:fe::fe", "2620:fe::9"]),
    };
    Some(DnsServer { url: format!("https://{host}/dns-query"), addresses: addresses.map(str::to_owned).into() })
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: Option<Vec<u8>>,
    /// Redirects to other hosts must be rejected. `*` allows all.
    pub allowed_hosts: Vec<String>,
    /// `false` for requests with a login, which must not be mixed with a session in the site's cookies.
    pub uses_cookies: bool,
    /// How long to wait for data. 0 uses the default of the platform.
    pub timeout_seconds: u32,
    /// The platform must cancel larger responses with an error, because a server could send an endless one.
    pub max_bytes: u64,
    /// Whether the user is waiting for the result. Otherwise the platform must not open a site's check, and returns the site's response.
    pub is_awaited: bool,
}
impl HttpRequest {
    /// A GET request with default values. `is_awaited` is that of the work that sends it.
    pub fn get(url: impl Into<String>) -> Self {
        let (method, headers) = ("GET".into(), HashMap::new());
        Self { url: url.into(), method, headers, body: None, allowed_hosts: vec![], uses_cookies: false, timeout_seconds: 0, max_bytes: 50 << 20, is_awaited: is_awaited() }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpResponse {
    pub status: u16,
    /// The names are in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Turns error statuses into errors.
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

const UNTRUSTED_CERTIFICATE: &str = "the certificate isn't trusted";
/// What `Platform::http` has to return if the system refuses the certificate of the host.
#[uniffi::export]
pub fn untrusted_certificate_error() -> CoreError {
    CoreError::Network { reason: UNTRUSTED_CERTIFICATE.into(), is_offline: false }
}
pub(crate) fn is_untrusted_certificate(error: &CoreError) -> bool {
    matches!(error, CoreError::Network { reason, .. } if reason == UNTRUSTED_CERTIFICATE)
}

/// What the host platform provides.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait Platform: Send + Sync {
    async fn http(&self, request: HttpRequest) -> Result<HttpResponse, CoreError>;
    /// Shows a sign-in page in the system browser and returns the url with `callback_scheme` that it opens at the end.
    async fn authorize(&self, url: String, callback_scheme: String) -> Result<String, CoreError>;
    /// Secure storage, such as the Keychain.
    fn secret(&self, key: String) -> Option<String>;
    fn set_secret(&self, key: String, value: Option<String>) -> Result<(), CoreError>;
    /// Writes an entry to the log of the app, and wherever the system collects them.
    fn log(&self, level: LogLevel, area: LogArea, message: String);
}

type InFlightRequests = Mutex<HashMap<String, Arc<async_lock::Mutex<()>>>>;

/// A request that identical ones wait for. The last one that is dropped, also by being cancelled, removes the entry.
struct InFlightRequest<'a> {
    all: &'a InFlightRequests,
    key: &'a str,
    lock: Arc<async_lock::Mutex<()>>,
}
impl Drop for InFlightRequest<'_> {
    fn drop(&mut self) {
        let mut all = self.all.lock().unwrap();
        // Only the map and this one still have a reference.
        if Arc::strong_count(&self.lock) <= 2 {
            all.remove(self.key);
        }
    }
}

/// Whether a rate limit applies to a url. `limit` is a host, optionally with the start of a path.
fn matches_rate_limit(url: &str, limit: &str) -> bool {
    let target = url.trim_start_matches("https://");
    target.strip_prefix(limit).is_some_and(|rest| limit.contains('/') || rest.is_empty() || rest.starts_with(['/', '?', '#', ':']))
}

/// How many requests of a plugin run at the same time. Pages need a few, and the platforms send even fewer to one host at once. The limit is for
/// plugins that request everything in a loop, because every response is in memory until the plugin has read it.
const MAX_PARALLEL_REQUESTS: u32 = 16;

/// Sends the requests of one plugin.
pub struct PluginHttpClient {
    pub platform: Arc<dyn Platform>,
    pub store: Arc<Store>,
    pub tracker: String,
    hosts: Vec<String>,
    manifest: Manifest,
    pub session: Option<Arc<Session>>,
    request_times: Mutex<HashMap<String, VecDeque<Instant>>>,
    in_flight: InFlightRequests,
    parallel_requests: Semaphore,
    /// Low-priority requests need a permit of both.
    parallel_low_priority_requests: Semaphore,
}

impl PluginHttpClient {
    pub fn new(platform: Arc<dyn Platform>, store: Arc<Store>, manifest: Manifest, session: Option<Arc<Session>>) -> Self {
        Self {
            platform,
            store,
            tracker: manifest.id.clone(),
            hosts: manifest.hosts.clone(),
            manifest,
            session,
            request_times: Mutex::default(),
            in_flight: Mutex::default(),
            parallel_requests: Semaphore::new(available_slots(MAX_PARALLEL_REQUESTS, false)),
            parallel_low_priority_requests: Semaphore::new(available_slots(MAX_PARALLEL_REQUESTS, true)),
        }
    }

    /// With `cache_seconds` above 0, successful GET requests are cached, and identical ones that run at the same time are only sent once.
    /// Requests with `is_low_priority` leave a part of the rate limit free for others.
    pub async fn send(&self, mut request: HttpRequest, cache_seconds: u32, is_low_priority: bool) -> Result<HttpResponse> {
        let url = Url::parse(&request.url).map_err(|e| CoreError::plugin(format!("Bad URL {}: {e}", request.url)))?;
        let host = url.host_str().unwrap_or_default().to_owned();
        if url.scheme() != "https" || !self.manifest.allows(&host) {
            return Err(CoreError::plugin(format!("{} is not in this plugin's list of hosts", request.url)));
        }
        request.url = url.to_string();
        // Removed even without a session. Otherwise, plugin code could sign in with another account and send data to it.
        let token_header = self.manifest.auth.as_ref().and_then(|a| a.oauth().token_header.as_deref());
        request.headers.retain(|name, _| !name.eq_ignore_ascii_case("authorization") && !token_header.is_some_and(|custom_header| name.eq_ignore_ascii_case(custom_header)));
        if let Some(session) = self.session.as_ref().filter(|s| s.sends_login_to(&request.url)) {
            return self.send_authenticated(request, session, is_low_priority).await;
        }
        request.allowed_hosts = self.hosts.clone();

        if cache_seconds == 0 || request.method != "GET" {
            return self.send_checked(request, is_low_priority).await;
        }
        let key = request.url.clone();
        let in_flight = InFlightRequest { all: &self.in_flight, key: &key, lock: self.in_flight.lock().unwrap().entry(key.clone()).or_default().clone() };
        let _guard = in_flight.lock.lock().await;
        if let Some(body) = self.store.cached_response(&self.tracker, &key)? {
            return Ok(HttpResponse { status: 200, headers: HashMap::new(), body });
        }
        let response = self.send_checked(request, is_low_priority).await?;
        self.store.cache_response(&self.tracker, &key, &response.body, cache_seconds)?;
        Ok(response)
    }

    /// Whether the login was rejected. Some sites use status 400 for that.
    fn is_login_rejected(response: &HttpResponse) -> bool {
        let has_token_error = || {
            let text = String::from_utf8_lossy(&response.body[..response.body.len().min(500)]).to_lowercase();
            ["invalid token", "invalid_token", "token_expired"].iter().any(|code| text.contains(code))
        };
        response.status == 401 || response.status == 400 && has_token_error()
    }

    /// Sends a request with the login. Redirects aren't allowed, because they could send the login elsewhere, and nothing is cached.
    async fn send_authenticated(&self, mut request: HttpRequest, session: &Arc<Session>, is_low_priority: bool) -> Result<HttpResponse> {
        request.allowed_hosts = vec![];
        request.uses_cookies = false;
        let mut token = session.token(None).await?;
        for is_last_attempt in [false, true] {
            request.headers.extend([session.header(&token)]);
            match self.send_rate_limited(request.clone(), is_low_priority).await? {
                r if !Self::is_login_rejected(&r) => return r.check(&request.url),
                _ if is_last_attempt => return Err(CoreError::LoginRequired),
                _ => token = session.token(Some(&token)).await?,
            }
        }
        unreachable!("the second attempt always returns")
    }

    async fn send_checked(&self, request: HttpRequest, is_low_priority: bool) -> Result<HttpResponse> {
        let url = request.url.clone();
        self.send_rate_limited(request, is_low_priority).await?.check(&url)
    }

    async fn send_rate_limited(&self, request: HttpRequest, is_low_priority: bool) -> Result<HttpResponse> {
        loop {
            let low_priority_permit = if is_low_priority { Some(self.parallel_low_priority_requests.acquire().await) } else { None };
            let permit = self.parallel_requests.acquire().await;
            let Some(wait) = self.reserve_slots(&request.url, is_low_priority) else { return self.platform.http(request).await };
            // Requests to hosts without a rate limit can go first.
            drop((permit, low_priority_permit));
            futures_timer::Delay::new(wait).await;
        }
    }

    /// Takes a slot in the sliding windows of all rate limits for the url, or returns how long to wait before the next attempt.
    fn reserve_slots(&self, url: &str, is_low_priority: bool) -> Option<Duration> {
        let limits: Vec<_> = self.manifest.rate_limits.iter().filter(|l| matches_rate_limit(url, &l.host)).collect();
        let mut windows = self.request_times.lock().unwrap();
        let now = Instant::now();
        let wait = limits.iter().filter_map(|limit| {
            let period = Duration::from_secs(limit.per_seconds.into());
            let window = windows.entry(limit.host.clone()).or_default();
            while window.front().is_some_and(|t| now.duration_since(*t) >= period) {
                window.pop_front();
            }
            let slots = available_slots(limit.requests, is_low_priority);
            // There is a free slot once this request leaves the window.
            (window.len() >= slots).then(|| period - now.duration_since(window[window.len() - slots]))
        }).max();
        if wait.is_none() {
            limits.iter().for_each(|limit| windows.entry(limit.host.clone()).or_default().push_back(now));
        }
        wait
    }
}

/// The number of requests that are allowed at once or in a window. Low-priority requests leave a third free for pages that the user opens meanwhile.
fn available_slots(requests: u32, is_low_priority: bool) -> usize {
    (if is_low_priority { requests - requests / 3 } else { requests }).max(1) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hosts_are_recognized() {
        for host in ["192.168.1.10", "10.0.0.2", "172.20.0.5", "169.254.1.1", "nas", "NAS.local", "server.home.arpa.", "[fe80::1]", "fe80::1%wlan0", "fd12::3"] {
            assert!(is_local_network_host(host.into()), "{host}");
        }
        for host in ["127.0.0.1", "localhost", "::1", "100.100.1.1", "172.32.0.1", "8.8.8.8", "site.example", "local.example", "2001:db8::1", ""] {
            assert!(!is_local_network_host(host.into()), "{host}");
        }
        for host in ["nas", "192.168.1.10", "127.0.0.1", "LOCALHOST", "[::1]", "100.100.1.1", "nas.tail1234.ts.net."] {
            assert!(is_private_host(host), "{host}");
        }
        for host in ["100.128.1.1", "8.8.8.8", "site.example", "ts.net.example", ""] {
            assert!(!is_private_host(host), "{host}");
        }
    }

    #[test]
    fn dns_servers_have_ip_addresses() {
        for provider in DnsProvider::ALL.iter().filter(|l| **l != DnsProvider::System) {
            let server = dns_server(*provider).unwrap();
            assert!(server.url.starts_with("https://") && server.addresses.iter().all(|a| a.parse::<IpAddr>().is_ok()), "{server:?}");
        }
    }

    #[test]
    fn low_priority_requests_leave_free_slots() {
        assert_eq!((available_slots(150, true), available_slots(150, false)), (100, 150));
        assert_eq!((available_slots(1, true), available_slots(0, true)), (1, 1));
    }

    #[test]
    fn rate_limits_match_whole_hosts() {
        assert!(matches_rate_limit("https://api.example/a", "api.example"));
        assert!(matches_rate_limit("https://api.example", "api.example"));
        assert!(!matches_rate_limit("https://api.example.org/a", "api.example"));
        assert!(matches_rate_limit("https://api.example/comic/a", "api.example/comic"));
        assert!(!matches_rate_limit("https://api.example/a", "api.example/comic"));
    }
}
