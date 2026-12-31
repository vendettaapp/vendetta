//! The servers that the user adds: their addresses and logins, and how requests are sent to them. The APIs are in `komga`, `kavita` and
//! `suwayomi`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::error::{CoreError, Result, SourceFault};
use crate::jobs::lock;
use crate::log::LogArea;
use crate::net::{HttpRequest, HttpResponse, Platform, is_private_host, is_untrusted_certificate};
use crate::sources::catalog::{FilterChange, SourceListing, SourceFilter, SortState, SourceDetails};
use crate::sources::extensions::SCHEME;
use crate::sources::kavita::Kavita;
use crate::sources::komga::Komga;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::progress::RemoteProgress;
use crate::sources::suwayomi::Suwayomi;
use crate::sources::{ReadingSource, SourceLink, SourceBackend, SourceProvider, SourceResults, problems};
use crate::{Vendetta, t};

const SERVERS_KEY: &str = "servers";
/// The id of the Suwayomi server. There can only be one.
pub(crate) const SUWAYOMI: &str = "suwayomi";
/// The end of an image url that asks Komga for another format.
pub(crate) const CONVERT_TO_JPEG: &str = "&convert=jpeg";
/// The header with the token of a session.
const KOMGA_SESSION: &str = "x-auth-token";
/// How long a base URL that worked is used before the server is probed again.
const BASE_URL_MAX_AGE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ServerKind {
    Komga,
    Kavita,
    Suwayomi,
}

/// The labels and texts of the form for connecting a server.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ServerForm {
    /// An example of an address.
    pub url_example: String,
    /// The label of the user name. `None` if the server only needs a key.
    pub user_label: Option<String>,
    pub is_user_email: bool,
    pub password_label: String,
    /// Whether a login is required.
    pub requires_login: bool,
    pub description: String,
    /// The label of the link to `website_url`.
    pub website_label: String,
    pub website_url: String,
}

fn all_server_kinds() -> Vec<ServerKind> {
    vec![ServerKind::Komga, ServerKind::Kavita, ServerKind::Suwayomi]
}
#[uniffi::export]
impl ServerKind {
    pub fn label(&self) -> String {
        match self {
            Self::Komga => t::servers::KOMGA,
            Self::Kavita => t::servers::KAVITA,
            Self::Suwayomi => t::servers::SUWAYOMI,
        }.into()
    }
    /// The backend that lists the sources of this server.
    pub fn source_backend(&self) -> SourceBackend {
        if *self == Self::Suwayomi { SourceBackend::Server } else { SourceBackend::MediaServer }
    }
    pub fn form(&self) -> ServerForm {
        let form = |port: u32, description: String, website_url: &str| ServerForm {
            url_example: format!("192.168.1.10:{port}"),
            user_label: Some(t::servers::EMAIL.into()),
            is_user_email: true,
            password_label: t::sources::PASSWORD.into(),
            requires_login: true,
            description,
            website_label: t::servers::get(self.label()),
            website_url: website_url.into(),
        };
        match self {
            Self::Komga => form(25600, t::servers::KOMGA_TEXT.into(), "https://komga.org"),
            Self::Kavita => ServerForm { user_label: None, is_user_email: false, password_label: t::servers::KEY.into(), ..form(5000, t::servers::KAVITA_TEXT.into(), "https://www.kavitareader.com") },
            Self::Suwayomi => ServerForm {
                user_label: Some(t::sources::USER_NAME_IF_IT_HAS.into()),
                is_user_email: false,
                requires_login: false,
                ..form(4567, t::sources::SUWAYOMI_IS_A_FREE_PROGRAM.into(), "https://github.com/Suwayomi/Suwayomi-Server")
            },
        }
    }
}
impl ServerKind {
    /// The error text if there is another server at the address.
    fn not_found_message(self) -> &'static str {
        match self {
            Self::Komga => t::servers::NO_KOMGA.get(),
            Self::Kavita => t::servers::NO_KAVITA.get(),
            Self::Suwayomi => t::sources::THERE_IS_NO_SUWAYOMI_SERVER_AT.get(),
        }
    }
    /// The start of the ids of these servers. Ids are stored, so this must not change.
    pub(crate) fn id_prefix(self) -> &'static str {
        match self {
            Self::Komga => "komga",
            Self::Kavita => "kavita",
            Self::Suwayomi => SUWAYOMI,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SourceServer {
    /// For media servers, this is also the id of their only source.
    pub id: String,
    pub kind: ServerKind,
    #[serde(skip)]
    pub name: String,
    pub url: String,
    /// A second address, used if the first one doesn't respond.
    #[serde(default)]
    #[serde(rename = "away")]
    pub remote_url: Option<String>,
    #[serde(rename = "user")]
    pub user_name: Option<String>,
    /// Disconnected servers stay in the list, so that links to them work again once they are reconnected.
    #[serde(default)]
    #[serde(rename = "is_gone")]
    pub is_disconnected: bool,
    /// The `WWW-Authenticate` headers of proxies in front of the server that ask for a login. The user has agreed to send the login to these.
    #[serde(default)]
    #[serde(rename = "gates")]
    pub proxy_realms: Vec<String>,
}
impl SourceServer {
    /// The keys of the first servers are from versions that only supported one of each kind.
    pub(crate) fn secret_key(&self) -> String {
        match self.id.as_str() {
            SUWAYOMI => "source-server".into(),
            "komga" => "komga-server".into(),
            id => format!("server-{id}"),
        }
    }
    /// The local URL comes first.
    fn urls(&self) -> impl Iterator<Item = &String> {
        [&self.url].into_iter().chain(&self.remote_url)
    }
    fn has_url(&self, url: &str) -> bool {
        self.urls().any(|u| u == url)
    }
    /// Whether the login was entered for the origin (scheme, host and port) of this url.
    fn has_login_for_origin(&self, url: &str) -> bool {
        let origin_of = |url: &str| Url::parse(url).ok().map(|u| u.origin());
        self.urls().any(|u| origin_of(u) == origin_of(url))
    }
}
/// Whether the saved login can be used for the addresses that the user has typed. It only belongs to the origins it was entered for. For any
/// other, the user has to type it again.
#[uniffi::export]
pub fn can_reuse_login(server: SourceServer, address: String, away: String) -> bool {
    !server.is_disconnected && [address, away].iter().filter(|a| !a.trim().is_empty()).all(|a| parse_server_url(a).is_some_and(|a| server.has_login_for_origin(&a)))
}
/// Whether requests to the typed address would be sent unencrypted over the internet.
#[uniffi::export]
pub fn is_insecure_url(address: String) -> bool {
    parse_server_url(&address).is_some_and(|a| a.starts_with("http:") && !Url::parse(&a).is_ok_and(|u| u.host_str().is_some_and(is_private_host)))
}
/// The url as a user would type it, without the scheme if `parse_server_url` adds the same one.
#[uniffi::export]
pub fn display_url(url: String) -> String {
    url.split_once("://").map(|(_, rest)| rest.to_owned()).filter(|rest| parse_server_url(rest).is_some_and(|a| a == url)).unwrap_or(url)
}

/// What the user has typed into the form.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerInput {
    pub kind: ServerKind,
    pub url: String,
    /// The second address. Can be empty.
    pub remote_url: String,
    pub user_name: String,
    /// Empty to keep the saved password.
    pub password: String,
}

