use serde::{Deserialize, Serialize};

use crate::log::mark_title;
use crate::sources::{HiddenSources, SourceBackend};
use crate::t;

pub type Result<T, E = CoreError> = std::result::Result<T, E>;

/// Every error that the apps can show. Plugins receive it as JSON. An error that a plugin creates itself is never treated as the app's, see `HostErrors`.
#[derive(Debug, Clone, thiserror::Error, uniffi::Error, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CoreError {
    /// The request got no response.
    #[error("{reason}")]
    Network { reason: String, #[serde(rename = "offline")] is_offline: bool },
    #[error("{}", t::errors::server_status(status))]
    Http { status: u16 },
    #[error("{}", t::errors::too_many_requests((*retry_after).into()))]
    RateLimited { retry_after: u32 },
    /// A site check that has to be solved in a browser.
    #[error("{}", t::errors::SITE_CHECK)]
    Challenge { url: String },
    #[error("{reason}")]
    Plugin { reason: String },
    /// There is no source that can be searched. `hidden` says why, if some are installed.
    #[error("{}", if hidden.is_some() { t::everything::ALL_SOURCES_ARE_HIDDEN } else { t::everything::NO_SOURCES_YET })]
    NoSources { #[serde(default)] hidden: Option<HiddenSources> },
    #[error("{}", t::errors::SIGN_IN_FIRST)]
    LoginRequired,
    /// The user is signed in, but hasn't granted these permissions.
    #[error("{}", t::errors::missing_permission(names.join(", ")))]
    MissingPermission { names: Vec<String> },
    /// The user canceled the request.
    #[error("{}", t::errors::CANCELED)]
    Cancelled,
    /// A link that doesn't belong to a series.
    #[error("{site}")]
    #[serde(rename = "noSeriesThere")]
    SeriesNotFound { site: String },
    #[error("{}", t::errors::needs_version(required))]
    Incompatible { required: String },
    /// The storage of the device is full.
    #[error("{}", t::errors::NO_SPACE)]
    #[serde(rename = "noSpace")]
    StorageFull,
    /// Another category or shelf has this name, or one that only differs in case or spaces.
    #[error("{}", t::categories::name_is_used(name))]
    NameTaken { name: String },
    #[error("{reason}")]
    Internal { reason: String },
    /// A source failed, or the server that runs it.
    #[error("{}", crate::failures::describe_error(self.clone()).text)]
    #[serde(rename = "reading")]
    Source { fault: SourceFault, #[serde(rename = "at")] failed_source: Option<FailedSource>, reason: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SourceFault {
    /// The site doesn't answer, times out, or reports an error of its own.
    #[serde(rename = "down")]
    Unreachable,
    /// A firewall or a site check blocks the request.
    Blocked,
    /// The site refuses the request without a reason.
    #[serde(rename = "refused")]
    Forbidden,
    #[serde(rename = "signIn")]
    LoginRequired,
    /// The series, chapter or page no longer exists.
    #[serde(rename = "gone")]
    NotFound,
    /// The source can't read the site's response, or doesn't work with this version of the app.
    Outdated,
    NoPages,
    /// The source lists the chapter, but only opens it for money or later.
    Locked,
    /// The data doesn't fit into the memory of the device.
    TooLarge,
    /// More than the app takes, however much memory there is.
    FileTooLarge,
    NotInstalled,
    /// The user's server doesn't answer.
    #[serde(rename = "serverDown")]
    ServerUnreachable,
    /// The device doesn't trust the certificate of the user's server.
    ServerUntrusted,
    /// The server is in the local network, and the system denies the app access to it.
    #[serde(rename = "networkClosed")]
    LocalNetworkDenied,
    /// The server rejects the user name or the password.
    #[serde(rename = "serverLogin")]
    ServerLoginFailed,
    /// The user hasn't set up a server.
    #[serde(rename = "noServer")]
    NoServerConfigured,
    /// Any other error, in the source's own words.
    #[serde(rename = "own")]
    Other,
}

/// The source that failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct FailedSource {
    #[serde(rename = "place")]
    pub backend: SourceBackend,
    pub id: String,
    pub name: String,
    /// The URL of the site, if opening it may help.
    #[serde(default)]
    pub site: Option<String>,
}

impl CoreError {
    pub fn plugin(e: impl std::fmt::Display) -> Self {
        Self::Plugin { reason: e.to_string() }
    }
    pub fn source_fault(fault: SourceFault) -> Self {
        Self::Source { fault, failed_source: None, reason: None }
    }
    /// Whether the device is offline, so that every other request would fail too.
    pub fn is_offline(&self) -> bool {
        matches!(self, Self::Network { is_offline: true, .. })
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::Internal { reason: e.to_string() }
    }
    /// The error in English, with everything that helps to find its cause.
    pub(crate) fn log_text(&self) -> String {
        match self {
            Self::Network { reason, is_offline: true } => format!("offline: {reason}"),
            Self::Network { reason, .. } | Self::Plugin { reason } => reason.clone(),
            Self::Http { status } => format!("status {status}"),
            Self::RateLimited { retry_after } => format!("too many requests, retry after {retry_after} s"),
            Self::Challenge { url } => format!("a site check at {url}"),
            Self::LoginRequired => "not signed in".into(),
            Self::MissingPermission { names } => format!("missing permissions: {}", names.join(", ")),
            Self::Cancelled => "canceled".into(),
            Self::SeriesNotFound { site } => format!("no series there: {site}"),
            Self::Incompatible { required } => format!("needs version {required}"),
            Self::StorageFull => "the storage is full".into(),
            Self::NameTaken { name } => format!("the name {} is taken", mark_title(name)),
            Self::NoSources { hidden: None } => "no source is installed".into(),
            Self::NoSources { hidden: Some(reason) } => format!("all sources are hidden: {reason:?}"),
            // The system quotes the names of files, which can be titles.
            Self::Internal { reason } => format!("internal error: {}", mark_quoted(reason)),
            Self::Source { fault, failed_source, reason } => {
                let source = failed_source.as_ref().map(|s| format!(" of {} ({})", if s.name.is_empty() { &s.id } else { &s.name }, s.backend.stored_name())).unwrap_or_default();
                format!("{fault:?}{source}{}", reason.as_ref().map(|r| format!(": {r}")).unwrap_or_default())
            }
        }
    }
}

fn mark_quoted(text: &str) -> String {
    let mut marked = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['“', '„', '«']) {
        let open = rest[start..].chars().next().map_or(0, char::len_utf8);
        let (before, inside) = rest.split_at(start + open);
        let end = inside.find(['”', '“', '»']).unwrap_or(inside.len());
        marked += &format!("{before}{}", mark_title(&inside[..end]));
        rest = &inside[end..];
        // The closing mark can be the opening one of another language.
        let close = rest.chars().next().map_or(0, char::len_utf8);
        marked += &rest[..close];
        rest = &rest[close..];
    }
    marked + rest
}

impl From<uniffi::UnexpectedUniFFICallbackError> for CoreError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::internal(e)
    }
}
impl From<rusqlite::Error> for CoreError {
    fn from(e: rusqlite::Error) -> Self {
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) { Self::StorageFull } else { Self::internal(e) }
    }
}
impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        if matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded) { Self::StorageFull } else { Self::internal(e) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_are_marked_like_titles() {
        assert_eq!(mark_quoted("The file “Some Title 3.cbz” couldn’t be opened."), format!("The file “{}” couldn’t be opened.", mark_title("Some Title 3.cbz")));
        assert_eq!(mark_quoted("Die Datei „Some Title“ in „B“ fehlt"), format!("Die Datei „{}“ in „{}“ fehlt", mark_title("Some Title"), mark_title("B")));
        assert_eq!(mark_quoted("cut off “Some"), format!("cut off “{}", mark_title("Some")));
        assert_eq!(mark_quoted("nothing quoted"), "nothing quoted");
    }
}
