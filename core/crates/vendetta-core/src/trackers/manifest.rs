//! A tracker plugin's `manifest.json` and the repository index that lists plugins.

use std::collections::{BTreeMap, HashMap};

use semver::Version;
use serde::{Deserialize, Deserializer, Serialize};

use crate::comments::CommentTarget;
use crate::error::{CoreError, Result};
use crate::library::TrackingStatus;
use crate::library::details::TrackingField;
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
    /// Other plugins that are installed along with this one. The user can remove them again.
    #[serde(default)]
    pub requires: Vec<String>,
    /// For `comments`: the trackers whose series ids this plugin also understands, so that it doesn't have to search for the series.
    #[serde(default)]
    pub series_of: Vec<String>,
    /// For `comments`: whether they are about series, chapters or both.
    #[serde(default = "all_comment_targets")]
    pub comments_on: Vec<CommentTarget>,
    /// For `comments`: whether `thread` also returns the id of the same thread sorted by newest.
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
    /// Patterns for the addresses of series pages on the website. `{id}` is the id that `series` is called with.
    #[serde(default)]
    pub series_addresses: Vec<String>,
    #[serde(default)]
    pub auth: Option<Auth>,
    /// Only for plugins that support a library.
    #[serde(default)]
    pub tracking: Option<TrackingOptions>,
    /// Settings that only this tracker has, such as what its lists should contain. They are shown under General.
    #[serde(default)]
    pub settings: Vec<SettingGroup>,
    /// Required for trackers.
    #[serde(default)]
    pub theme: Theme,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginKind {
    #[default]
    Tracker,
    /// Comments on series and chapters, for all trackers.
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
    /// For sites that would otherwise need a client secret, which an app can't keep secret. The sign-in page returns the token directly, and
    /// it can't be refreshed.
    #[serde(rename = "oauth2-implicit")]
    Implicit(OAuth),
    /// For sites whose sign-in page returns a request reference, which is exchanged for a token together with the client secret. The secret
    /// can be read from the app, so this is only for sites that accept that.
    #[serde(rename = "reference")]
    Reference(OAuth),
    /// For sites whose API only accepts the user name and password. They are sent to `tokenUrl` once and not stored.
    #[serde(rename = "password")]
    Password(OAuth),
    /// The user creates a token on the website and pastes it.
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

/// What the user has to do to sign in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SignIn {
    /// `login` opens the site's own page.
    Browser,
    /// Ask for the user name and password, then call `login_with_credentials`. An account can be created at `page_url`.
    Password { page_url: Option<String> },
    /// Ask for a token, which is created at `page_url`, then call `login_with_credentials`.
    Token { page_url: Option<String> },
}

/// How the user name and password are sent.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordFormat {
    /// As a form, like OAuth.
    #[default]
    Form,
    /// `PUT` with `username` and `password` as JSON.
    Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuth {
    /// Empty as long as the app isn't registered with the site. The tracker then works without signing in. Not needed for `password` and
    /// `token`, like the next two.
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
    /// The user has to grant all of them.
    #[serde(default)]
    pub scopes: Vec<Scope>,
    #[serde(default)]
    pub code_challenge_method: ChallengeMethod,
    /// Sent with every sign-in request.
    #[serde(default)]
    pub extra_params: BTreeMap<String, String>,
    /// The login is added to requests whose URL starts with one of these. `*` matches one part of the path, such as an id.
    pub attach_to: Vec<String>,
    /// The name of the header with the token, for sites that don't accept `Authorization: Bearer`.
    #[serde(default)]
    pub token_header: Option<String>,
    /// For `password` and `token`: the page where the user creates an account or a token.
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub password_format: PasswordFormat,
    /// For `password`: the path of the token in the response, such as `context.session_token`. Without it, the response is like OAuth's.
    #[serde(default)]
    pub token_at: Option<String>,
}