#[uniffi::export]
impl Vendetta {
    /// The connected servers.
    pub fn servers(&self) -> Result<Vec<SourceServer>> {
        let mut all = self.saved_servers()?;
        all.retain(|s| !s.is_disconnected);
        let names: Vec<_> = all.iter().map(|s| {
            let host = |s: &SourceServer| Url::parse(&s.url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
            let others: Vec<_> = all.iter().filter(|o| o.kind == s.kind && o.id != s.id).collect();
            let shares_host = others.iter().any(|o| host(o) == host(s));
            if others.is_empty() { s.kind.label() } else { format!("{} · {}", s.kind.label(), if shares_host { display_url(s.url.clone()) } else { host(s) }) }
        }).collect();
        all.iter_mut().zip(names).for_each(|(s, name)| s.name = name);
        Ok(all)
    }

    /// The kinds of servers that can be added. Only one Suwayomi server is supported.
    pub fn available_server_kinds(&self) -> Result<Vec<ServerKind>> {
        let known = self.servers()?;
        Ok(all_server_kinds().into_iter().filter(|k| *k != ServerKind::Suwayomi || known.iter().all(|s| s.kind != *k)).collect())
    }
    /// Clears the cached connections, because another device can have the local address of a server in the new network.
    pub fn on_network_changed(&self) {
        lock(&self.server_connections).clear();
        lock(&self.job_state.unresponsive_servers).clear();
    }

    /// Returns a server by id. Also finds disconnected ones, and returns a placeholder for ids that a backup of another device refers to.
    pub fn server(&self, id: String) -> Result<SourceServer> {
        if let Some(server) = self.servers()?.into_iter().chain(self.saved_servers()?).find(|s| s.id == id) {
            return Ok(if server.name.is_empty() { SourceServer { name: server.kind.label(), ..server } } else { server });
        }
        let kind = all_server_kinds().into_iter().find(|k| id.starts_with(k.id_prefix())).unwrap_or(ServerKind::Komga);
        Ok(SourceServer { id, kind, name: kind.label(), url: String::new(), remote_url: None, user_name: None, is_disconnected: true, proxy_realms: vec![] })
    }
    /// Connects to a server and saves it if that works. With `id`, changes that server, which keeps its links.
    /// The login is only sent to the addresses that were typed together with it.
    pub async fn connect_server(&self, entry: ServerInput, id: Option<String>) -> Result<SourceServer> {
        let parse_url = |typed: &str| parse_server_url(typed).ok_or_else(|| CoreError::plugin(t::sources::no_server_address(&entry.kind.form().url_example)));
        let (url, user) = (parse_url(&entry.url)?, entry.user_name.trim());
        let remote_url = if entry.remote_url.trim().is_empty() { None } else { Some(parse_url(&entry.remote_url)?).filter(|a| *a != url) };
        let saved = self.saved_servers()?;
        let previous = saved.iter().find(|s| match &id {
            Some(id) => s.id == *id,
            None => s.kind == entry.kind && (s.has_url(&url) || s.kind == ServerKind::Suwayomi),
        });
        let reused = previous.filter(|_| id.is_some() && entry.password.is_empty()).and_then(|s| Some((s, self.server_password(s)?)));
        let mut server = SourceServer {
            id: previous.map(|s| s.id.clone()).or(id).unwrap_or_else(|| new_server_id(entry.kind, &url, &saved)),
            kind: entry.kind, name: String::new(), url, remote_url,
            user_name: (!user.is_empty()).then(|| user.to_owned()),
            is_disconnected: false,
            proxy_realms: reused.as_ref().map(|(s, _)| s.proxy_realms.clone()).unwrap_or_default(),
        };
        // Before anything is sent to it.
        hide_from_log(&server);
        crate::log::hide_secret(&entry.password);
        let has_secret = server.user_name.is_some() || entry.kind.form().user_label.is_none();
        if has_secret && reused.as_ref().is_some_and(|(s, _)| !server.urls().all(|a| s.has_login_for_origin(a))) {
            return Err(CoreError::plugin(t::servers::LOGIN_AGAIN.get()));
        }
        let is_typed = !entry.password.is_empty();
        let password = Some(entry.password).filter(|p| !p.is_empty()).or(reused.map(|(_, password)| password)).filter(|_| has_secret);
        // Uses separate connections: with the shared ones, the login of the saved server could be sent to an address that is only being tried.
        let mut access = ServerAccess { platform: self.platform.clone(), connections: Arc::default(), server: server.clone(), password: password.clone() };
        let proxy_realms = access.probe_urls().await.map_err(|e| match e {
            CoreError::Network { is_offline: false, .. } if !entry.url.contains("://") && server.url.starts_with("https:") && !is_untrusted_certificate(&e) => CoreError::plugin(t::servers::NO_HTTPS.get()),
            e => problems::with_backend(entry.kind.source_backend(), e),
        })?;
        if !proxy_realms.is_empty() {
            // The owner of the proxy is unknown, so the user has to confirm by typing the password that the login belongs there.
            if !is_typed {
                return Err(CoreError::plugin(t::servers::GATE.get()));
            }
            server.proxy_realms = proxy_realms;
            access.server = server.clone();
        }
        let connections = access.connections.clone();
        provider_for(access).check_connection().await.map_err(|e| problems::with_backend(entry.kind.source_backend(), e))?;
        // Deletes the password first, so that a crash never leaves a new address with an old password or the other way round.
        self.platform.set_secret(server.secret_key(), None)?;
        self.save_server(server.clone())?;
        self.record_server_access(&server)?;
        self.platform.set_secret(server.secret_key(), password)?;
        let connection = lock(&connections).remove(&server.id).unwrap_or_default();
        lock(&self.server_connections).insert(server.id.clone(), connection);
        self.migrate_image_urls()?;
        self.store.clear_backoff(None)?;
        self.platform.log_note(LogArea::Sources, format!("Connected to a {} server", server.kind.label()));
        Ok(self.servers()?.into_iter().find(|s| s.id == server.id).unwrap_or(server))
    }
    pub fn disconnect_server(&self, id: String) -> Result<()> {
        let Some(server) = self.saved_servers()?.into_iter().find(|s| s.id == id) else { return Ok(()) };
        self.platform.set_secret(server.secret_key(), None)?;
        lock(&self.server_connections).remove(&id);
        self.platform.log_note(LogArea::Sources, format!("Disconnected from a {} server", server.kind.label()));
        let server = SourceServer { is_disconnected: true, ..server };
        self.record_server_access(&server)?;
        self.save_server(server)
    }
}

/// Keeps the addresses of a server and the name of the user out of the log.
pub(crate) fn hide_from_log(server: &SourceServer) {
    server.urls().for_each(|url| crate::log::hide_host_of(url));
    server.user_name.iter().for_each(|name| crate::log::hide_name(name));
}

impl Vendetta {
    /// All saved servers, including disconnected ones.
    pub(crate) fn saved_servers(&self) -> Result<Vec<SourceServer>> {
        Ok(self.store.setting(SERVERS_KEY)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(crate) fn save_server(&self, server: SourceServer) -> Result<()> {
        hide_from_log(&server);
        let mut servers = self.saved_servers()?;
        match servers.iter_mut().find(|s| s.id == server.id) {
            Some(saved) => *saved = server,
            None => servers.push(server),
        }
        self.store.set_setting(SERVERS_KEY, Some(&serde_json::to_string(&servers).map_err(CoreError::internal)?))
    }
    /// Replaces the server's address in image urls by its id. Older versions and their backups have the address in them.
    pub(crate) fn migrate_image_urls(&self) -> Result<()> {
        self.saved_servers()?.iter().try_for_each(|s| self.store.replace_image_url_prefix(&format!("{}/api/", s.url), &format!("{SCHEME}://{}/api/", s.id)))
    }
    fn server_access(&self, server: SourceServer, password: Option<String>) -> ServerAccess {
        ServerAccess { platform: self.platform.clone(), connections: self.server_connections.clone(), server, password }
    }
    fn accesses_for(&self, backend: SourceBackend) -> Result<Vec<ServerAccess>> {
        let servers = self.servers()?.into_iter().filter(|s| s.kind.source_backend() == backend);
        Ok(servers.map(|s| { let password = self.server_password(&s); self.server_access(s, password) }).collect())
    }
    pub(crate) fn has_server(&self, backend: SourceBackend) -> Result<bool> {
        Ok(self.servers()?.iter().any(|s| s.kind.source_backend() == backend))
    }
    pub(crate) fn server_provider(&self, backend: SourceBackend) -> Result<Arc<dyn SourceProvider>> {
        let servers = self.accesses_for(backend)?;
        if backend == SourceBackend::MediaServer {
            return Ok(Arc::new(MediaServers(servers.into_iter().map(|a| (a.server.id.clone(), provider_for(a))).collect())));
        }
        servers.into_iter().next().map(provider_for).ok_or_else(|| problems::with_backend(backend, CoreError::source_fault(SourceFault::NoServerConfigured)))
    }
    /// Loads an image from a url made by `ServerAccess::image_url`. `None` if the url has no known server in it.
    pub(crate) async fn fetch_server_image(&self, url: &Url) -> Option<Result<Vec<u8>>> {
        let id = url.host_str()?;
        let server = self.servers().ok()?.into_iter().find(|s| s.id == id)?;
        let backend = server.kind.source_backend();
        let password = self.server_password(&server);
        Some(self.server_access(server, password).fetch_image(url).await.map_err(|e| problems::with_backend(backend, e)))
    }
}

/// A new id such as "kavita", or "kavita-192-168-1-10-5000" for further servers. Ids are used as hosts in image urls.
fn new_server_id(kind: ServerKind, url: &str, known: &[SourceServer]) -> String {
    let prefix = kind.id_prefix().to_owned();
    let address = url.split_once("://").map_or(url, |(_, rest)| rest);
    let parts: Vec<_> = address.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).map(str::to_ascii_lowercase).collect();
    let with_address = format!("{prefix}-{}", parts.join("-"));
    // A server that has moved keeps the id with its old address, so this one can be taken.
    let numbered = (2..).map(|n| format!("{with_address}-{n}"));
    [prefix, with_address.clone()].into_iter().chain(numbered).find(|id| known.iter().all(|s| s.id != *id)).unwrap_or(with_address)
}

fn provider_for(access: ServerAccess) -> Arc<dyn SourceProvider> {
    match access.server.kind {
        ServerKind::Komga => Arc::new(Komga(access)),
        ServerKind::Kavita => Arc::new(Kavita(access)),
        ServerKind::Suwayomi => Arc::new(Suwayomi(access)),
    }
}

/// The state of the connections to servers, by server id. Only kept in memory.
pub(crate) type ServerConnections = Mutex<HashMap<String, ServerConnection>>;
#[derive(Default, Clone)]
pub(crate) struct ServerConnection {
    /// The url that worked, and when it was checked.
    base_url: Option<(String, Instant)>,
    /// The access token of Suwayomi, which expires after a few minutes, or the session of Komga.
    token: Option<String>,
}

/// What responds at an address.
enum ProbeResult {
    /// The server itself, or a host with a valid certificate for its address.
    Server,
    /// A proxy that requires a login first, with its `WWW-Authenticate` header.
    Proxy(String),
    Other,
}

/// Sends requests to one server.
pub(crate) struct ServerAccess {
    platform: Arc<dyn Platform>,
    connections: Arc<ServerConnections>,
    pub server: SourceServer,
    password: Option<String>,
}
impl ServerAccess {
    /// The url to use now: the first one where the server responds. The login isn't sent before this is checked, because in another network,
    /// some other device can have the server's local address.
    async fn base_url(&self) -> Result<String> {
        let cached = lock(&self.connections).get(&self.server.id).and_then(|r| r.base_url.clone());
        // The user may have changed the addresses since.
        if let Some((url, checked_at)) = cached && checked_at.elapsed() < BASE_URL_MAX_AGE && self.server.has_url(&url) {
            return Ok(url);
        }
        let mut first_error = None;
        let mut urls = self.server.urls().peekable();
        while let Some(url) = urls.next() {
            let is_last = urls.peek().is_none();
            // With https, the certificate proves that it is the right server.
            let result = if is_last && url.starts_with("https:") { Ok(ProbeResult::Server) } else { self.probe(url, if is_last { 20 } else { 3 }).await };
            match result {
                Ok(ProbeResult::Server) => {
                    self.cache_base_url(url);
                    return Ok(url.clone());
                }
                Ok(ProbeResult::Proxy(_) | ProbeResult::Other) => first_error = first_error.or(Some(CoreError::Network { reason: "something else is at its address".into(), is_offline: false })),
                Err(e) if e.is_offline() => return Err(e),
                Err(e) => first_error = first_error.or(Some(e)),
            }
        }
        Err(first_error.unwrap_or(CoreError::source_fault(SourceFault::NoServerConfigured)))
    }
    fn cache_base_url(&self, url: &str) {
        lock(&self.connections).entry(self.server.id.clone()).or_default().base_url = Some((url.to_owned(), Instant::now()));
    }
    /// Checks the addresses that the user has typed. One of them has to respond, because the other one often isn't reachable from the same
    /// network. Returns the `WWW-Authenticate` headers of new proxies, which hide what is behind them.
    async fn probe_urls(&self) -> Result<Vec<String>> {
        let probes = self.server.urls().map(|a| async move { (a, self.probe(a, 10).await) });
        let (mut base_url, mut first_error, mut proxy_realms) = (None, None, vec![]);
        for (url, result) in futures_util::future::join_all(probes).await {
            match result {
                Ok(ProbeResult::Server) => base_url = base_url.or(Some(url)),
                Ok(ProbeResult::Proxy(_)) if self.server.user_name.is_none() => return Err(self.login_error()),
                Ok(ProbeResult::Proxy(realm)) => {
                    base_url = base_url.or(Some(url));
                    proxy_realms.push(realm);
                }
                Ok(ProbeResult::Other) => {
                    let message = self.server.kind.not_found_message();
                    return Err(CoreError::plugin(if self.server.remote_url.is_some() { format!("{}: {message}", display_url(url.clone())) } else { message.into() }));
                }
                Err(e @ (CoreError::Network { is_offline: false, .. } | CoreError::Http { .. } | CoreError::Source { fault: SourceFault::LocalNetworkDenied, .. })) => first_error = first_error.or(Some(e)),
                Err(e) => return Err(e),
            }
        }
        match (base_url, first_error) {
            (None, Some(e)) => Err(e),
            (base, _) => {
                base.into_iter().for_each(|b| self.cache_base_url(b));
                Ok(proxy_realms)
            }
        }
    }
    /// Checks what is at `address` with a request that doesn't need the login and doesn't send it.
    async fn probe(&self, base_url: &str, timeout_seconds: u32) -> Result<ProbeResult> {
        let (path, body) = match self.server.kind {
            ServerKind::Komga => ("/api/v1/claim", None),
            ServerKind::Kavita => ("/api/Admin/exists", None),
            ServerKind::Suwayomi => ("/api/graphql", Some(json!({ "query": "{ aboutServer { name } }" }))),
        };
        let request = HttpRequest {
            method: if body.is_some() { "POST" } else { "GET" }.into(),
            headers: HashMap::from([("content-type".to_owned(), "application/json".to_owned())]),
            body: body.map(|b| b.to_string().into_bytes()),
            timeout_seconds,
            ..HttpRequest::get(format!("{base_url}{path}"))
        };
        let HttpResponse { status, headers, body } = self.platform.http(request).await?;
        if status >= 500 {
            // This is how a proxy responds if the server isn't running.
            return Err(CoreError::Http { status });
        }
        if base_url.starts_with("https:") {
            return Ok(if matches!(status, 300..400 | 404) { ProbeResult::Other } else { ProbeResult::Server });
        }
        let kind = self.server.kind;
        if let Some(header) = headers.get("www-authenticate").map(|w| w.trim()) && status == 401 && kind != ServerKind::Kavita && header.to_lowercase().starts_with("basic") {
            // Suwayomi sends exactly "Basic" if it requires a login. Proxies also send a realm.
            let is_known = kind == ServerKind::Suwayomi && header == "Basic" || self.server.proxy_realms.iter().any(|g| g == header);
            return Ok(if is_known { ProbeResult::Server } else { ProbeResult::Proxy(header.to_owned()) });
        }
        let response: Value = serde_json::from_slice(&body).unwrap_or_default();
        let is_server = match kind {
            ServerKind::Komga => response["isClaimed"].is_boolean(),
            ServerKind::Kavita => response.is_boolean(),
            ServerKind::Suwayomi => response["data"]["aboutServer"]["name"].is_string(),
        };
        Ok(if is_server && status == 200 { ProbeResult::Server } else { ProbeResult::Other })
    }
    fn auth_header(&self) -> Option<(&'static str, String)> {
        let password = self.password.as_deref().unwrap_or_default();
        if self.server.kind == ServerKind::Kavita {
            return Some(("x-api-key", password.to_owned()));
        }
        if self.server.kind == ServerKind::Suwayomi && let Some(token) = self.token() {
            return Some(("authorization", format!("Bearer {token}")));
        }
        let user = self.server.user_name.as_ref()?;
        Some(("authorization", format!("Basic {}", BASE64_STANDARD.encode(format!("{user}:{password}")))))
    }
    fn token(&self) -> Option<String> {
        lock(&self.connections).get(&self.server.id)?.token.clone()
    }
    /// Sends a GET request, or a POST request if there is a `body`. `path` starts with a slash.
    pub async fn send(&self, path: &str, body: Option<&Value>, timeout_seconds: u32) -> Result<HttpResponse> {
        self.send_request(self.auth_header(), if body.is_some() { "POST" } else { "GET" }, path, body, timeout_seconds).await
    }
    /// Sends a request that changes something on the server. A body of `null` isn't sent.
    pub async fn send_update(&self, method: &str, path: &str, body: Value) -> Result<()> {
        let response = self.send_request(self.auth_header(), method, path, Some(&body).filter(|b| !b.is_null()), 30).await?;
        if matches!(response.status, 401 | 403) { Err(self.login_error()) } else { check_response(response).map(drop) }
    }
    async fn send_request(&self, auth_header: Option<(&str, String)>, method: &str, path: &str, body: Option<&Value>, timeout_seconds: u32) -> Result<HttpResponse> {
        let mut headers = HashMap::from([("content-type".to_owned(), "application/json".to_owned())]);
        // Checking the password is slow, which Komga skips for a session that it has started. It starts a new one if it doesn't know the token.
        if self.server.kind == ServerKind::Komga && auth_header.is_some() {
            headers.insert(KOMGA_SESSION.into(), self.token().unwrap_or_else(|| "new".into()));
        }
        headers.extend(auth_header.map(|(name, value)| (name.to_owned(), value)));
        let request = HttpRequest {
            method: method.into(),
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            timeout_seconds,
            ..HttpRequest::get(format!("{}{path}", self.base_url().await?))
        };
        let mut result = self.platform.http(request.clone()).await;
        // Komga answers with a sentence and status 200 if a session has ended, such as after a new password. It doesn't do what was asked then.
        if self.server.kind == ServerKind::Komga && result.as_ref().is_ok_and(|r| r.headers.get(KOMGA_SESSION).is_some_and(String::is_empty)) {
            let headers = request.headers.iter().map(|(k, v)| (k.clone(), if k == KOMGA_SESSION { "new".into() } else { v.clone() })).collect();
            result = self.platform.http(HttpRequest { headers, ..request }).await;
        }
        if self.server.kind == ServerKind::Komga && let Some(session) = result.as_ref().ok().and_then(|r| r.headers.get(KOMGA_SESSION)) {
            lock(&self.connections).entry(self.server.id.clone()).or_default().token = Some(session.clone());
        }
        // Probes the server again before the next request, as something else could be at the address now.
        if !result.as_ref().is_ok_and(|r| (200..300).contains(&r.status)) && let Some(r) = lock(&self.connections).get_mut(&self.server.id) {
            r.base_url = None;
        }
        result
    }
    /// Requests `path` and parses the response as JSON.
    pub async fn fetch_json<T: DeserializeOwned>(&self, path: &str, body: Option<Value>) -> Result<T> {
        let response = self.send(path, body.as_ref(), 30).await?;
        if matches!(response.status, 401 | 403) {
            return Err(self.login_error());
        }
        serde_json::from_slice(&check_response(response)?.body).map_err(|e| CoreError::plugin(t::servers::odd_answer(e)))
    }
    /// The error if the server rejects the login.
    pub fn login_error(&self) -> CoreError {
        let reason = match (self.server.kind, &self.server.user_name) {
            (ServerKind::Kavita, _) => t::servers::KEY_IS_REFUSED,
            (_, Some(_)) => t::sources::THE_SERVER_REFUSED_THE_USER_NAME,
            (_, None) => t::sources::THE_SERVER_WANTS_A_USER_NAME,
        };
        CoreError::Source { fault: SourceFault::ServerLoginFailed, failed_source: None, reason: Some(reason.into()) }
    }
    /// Requests an access token, which newer Suwayomi servers require. Returns whether there is one now.
    pub async fn fetch_token(&self) -> Result<bool> {
        let (Some(user), Some(password)) = (&self.server.user_name, &self.password) else { return Ok(false) };
        let query = "mutation($user: String!, $password: String!) { login(input: { username: $user, password: $password }) { accessToken } }";
        let body = json!({ "query": query, "variables": { "user": user, "password": password } });
        let response: Value = serde_json::from_slice(&self.send_request(None, "POST", "/api/graphql", Some(&body), 30).await?.body).unwrap_or_default();
        let token = response["data"]["login"]["accessToken"].as_str().map(str::to_owned);
        let is_signed_in = token.is_some();
        lock(&self.connections).entry(self.server.id.clone()).or_default().token = token;
        Ok(is_signed_in)
    }

