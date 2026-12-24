//! A tracker plugin's `manifest.json` and the repository index that lists plugins.

use std::collections::{BTreeMap, HashMap};

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::comments::CommentPlace;
use crate::error::{CoreError, Result};
use crate::library::TrackingStatus;
use crate::model::PageRef;
use crate::t;

pub const FORMAT_VERSION: u32 = 1;

pub fn app_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate version is valid")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kind: PluginKind,
    pub version: Version,
    pub min_app_version: Version,
    /// Other plugins that are added along with it. They can be removed again.
    #[serde(default)]
    pub requires: Vec<String>,
    /// For `comments`: the trackers whose ids for series it uses too, so that it needs no search for them.
    #[serde(default)]
    pub series_of: Vec<String>,
    /// For `comments`: what they are about.
    #[serde(default = "everything")]
    pub comments_on: Vec<CommentPlace>,
    /// For `comments`: its `thread` also says where the same ones are with the newest first.
    #[serde(default)]
    pub sorts_comments: bool,
    /// The only hosts the plugin may contact. `*.example.com` covers subdomains.
    pub hosts: Vec<String>,
    #[serde(default)]
    pub rate_limits: Vec<RateLimit>,
    #[serde(default)]
    pub tabs: Vec<TrackerTab>,
    #[serde(default)]
    pub search_placeholder: Option<String>,
    /// How the site's own pages about a series are addressed, with `{id}` for what `series` is called with.
    #[serde(default)]
    pub series_addresses: Vec<String>,
    #[serde(default)]
    pub auth: Option<Auth>,
    /// Present when the plugin can keep a library.
    #[serde(default)]
    pub tracking: Option<TrackingOptions>,
    /// Settings of the tracker's own, such as what its lists should have. They stand under General.
    #[serde(default)]
    pub settings: Vec<SettingGroup>,
    /// Trackers need one.
    #[serde(default)]
    pub theme: Theme,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginKind {
    #[default]
    Tracker,
    /// What people say about series and chapters, for all trackers.
    Comments,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingGroup {
    pub title: String,
    #[serde(default)]
    pub footer: String,
    pub rows: Vec<TrackerSetting>,
}

/// A switch, or a choice when it has options.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerSetting {
    pub id: String,
    pub title: String,
    /// `true` or `false` for a switch, otherwise the id of an option.
    pub usual: serde_json::Value,
    #[serde(default)]
    pub options: Vec<SettingChoice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingChoice {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Auth {
    #[serde(rename = "oauth2-pkce")]
    OAuth(OAuth),
    /// For sites that otherwise want a client secret, which an app can't keep. The token comes with the answer to the
    /// sign-in page, and nothing can renew it.
    #[serde(rename = "oauth2-implicit")]
    Implicit(OAuth),
    /// As Hikka does it: the sign-in page answers with the reference of a request, which is traded for a token with a secret.
    /// People can find that secret in the app, so this is only for sites that are fine with it.
    #[serde(rename = "reference")]
    Reference(OAuth),
    /// For sites whose interface only takes the name and password. They go to `tokenUrl` once and aren't kept.
    #[serde(rename = "password")]
    Password(OAuth),
    /// People make a token on the site themselves and paste it.
    #[serde(rename = "token")]
    Token(OAuth),
}
impl Auth {
    pub fn oauth(&self) -> &OAuth {
        let (Self::OAuth(o) | Self::Implicit(o) | Self::Reference(o) | Self::Password(o) | Self::Token(o)) = self;
        o
    }
    fn sign_in(&self) -> SignIn {
        let page_url = self.oauth().page_url.clone();
        match self {
            Self::OAuth(_) | Self::Implicit(_) | Self::Reference(_) => SignIn::Browser,
            Self::Password(_) => SignIn::Password { page_url },
            Self::Token(_) => SignIn::Token { page_url },
        }
    }
}

/// What someone has to do to sign in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SignIn {
    /// `login` opens the site's own page.
    Browser,
    /// Ask for both, then `login_with`. An account can be made at `page_url`.
    Password { page_url: Option<String> },
    /// Ask for a token, which is made at `page_url`, then `login_with`.
    Token { page_url: Option<String> },
}

/// How a site takes the name and password.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordFormat {
    /// As OAuth does.
    #[default]
    Form,
    /// `PUT` with `username` and `password` as JSON.
    Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuth {
    /// Empty until the app is registered with the site. Until then, the tracker works without signing in.
    /// `password` and `token` don't need this and the next two.
    #[serde(default)]
    pub client_id: String,
    /// Only for `reference`.
    #[serde(default)]
    pub client_secret: String,
    #[serde(default)]
    pub redirect_uri: String,
    #[serde(default)]
    pub authorize_url: String,
    /// Not needed for `oauth2-implicit` and `token`.
    #[serde(default)]
    pub token_url: String,
    #[serde(default)]
    pub revoke_url: Option<String>,
    /// All of them are required.
    #[serde(default)]
    pub scopes: Vec<Scope>,
    #[serde(default)]
    pub code_challenge_method: ChallengeMethod,
    /// Sent with every sign-in request.
    #[serde(default)]
    pub extra_params: BTreeMap<String, String>,
    /// The app adds the login to requests whose URL starts with one of these.
    /// A `*` stands for one part of the path, such as an id.
    pub attach_to: Vec<String>,
    /// The header that carries nothing but the token, for sites that don't take it as `Authorization: Bearer`.
    #[serde(default)]
    pub token_header: Option<String>,
    /// For `password` and `token`: where an account or a token is made.
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub password_format: PasswordFormat,
    /// For `password`: where the token is in the answer, such as `context.session_token`. Otherwise it is one of OAuth's.
    #[serde(default)]
    pub token_at: Option<String>,
}

/// `plain` is only for sites that know nothing better.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum ChallengeMethod {
    #[default]
    S256,
    #[serde(rename = "plain")]
    Plain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scope {
    pub id: String,
    /// As the site's own permission screen words it.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct TrackingOptions {
    pub statuses: Vec<TrackingStatus>,
    #[serde(default)]
    pub score: Option<ScoreScale>,
    #[serde(default)]
    pub volumes: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ScoreScale {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Account {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    /// A host, or a host and the start of a path. Every match applies.
    pub host: String,
    pub requests: u32,
    pub per_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct TrackerTab {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub page: PageRef,
    /// Not in the bar until someone adds it.
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    /// Variant used when the device is in light mode.
    pub light: String,
    /// Variant used when the device is in dark mode.
    pub dark: String,
    pub variants: Vec<ThemeVariant>,
    /// The one of the app's styles that is closest to the site.
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default = "corner_radius")]
    pub corner_radius: f64,
    /// Cover width divided by height.
    #[serde(default = "cover_aspect")]
    pub cover_aspect: f64,
}
impl Default for Theme {
    fn default() -> Self {
        Self { light: String::new(), dark: String::new(), variants: vec![], style: None, corner_radius: corner_radius(), cover_aspect: cover_aspect() }
    }
}
fn everything() -> Vec<CommentPlace> {
    vec![CommentPlace::Series, CommentPlace::Chapters]
}
fn corner_radius() -> f64 {
    10.0
}
fn cover_aspect() -> f64 {
    2.0 / 3.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ThemeVariant {
    pub id: String,
    pub name: String,
    pub dark: bool,
    /// Token name to `#rrggbb` or `#rrggbbaa`.
    pub colors: HashMap<String, String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self> {
        let m: Self = serde_json::from_str(text).map_err(|e| CoreError::plugin(format!("Bad manifest: {e}")))?;
        let bad = |why: &str| Err(CoreError::plugin(format!("Bad manifest: {why}")));
        if m.format_version != FORMAT_VERSION {
            return bad("unknown formatVersion");
        }
        if m.min_app_version > app_version() {
            return Err(CoreError::Incompatible { required: m.min_app_version.to_string() });
        }
        if ![&m.id].into_iter().chain(&m.requires).all(|id| valid_id(id)) {
            return bad("id may only contain letters, digits, dots, dashes and underscores");
        }
        if m.id == crate::all_sources::BUILT_IN {
            return bad("the app itself has this id");
        }
        // `*` alone would let redirects lead anywhere.
        if m.hosts.iter().any(|h| h.strip_prefix("*.").unwrap_or(h).split('.').any(|part| part.is_empty() || part.contains('*'))) {
            return bad("hosts must be whole, or start with *. for what is below them");
        }
        if let Some(auth) = &m.auth {
            let a = auth.oauth();
            let token_url = matches!(auth, Auth::OAuth(_) | Auth::Reference(_) | Auth::Password(_)).then_some(&a.token_url);
            let authorize_url = matches!(auth, Auth::OAuth(_) | Auth::Implicit(_) | Auth::Reference(_)).then_some(&a.authorize_url);
            let urls = authorize_url.into_iter().chain(token_url).chain(&a.revoke_url).chain(&a.page_url).chain(&a.attach_to);
            // A full path keeps `https://example.com` from also matching `https://example.com.evil`.
            if !urls.into_iter().all(|u| u.strip_prefix("https://").is_some_and(|rest| rest.contains('/'))) {
                return bad("login URLs must be https and include a path");
            }
            let host = |u: &String| u.split('/').nth(2).unwrap_or_default().to_owned();
            if a.attach_to.iter().any(|u| host(u).contains('*')) {
                return bad("the host in attachTo can't have a *");
            }
        }
        if m.tracking.as_ref().is_some_and(|t| t.statuses.is_empty()) {
            return bad("tracking needs at least one status");
        }
        if m.tracking.as_ref().and_then(|t| t.score.as_ref()).is_some_and(|s| !(s.min < s.max && s.step > 0.0 && s.step <= s.max - s.min)) {
            return bad("scores need a step, and a max above their min");
        }
        if !m.series_addresses.iter().all(|a| a.starts_with("https://") && (a.contains("{id}") || a.contains("{number}"))) {
            return bad("seriesAddresses must be https and have an {id} or a {number}");
        }
        if m.rate_limits.iter().any(|l| l.host.is_empty() || l.requests == 0 || l.per_seconds == 0) {
            return bad("rateLimits need a host, and numbers above 0");
        }
        if !(m.theme.cover_aspect > 0.0 && m.theme.corner_radius >= 0.0) {
            return bad("the theme has impossible sizes");
        }
        for row in m.settings.iter().flat_map(|g| &g.rows) {
            let fits = if row.options.is_empty() { row.usual.is_boolean() } else { row.options.iter().any(|o| row.usual == *o.id) };
            if !fits {
                return bad(&format!("the setting {} has no fitting usual value", row.id));
            }
        }
        for id in [&m.theme.light, &m.theme.dark] {
            if m.kind == PluginKind::Tracker && !m.theme.variants.iter().any(|v| &v.id == id) {
                return bad(&format!("theme variant {id} doesn't exist"));
            }
        }
        Ok(m)
    }

    pub(crate) fn sign_in(&self) -> SignIn {
        self.auth.as_ref().map_or(SignIn::Browser, Auth::sign_in)
    }

    pub fn can_login(&self) -> bool {
        self.auth.as_ref().is_some_and(|a| a.sign_in() != SignIn::Browser || !a.oauth().client_id.is_empty())
    }

    pub fn allows(&self, host: &str) -> bool {
        self.hosts.iter().any(|h| match h.strip_prefix("*.") {
            Some(domain) => host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.')),
            None => h == host,
        })
    }
}

/// Ids become folder names, so they must not be able to leave the plugin folder.
fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryIndex {
    pub format_version: u32,
    #[serde(default)]
    pub name: String,
    /// `ed25519:` and the key in base64. With it, every version needs a signature.
    #[serde(default)]
    pub public_key: Option<String>,
    pub plugins: Vec<RepositoryPlugin>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RepositoryPlugin {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kind: PluginKind,
    #[serde(default)]
    pub icon: Option<String>,
    pub versions: Vec<RepositoryVersion>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryVersion {
    pub version: Version,
    pub min_app_version: Version,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub signature: Option<String>,
}

impl RepositoryIndex {
    pub fn parse(text: &str) -> Result<Self> {
        let index: Self = serde_json::from_str(text).map_err(|e| CoreError::plugin(format!("Bad repository: {e}")))?;
        if index.format_version != FORMAT_VERSION {
            return Err(CoreError::plugin(t::plugins::THIS_REPOSITORY_NEEDS_A_NEWER_VERSION.get()));
        }
        if let Some(p) = index.plugins.iter().find(|p| !valid_id(&p.id)) {
            return Err(CoreError::plugin(format!("Bad repository: {:?} can't be a plugin's id", p.id)));
        }
        Ok(index)
    }
}

impl RepositoryPlugin {
    /// The newest version this app can run.
    pub fn best(&self, app: &Version) -> Option<&RepositoryVersion> {
        self.versions.iter().filter(|v| v.min_app_version <= *app).max_by(|a, b| a.version.cmp(&b.version))
    }

    /// The app version that would unlock something newer than `best`.
    pub fn held_back(&self, app: &Version) -> Option<Version> {
        let newest = self.versions.iter().max_by(|a, b| a.version.cmp(&b.version))?;
        (newest.min_app_version > *app).then(|| newest.min_app_version.clone())
    }
}

/// What the UI needs to know about an installed tracker.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Tracker {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub icon_path: Option<String>,
    pub tabs: Vec<TrackerTab>,
    pub search_placeholder: Option<String>,
    pub theme: Theme,
    pub can_login: bool,
    pub sign_in: SignIn,
    pub account: Option<Account>,
    pub tracking: Option<TrackingOptions>,
    /// The reader's choice of theme variant; follows the device when missing.
    pub theme_override: Option<String>,
    /// Part of the app: it can't be removed, and has no account to sign out of.
    pub is_built_in: bool,
    /// The filter that decides which others there are. When it changes, ask for `search_filters` again.
    pub leading_filter: Option<String>,
}

impl Tracker {
    /// For sentences such as "Your library on AniList". The one that is part of the app is called "Sources", which only works as a title.
    pub(crate) fn site(&self) -> &str {
        if self.is_built_in { "Vendetta" } else { &self.name }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AvailableTracker {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon_path: Option<String>,
    pub icon_url: Option<String>,
    /// Missing when no version runs on this app.
    pub version: Option<String>,
    pub installed: bool,
    /// Set when a newer plugin exists that needs this app version.
    pub needs_app_version: Option<String>,
    /// Its address; missing for trackers that ship with the app.
    pub repository: Option<String>,
    pub repository_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(versions: &[(&str, &str)]) -> RepositoryPlugin {
        RepositoryPlugin {
            id: "x".into(),
            name: "X".into(),
            description: String::new(),
            kind: PluginKind::Tracker,
            icon: None,
            versions: versions
                .iter()
                .map(|(v, min)| RepositoryVersion {
                    version: v.parse().unwrap(),
                    min_app_version: min.parse().unwrap(),
                    url: String::new(),
                    sha256: String::new(),
                    signature: None,
                })
                .collect(),
        }
    }

    #[test]
    fn older_apps_get_older_plugins() {
        let p = plugin(&[("1.10.0", "0.4.0"), ("1.9.0", "0.2.0"), ("1.2.0", "0.1.0")]);
        let best = |app: &str| p.best(&app.parse().unwrap()).map(|v| v.version.to_string());
        assert_eq!(best("0.1.0").as_deref(), Some("1.2.0"));
        assert_eq!(best("0.3.9").as_deref(), Some("1.9.0"));
        assert_eq!(best("0.4.0").as_deref(), Some("1.10.0"));
        assert_eq!(best("0.0.9"), None);
        assert_eq!(p.held_back(&"0.3.0".parse().unwrap()).unwrap().to_string(), "0.4.0");
        assert!(p.held_back(&"0.4.0".parse().unwrap()).is_none());
    }

    #[test]
    fn ids_cannot_escape_their_folder() {
        assert!(valid_id("dev.comick"));
        for id in ["", "..", "../x", "a/b", ".hidden"] {
            assert!(!valid_id(id), "{id}");
        }
    }
}
