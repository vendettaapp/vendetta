use serde::{Deserialize, Serialize};

use crate::t;

pub type Result<T, E = CoreError> = std::result::Result<T, E>;

/// Every failure the UI can show. Serializable so a host error survives a round trip through plugin JavaScript.
#[derive(Debug, Clone, thiserror::Error, uniffi::Error, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CoreError {
    /// The request never got an answer.
    #[error("{reason}")]
    Network { reason: String, offline: bool },
    #[error("{}", t::errors::server_status(status))]
    Http { status: u16 },
    #[error("{}", t::errors::too_many_requests((*retry_after).into()))]
    RateLimited { retry_after: u32 },
    /// A bot check that has to be solved in a browser.
    #[error("{}", t::errors::SITE_CHECK)]
    Challenge { url: String },
    #[error("{reason}")]
    Plugin { reason: String },
    #[error("{}", t::errors::SIGN_IN_FIRST)]
    LoginRequired,
    /// Signed in, but with permissions switched off.
    #[error("{}", t::errors::missing_permission(names.join(", ")))]
    MissingPermission { names: Vec<String> },
    /// The reader changed their mind.
    #[error("{}", t::errors::CANCELLED)]
    Cancelled,
    #[error("{}", t::errors::needs_version(required))]
    Incompatible { required: String },
    #[error("{reason}")]
    Internal { reason: String },
}

impl CoreError {
    pub fn plugin(e: impl std::fmt::Display) -> Self {
        Self::Plugin { reason: e.to_string() }
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::Internal { reason: e.to_string() }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for CoreError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::internal(e)
    }
}
impl From<rusqlite::Error> for CoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::internal(e)
    }
}
impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        Self::internal(e)
    }
}