/// `plain` is only for sites that don't support `S256`.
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
    /// The name on the site's permission screen.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct TrackingOptions {
    pub statuses: Vec<TrackingStatus>,
    #[serde(default)]
    pub score: Option<ScoreScale>,
    #[serde(default)]
    pub volumes: bool,
    /// The fields that the tracker stores besides status, chapter and score.
    #[serde(default, deserialize_with = "skip_unknown_values")]
    pub keeps: Vec<TrackingField>,
    /// A series can be in at most one of the user's lists.
    #[serde(default)]
    pub one_list: bool,
    /// Whether other people can read the notes.
    #[serde(default)]
    pub open_notes: bool,
    /// Whether the plugin can tell how far the people whom the user follows are.
    #[serde(default)]
    pub friends: bool,
}

/// More scores than these are too many to choose from.
const MAX_SCORE_STEPS: f64 = 1000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ScoreScale {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[uniffi::export]
impl ScoreScale {
    /// The scores to choose from, highest first. `current` is among them exactly as it is, also when it isn't on the scale.
    pub fn choices(&self, current: Option<f64>) -> Vec<f64> {
        let step = self.step.max((self.max - self.min) / MAX_SCORE_STEPS);
        let step_count = ((self.max - self.min) / step).round().clamp(0.0, MAX_SCORE_STEPS) as u32;
        // Steps such as 0.1 don't add up exactly.
        let on_scale = (0..=step_count).map(|n| ((self.min + f64::from(n) * step) * 1000.0).round() / 1000.0);
        let mut choices: Vec<_> = on_scale.filter(|score| current.is_none_or(|c| (score - c).abs() > 0.0005)).chain(current).collect();
        choices.sort_by(|a, b| b.total_cmp(a));
        choices
    }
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
    /// A host, or a host and the start of a path. All matching limits apply.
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
    /// Not in the tab bar unless the user adds it.
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    /// The variant for light mode.
    pub light: String,
    /// The variant for dark mode.
    pub dark: String,
    pub variants: Vec<ThemeVariant>,
    /// The app style that is closest to the site.
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default = "default_corner_radius")]
    pub corner_radius: f64,
    /// Cover width divided by height.
    #[serde(default = "default_cover_aspect")]
    pub cover_aspect: f64,
}
impl Default for Theme {
    fn default() -> Self {
        Self { light: String::new(), dark: String::new(), variants: vec![], style: None, corner_radius: default_corner_radius(), cover_aspect: default_cover_aspect() }
    }
}
/// Skips values that this app version doesn't know.
fn skip_unknown_values<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> std::result::Result<Vec<T>, D::Error> {
    Ok(Vec::<serde_json::Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}
fn all_comment_targets() -> Vec<CommentTarget> {
    vec![CommentTarget::Series, CommentTarget::Chapters]
}
fn default_corner_radius() -> f64 {
    10.0
}
fn default_cover_aspect() -> f64 {
    2.0 / 3.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ThemeVariant {
    pub id: String,
    pub name: String,
    pub dark: bool,
    /// The colors by token name, as `#rrggbb` or `#rrggbbaa`.
    pub colors: HashMap<String, String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self> {
        let m: Self = serde_json::from_str(text).map_err(|e| CoreError::plugin(format!("Bad manifest: {e}")))?;
        let invalid = |why: &str| Err(CoreError::plugin(format!("Bad manifest: {why}")));
        if m.format_version != FORMAT_VERSION {
            return invalid("unknown formatVersion");
        }
        if m.min_app_version > app_version() {
            return Err(CoreError::Incompatible { required: m.min_app_version.to_string() });
        }
        if ![&m.id].into_iter().chain(&m.requires).all(|id| is_valid_id(id)) {
            return invalid("id may only contain letters, digits, dots, dashes and underscores");
        }
        if m.id == crate::all_sources::BUILT_IN {
            return invalid("the app itself has this id");
        }
        if !m.hosts.iter().all(|h| is_website(h.strip_prefix("*.").unwrap_or(h))) {
            return invalid("hosts must be whole names of websites, or start with *. for what is below them");
        }
        if let Some(auth) = &m.auth {
            let oauth = auth.oauth();
            let token_url = matches!(auth, Auth::OAuth(_) | Auth::Reference(_) | Auth::Password(_)).then_some(&oauth.token_url);
            let authorize_url = matches!(auth, Auth::OAuth(_) | Auth::Implicit(_) | Auth::Reference(_)).then_some(&oauth.authorize_url);
            let urls = authorize_url.into_iter().chain(token_url).chain(&oauth.revoke_url).chain(&oauth.page_url).chain(&oauth.attach_to);
            // A full path keeps `https://example.com` from also matching `https://example.com.evil`.
            if !urls.into_iter().all(|u| u.strip_prefix("https://").is_some_and(|rest| rest.contains('/'))) {
                return invalid("login URLs must be https and include a path");
            }
            let host = |u: &String| u.split('/').nth(2).unwrap_or_default().to_owned();
            if oauth.attach_to.iter().any(|u| host(u).contains('*')) {
                return invalid("the host in attachTo can't have a *");
            }
        }
        if m.tracking.as_ref().is_some_and(|t| t.statuses.is_empty()) {
            return invalid("tracking needs at least one status");
        }
        if m.tracking.as_ref().and_then(|t| t.score.as_ref()).is_some_and(|s| !(s.min < s.max && s.step > 0.0 && s.step <= s.max - s.min)) {
            return invalid("scores need a step, and a max above their min");
        }
        if !m.series_addresses.iter().all(|oauth| oauth.starts_with("https://") && (oauth.contains("{id}") || oauth.contains("{number}"))) {
            return invalid("seriesAddresses must be https and have an {id} or a {number}");
        }
        if m.rate_limits.iter().any(|l| l.host.is_empty() || l.requests == 0 || l.per_seconds == 0) {
            return invalid("rateLimits need a host, and numbers above 0");
        }
        if !(m.theme.cover_aspect > 0.0 && m.theme.corner_radius >= 0.0) {
            return invalid("the theme has impossible sizes");
        }
        for row in m.settings.iter().flat_map(|g| &g.rows) {
            let is_valid = if row.options.is_empty() { row.usual.is_boolean() } else { row.options.iter().any(|o| row.usual == *o.id) };
            if !is_valid {
                return invalid(&format!("the setting {} has no fitting usual value", row.id));
            }
        }
        for id in [&m.theme.light, &m.theme.dark] {
            if m.kind == PluginKind::Tracker && !m.theme.variants.iter().any(|v| &v.id == id) {
                return invalid(&format!("theme variant {id} doesn't exist"));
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

/// Whether this is the full name of a website. `*.com` must not match everything, and hosts on the device or in the home network aren't
/// allowed.
fn is_website(host: &str) -> bool {
    let parts: Vec<_> = host.split('.').collect();
    let is_part = |p: &&str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    let last_part = parts.last().copied().unwrap_or_default().to_ascii_lowercase();
    // Only IP addresses end in a number.
    parts.len() > 1 && parts.iter().all(is_part) && !last_part.starts_with(|c: char| c.is_ascii_digit()) && !["localhost", "local", "internal"].contains(&last_part.as_str())
}

/// Ids are used as folder names, so they must not contain anything that leaves the plugin folder.
fn is_valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryIndex {
    pub format_version: u32,
    #[serde(default)]
    pub name: String,
    /// `ed25519:` and the key in base64. If it is set, every version needs a signature.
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
        if let Some(p) = index.plugins.iter().find(|p| !is_valid_id(&p.id)) {
            return Err(CoreError::plugin(format!("Bad repository: {:?} can't be a plugin's id", p.id)));
        }
        Ok(index)
    }
}

impl RepositoryPlugin {
    /// The newest version that this app version can run.
    pub fn latest_compatible(&self, app: &Version) -> Option<&RepositoryVersion> {
        self.versions.iter().filter(|v| v.min_app_version <= *app).max_by(|a, b| a.version.cmp(&b.version))
    }

    /// The app version that the newest version needs, if that is newer than `app`.
    pub fn required_app_version(&self, app: &Version) -> Option<Version> {
        let newest = self.versions.iter().max_by(|a, b| a.version.cmp(&b.version))?;
        (newest.min_app_version > *app).then(|| newest.min_app_version.clone())
    }
}

/// An installed tracker as the apps show it.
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
    /// The theme variant that the user chose. Without it, light or dark follows the device.
    pub theme_override: Option<String>,
    /// Part of the app. It can't be removed and has no account.
    pub is_built_in: bool,
    /// The filter that decides which other filters there are. When it changes, call `fetch_search_filters` again.
    pub leading_filter: Option<String>,
}

impl Tracker {
    /// The name for sentences such as "Your library on AniList". The built-in tracker is called "Sources", which only works as a title.
    pub(crate) fn display_name(&self) -> &str {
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
    /// Missing if no version runs on this app version.
    pub version: Option<String>,
    pub is_installed: bool,
    /// Set if a newer version of the plugin needs this app version.
    pub needs_app_version: Option<String>,
    /// The address of the repository. Missing for trackers that are part of the app.
    pub repository: Option<String>,
    pub repository_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_come_highest_first_with_the_current_one() {
        let choices = |min, max, step, current| ScoreScale { min, max, step }.choices(current);
        assert_eq!(choices(0.0, 2.0, 0.5, None), [2.0, 1.5, 1.0, 0.5, 0.0]);
        assert_eq!(choices(1.0, 3.0, 1.0, Some(2.5)), [3.0, 2.5, 2.0, 1.0], "off the scale");
        let tenths = choices(0.0, 10.0, 0.1, Some(7.3));
        assert_eq!((tenths.len(), tenths[27]), (101, 7.3), "once, although 73 steps of 0.1 aren't exactly 7.3");
        assert!(tenths.iter().all(|score| format!("{score}").len() <= 4));
        let too_many = choices(0.0, 10.0, 1e-9, None);
        assert_eq!((too_many.len(), too_many[0], too_many[1]), (1001, 10.0, 9.99));
    }

    fn plugin(versions: &[(&str, &str)]) -> RepositoryPlugin {
        RepositoryPlugin {
            id: "x".into(),
            name: "X".into(),
            description: String::new(),
            kind: PluginKind::Tracker,
            icon: None,
            versions: versions
                .iter()
                .map(|(v, min_app_version)| RepositoryVersion {
                    version: v.parse().unwrap(),
                    min_app_version: min_app_version.parse().unwrap(),
                    url: String::new(),
                    sha256: String::new(),
                    signature: None,
                })
                .collect(),
        }
    }

    #[test]
    fn older_app_versions_get_older_plugin_versions() {
        let plugin = plugin(&[("1.10.0", "0.4.0"), ("1.9.0", "0.2.0"), ("1.2.0", "0.1.0")]);
        let latest_for = |app: &str| plugin.latest_compatible(&app.parse().unwrap()).map(|v| v.version.to_string());
        assert_eq!(latest_for("0.1.0").as_deref(), Some("1.2.0"));
        assert_eq!(latest_for("0.3.9").as_deref(), Some("1.9.0"));
        assert_eq!(latest_for("0.4.0").as_deref(), Some("1.10.0"));
        assert_eq!(latest_for("0.0.9"), None);
        assert_eq!(plugin.required_app_version(&"0.3.0".parse().unwrap()).unwrap().to_string(), "0.4.0");
        assert!(plugin.required_app_version(&"0.4.0".parse().unwrap()).is_none());
    }

    /// Plugin developers should see a mistake when they build the plugin, not when users install it.
    #[test]
    fn manifests_are_validated_like_in_the_build_script() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../plugins/sdk/manifests.json");
        let Ok(text) = std::fs::read_to_string(file) else {
            return assert!(std::env::var("CI").is_err(), "the submodule is missing");
        };
        let examples: serde_json::Value = serde_json::from_str(&text).unwrap();
        for (key, is_valid) in [("fine", true), ("wrong", false)] {
            for change in examples[key].as_array().unwrap() {
                let mut manifest = examples["base"].clone();
                manifest.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
                let parsed = Manifest::parse(&manifest.to_string());
                assert_eq!(parsed.is_ok(), is_valid, "{change}: {:?}", parsed.err());
            }
        }
    }

    #[test]
    fn ids_cannot_leave_the_plugin_folder() {
        assert!(is_valid_id("dev.comick"));
        for id in ["", "..", "../x", "a/b", ".hidden"] {
            assert!(!is_valid_id(id), "{id}");
        }
    }
}