    /// The url of an image on the server. It has the id instead of the address, so it stays valid if the server moves, and never contains the
    /// login.
    pub fn image_url(&self, path: &str) -> String {
        format!("{SCHEME}://{}{path}", self.server.id)
    }
    async fn fetch_image(&self, url: &Url) -> Result<Vec<u8>> {
        let mut path = url.path().to_owned();
        let queries: Vec<_> = url.query().map(str::to_owned).into_iter().chain(self.api_key_query()).collect();
        if !queries.is_empty() {
            path = format!("{path}?{}", queries.join("&"));
        }
        // The server may have to load the page from a slow website first.
        let mut response = self.send(&path, None, 90).await?;
        // Komga can't convert every format, such as AVIF without an extra library. Newer phones show these themselves.
        if response.status == 404 && let Some(original) = path.strip_suffix(CONVERT_TO_JPEG) {
            response = self.send(original, None, 90).await?;
        }
        if response.status == 401 && self.server.kind == ServerKind::Suwayomi && self.fetch_token().await? {
            response = self.send(&path, None, 90).await?;
        }
        if response.status == 401 {
            return Err(self.login_error());
        }
        Ok(check_response(response)?.body)
    }
    /// Some versions of Kavita ignore the header for images, so the key is also sent in the query.
    fn api_key_query(&self) -> Option<String> {
        let key: String = url::form_urlencoded::byte_serialize(self.password.as_deref()?.as_bytes()).collect();
        (self.server.kind == ServerKind::Kavita).then(|| format!("apiKey={key}"))
    }
}

/// Turns error responses into errors without the url, which can contain the key. Site checks become plain HTTP errors, because the cookies
/// from solving them wouldn't be sent with later requests.
pub(crate) fn check_response(response: HttpResponse) -> Result<HttpResponse> {
    let status = response.status;
    response.check("").map_err(|e| if matches!(e, CoreError::Challenge { .. }) { CoreError::Http { status } } else { e })
}

/// All media servers. Each one is a source.
struct MediaServers(Vec<(String, Arc<dyn SourceProvider>)>);
impl MediaServers {
    fn provider(&self, source: &str) -> Result<&Arc<dyn SourceProvider>> {
        self.0.iter().find(|(id, _)| id == source).map(|(_, p)| p).ok_or_else(|| CoreError::source_fault(SourceFault::NoServerConfigured))
    }
}
#[async_trait::async_trait]
impl SourceProvider for MediaServers {
    async fn check_connection(&self) -> Result<()> {
        Ok(())
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        let mut sources = vec![];
        for (_, provider) in &self.0 {
            sources.extend(provider.sources().await?);
        }
        Ok(sources)
    }
    async fn search_with_filters(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        self.provider(source)?.search_with_filters(source, query, filters, page).await
    }
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        self.provider(source)?.fetch_listing(source, listing, page).await
    }
    async fn fetch_filters(&self, source: &str) -> Result<Vec<SourceFilter>> {
        self.provider(source)?.fetch_filters(source).await
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        self.provider(&link.source)?.fetch_details(link).await
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        self.provider(&link.source)?.fetch_chapters(link).await
    }
    async fn fetch_pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        self.provider(source)?.fetch_pages(source, chapter).await
    }
    async fn chapter_url(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        self.provider(&link.source)?.chapter_url(link, chapter).await
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        self.provider(&link.source)?.fetch_progress(link).await
    }
    async fn fetch_chapter_progress(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<RemoteProgress>> {
        self.provider(&link.source)?.fetch_chapter_progress(link, chapter).await
    }
    async fn save_progress(&self, link: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        self.provider(&link.source)?.save_progress(link, chapter, progress).await
    }
    async fn mark_chapters(&self, link: &SourceLink, chapters: &[&SourceChapter], is_read: bool) -> Result<()> {
        self.provider(&link.source)?.mark_chapters(link, chapters, is_read).await
    }
}

/// Completes a typed address. The default is http for private hosts, which rarely have a certificate, and https for all others.
pub(crate) fn parse_server_url(address: &str) -> Option<String> {
    let address = address.trim();
    let with_scheme = |scheme: &str| Url::parse(&format!("{scheme}://{address}")).ok();
    let url = if address.contains("://") {
        Url::parse(address).ok()?
    } else {
        let (http, https) = (with_scheme("http")?, with_scheme("https")?);
        let host = http.host_str()?;
        // Tailscale provides certificates for its host names, which are used on the default port.
        let is_secure = http.port() == Some(443) || https.port().is_none() && host.ends_with(".ts.net");
        if is_private_host(host) && !is_secure { http } else { https }
    };
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() || !url.username().is_empty() {
        return None;
    }
    Some(format!("{}{}", url.origin().ascii_serialization(), url.path().trim_end_matches('/')))
}

/// The filters of media servers: `0` is the order (title, updated, added), `1` the status, `2` the library and `3` the genres.
pub(crate) fn server_filters(statuses: &[&str], libraries: Vec<String>, genres: Vec<String>) -> Vec<SourceFilter> {
    let with_any = |values: Vec<String>| [t::filters::ANY.get().to_owned()].into_iter().chain(values).collect::<Vec<_>>();
    let mut filters = vec![
        SourceFilter::Sort {
            name: t::library::SORT_BY.get().into(),
            values: [t::library_sort::TITLE, t::library_sort::UPDATED, t::library_sort::ADDED].map(|x| x.get().to_owned()).into(),
            state: Some(SortState { index: 0, ascending: true }),
        },
        SourceFilter::Select { name: t::everything::STATUS.get().into(), values: with_any(statuses.iter().map(|s| (*s).to_owned()).collect()), state: 0 },
        SourceFilter::Select { name: t::servers::LIBRARY.get().into(), values: with_any(libraries), state: 0 },
    ];
    if !genres.is_empty() {
        filters.push(SourceFilter::Group { name: t::library::GENRES.get().into(), filters: genres.into_iter().map(|name| SourceFilter::TriState { name }).collect() });
    }
    filters
}

/// Makes sure that an id can be used in a url, because links can come from anywhere, such as from a backup.
pub(crate) fn validate_id(id: &str) -> Result<&str> {
    let is_id = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if is_id { Ok(id) } else { Err(CoreError::plugin(t::sources::THIS_LINK_BELONGS_TO_ANOTHER_KIND.get())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses_are_completed() {
        assert_eq!(parse_server_url(" 192.168.1.10:4567/ ").unwrap(), "http://192.168.1.10:4567");
        assert_eq!(parse_server_url("https://home.example/manga/").unwrap(), "https://home.example/manga");
        for invalid in ["", "ftp://x", "http://user:pass@host"] {
            assert!(parse_server_url(invalid).is_none(), "{invalid}");
        }
        // Public hosts are only used without https if the user has typed that.
        for (typed, expected) in [("nas:5000", "http://nas:5000"), ("nas:443", "https://nas"), ("comics.site.example/k", "https://comics.site.example/k"), ("8.8.8.8:5000", "https://8.8.8.8:5000"), ("100.64.0.9:5000", "http://100.64.0.9:5000"),
            ("nas.tail1.ts.net:5000", "http://nas.tail1.ts.net:5000"), ("nas.tail1.ts.net", "https://nas.tail1.ts.net"), ("nas", "http://nas")] {
            assert_eq!(parse_server_url(typed).unwrap(), expected);
            assert_eq!(display_url(expected.into()), if typed == "nas:443" { expected } else { typed });
        }
        assert_eq!(display_url("http://site.example".into()), "http://site.example");
        assert!(is_insecure_url("HTTP://site.example".into()) && !["site.example", "http://nas", "https://site.example", ""].iter().any(|a| is_insecure_url((*a).into())));
    }
}
