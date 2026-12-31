//! Turns errors into texts for the user, with a suggested action. Both apps show errors with these.

use serde::Deserialize;

use crate::error::{CoreError, SourceFault};
use crate::sources::{HiddenSources, SourceBackend};
use crate::sources::servers::SUWAYOMI;
use crate::t;
use crate::texts::{Text, current_language};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ErrorDetails {
    pub title: String,
    /// Empty if the title is enough.
    pub text: String,
    /// The more specific of `title` and `text`, for places with only one line.
    pub summary: String,
    /// Everything in sentences, for below a form, where there is no place for a title.
    pub sentences: String,
    /// What the user can do besides trying again.
    pub suggested_action: Option<RecoveryAction>,
    /// Whether something couldn't be reached.
    pub is_connection_problem: bool,
    /// Whether the error only concerns the requested item, so that other requests can still work.
    pub is_item_specific: bool,
    /// Whether the error goes away by itself. Tracker changes that failed with it are sent later without a message.
    pub is_temporary: bool,
    /// Whether the source has failed, so that another one may work.
    pub is_source_problem: bool,
    /// The complete error, for the log.
    pub log_text: String,
}

/// A button that helps with an error.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecoveryAction {
    pub label: String,
    pub target: RecoveryTarget,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum RecoveryTarget {
    /// A site check that the user has to solve. The request is repeated afterwards.
    Challenge { url: String },
    Website { url: String },
    /// The screen where sources are installed and updated.
    Sources,
    /// The settings of a server, which may be disconnected.
    Server { id: String },
    /// The app's permissions in the system settings.
    SystemSettings,
    /// The downloads, which can be read offline.
    Downloads,
    /// The general settings at the switch for mature content.
    MatureContentSetting,
}

/// An error that a source has thrown, as `Failure.kt` writes it.
#[derive(Deserialize)]
struct RuntimeError {
    /// The url of a site check.
    check: Option<String>,
    status: Option<u16>,
    kind: Option<RuntimeErrorKind>,
    reason: String,
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
enum RuntimeErrorKind {
    Silent,
    Blocked,
    Memory,
    Broken,
}

/// Parses an error from the runtime that runs sources. `offline` is whether the device has no connection.
#[uniffi::export]
pub fn parse_source_error(written: String, offline: bool) -> CoreError {
    let Ok(error) = serde_json::from_str::<RuntimeError>(&written) else { return CoreError::Internal { reason: written } };
    let fault = match (error.check, error.status, error.kind) {
        (Some(url), ..) => return CoreError::Challenge { url },
        (_, Some(429), _) => return CoreError::RateLimited { retry_after: 60 },
        (_, Some(status), _) => fault_for_status(status),
        (.., Some(RuntimeErrorKind::Silent)) if offline => return CoreError::Network { reason: error.reason, is_offline: offline },
        (.., Some(RuntimeErrorKind::Silent)) => SourceFault::Unreachable,
        (.., Some(RuntimeErrorKind::Blocked)) => SourceFault::Blocked,
        (.., Some(RuntimeErrorKind::Memory)) => SourceFault::TooLarge,
        (.., Some(RuntimeErrorKind::Broken)) => SourceFault::Outdated,
        _ => return parse_error_message(&error.reason),
    };
    CoreError::Source { fault, failed_source: None, reason: Some(error.reason) }
}

/// The kind of error for an HTTP status.
pub(crate) fn fault_for_status(status: u16) -> SourceFault {
    match status {
        401 => SourceFault::LoginRequired,
        403 | 451 => SourceFault::Forbidden,
        404 | 410 => SourceFault::NotFound,
        408 | 500.. => SourceFault::Unreachable,
        _ => SourceFault::Outdated,
    }
}

/// Classifies an error by its message, which is all that some sources and servers send.
pub(crate) fn parse_error_message(reason: &str) -> CoreError {
    let message = reason.to_lowercase();
    let status = message.find("http error ").and_then(|at| message[at + 11..].get(..3)?.parse().ok());
    let fault = match status {
        Some(429) => return CoreError::RateLimited { retry_after: 60 },
        Some(status) => fault_for_status(status),
        None if ["log in", "login", "sign in", "signed in", "webview"].iter().any(|w| message.contains(w)) => SourceFault::LoginRequired,
        None => SourceFault::Other,
    };
    CoreError::Source { fault, failed_source: None, reason: Some(reason.trim().to_owned()).filter(|r| !r.is_empty()) }
}

/// Many reasons are short lines without a full stop, which looks unfinished below a title or next to another sentence.
fn as_sentence(text: &str) -> String {
    let stop = if ["ja", "zh"].iter().any(|l| current_language().starts_with(l)) { "。" } else { "." };
    if text.trim_end().ends_with(char::is_alphanumeric) { format!("{}{stop}", text.trim_end()) } else { text.to_owned() }
}

#[uniffi::export]
pub fn describe_error(error: CoreError) -> ErrorDetails {
    let details = describe(error);
    let title = as_sentence(&details.title);
    let has_specific_title = details.title != t::failures::SOMETHING_WENT_WRONG.get() || details.text.is_empty();
    let space = if title.ends_with('。') { "" } else { " " };
    let sentences = if !has_specific_title { details.text.clone() } else if details.text.is_empty() { title } else { format!("{title}{space}{}", details.text) };
    ErrorDetails { sentences, ..details }
}
fn describe(error: CoreError) -> ErrorDetails {
    let raw = error.log_text();
    let is_item_specific = match &error {
        CoreError::Http { .. } | CoreError::Plugin { .. } | CoreError::Internal { .. } => true,
        CoreError::Source { fault, .. } => matches!(fault, SourceFault::NotFound | SourceFault::Outdated | SourceFault::NoPages | SourceFault::Locked | SourceFault::TooLarge | SourceFault::FileTooLarge | SourceFault::Other),
        _ => false,
    };
    let is_temporary = matches!(error, CoreError::Network { .. } | CoreError::RateLimited { .. });
    let is_source_problem = match &error {
        CoreError::Http { .. } | CoreError::Plugin { .. } | CoreError::Network { is_offline: false, .. } | CoreError::RateLimited { .. } => true,
        CoreError::Source { fault, .. } => !matches!(fault, SourceFault::LoginRequired | SourceFault::Locked | SourceFault::LocalNetworkDenied),
        _ => false,
    };
    let details = |title: Text, text: String| ErrorDetails {
        title: title.get().to_owned(), summary: title.get().to_owned(), text, sentences: String::new(), suggested_action: None, is_connection_problem: false, is_item_specific, is_temporary, is_source_problem, log_text: raw.clone(),
    };
    let generic = |text: String| ErrorDetails { summary: text.clone(), ..details(t::failures::SOMETHING_WENT_WRONG, as_sentence(&text)) };
    match error {
        CoreError::Network { is_offline: true, .. } => ErrorDetails { is_connection_problem: true, suggested_action: Some(RecoveryAction { label: t::failures::GO_TO_DOWNLOADS.into(), target: RecoveryTarget::Downloads }), ..details(t::failures::YOURE_OFFLINE, t::failures::CHECK_YOUR_CONNECTION_AND_TRY.into()) },
        CoreError::Network { .. } => ErrorDetails { is_connection_problem: true, ..details(t::failures::COULDNT_CONNECT, t::failures::NOBODY_ANSWERED.into()) },
        CoreError::Http { status: status @ 500.. } => details(t::failures::THE_SITE_IS_HAVING_TROUBLE, t::failures::server_status(status)),
        CoreError::Http { status: 404 | 410 } => details(t::failures::NOT_FOUND, t::failures::THE_SITE_DOESNT_HAVE_THIS.into()),
        CoreError::Http { status } => generic(t::failures::server_status(status)),
        CoreError::RateLimited { retry_after } => details(t::failures::TOO_MANY_REQUESTS, t::failures::try_again_in(retry_after.into())),
        CoreError::Challenge { url } => {
            let action = RecoveryAction { label: t::common::OPEN_CHECK.into(), target: RecoveryTarget::Challenge { url } };
            ErrorDetails { suggested_action: Some(action), ..details(t::failures::THE_SITE_WANTS_TO_CHECK, t::failures::OPEN_THE_CHECK_AND_ANSWER.into()) }
        }
        CoreError::NoSources { hidden: Some(reason) } => {
            let target = match reason {
                HiddenSources::NotSelected => RecoveryTarget::Sources,
                HiddenSources::Mature => RecoveryTarget::MatureContentSetting,
            };
            ErrorDetails { suggested_action: Some(RecoveryAction { label: reason.button(), target }), ..details(t::everything::ALL_SOURCES_ARE_HIDDEN, reason.explanation()) }
        }
        CoreError::NoSources { hidden: None } => {
            let action = RecoveryAction { label: t::everything::ADD_SOURCES.into(), target: RecoveryTarget::Sources };
            ErrorDetails { suggested_action: Some(action), ..details(t::everything::NO_SOURCES_YET, t::everything::ADD_SOURCES_TO_SEARCH_AND_READ.into()) }
        }
        CoreError::LoginRequired => details(t::failures::SIGN_IN_AGAIN, t::failures::THE_LOGIN_HAS_ENDED_YOUR.into()),
        CoreError::MissingPermission { names } => details(t::failures::A_PERMISSION_IS_OFF, t::failures::permissions(names.iter().map(t::common::quoted).collect::<Vec<_>>().join(", "))),
        CoreError::SeriesNotFound { site } => details(t::failures::NO_SERIES_THERE, t::failures::no_series_there_text(site)),
        CoreError::Cancelled => details(t::failures::CANCELED, String::new()),
        CoreError::StorageFull => details(t::failures::NO_SPACE_LEFT, t::failures::FREE_SOME_SPACE.into()),
        // The title says everything.
        CoreError::NameTaken { name } => {
            let title = t::categories::name_is_used(name);
            ErrorDetails { title: title.clone(), summary: title, ..details(t::failures::SOMETHING_WENT_WRONG, String::new()) }
        }
        CoreError::Incompatible { required } => details(t::failures::VENDETTA_NEEDS_AN_UPDATE, t::failures::needs_version(required)),
        CoreError::Plugin { reason } | CoreError::Internal { reason } => generic(reason),
        CoreError::Source { fault, failed_source, reason } => {
            let name = failed_source.as_ref().map(|a| a.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(t::failures::THE_SOURCE.get()).to_owned();
            let backend = failed_source.as_ref().map_or(SourceBackend::Device, |a| a.backend);
            let server = failed_source.as_ref().map(|a| a.id.clone()).filter(|_| backend == SourceBackend::MediaServer).unwrap_or_else(|| SUWAYOMI.into());
            let site = failed_source.and_then(|a| a.site).map(|url| RecoveryAction { label: t::reader::OPEN_WEBSITE.into(), target: RecoveryTarget::Website { url } });
            let to_sources = |label: Text| Some(RecoveryAction { label: label.into(), target: if backend == SourceBackend::Server { RecoveryTarget::Server { id: SUWAYOMI.into() } } else { RecoveryTarget::Sources } });
            let to_server = || Some(RecoveryAction { label: t::failures::SERVER_SETTINGS.into(), target: RecoveryTarget::Server { id: server.clone() } });
            let (title, text, action) = match fault {
                SourceFault::Unreachable => (t::failures::source_is_down(&name), t::failures::SOURCE_IS_DOWN_TEXT.into(), None),
                SourceFault::Blocked => (t::failures::network_blocks(&name), t::failures::NETWORK_BLOCKS_TEXT.into(), None),
                SourceFault::Forbidden => (t::failures::source_refuses(&name), t::failures::SOURCE_REFUSES_TEXT.into(), site),
                SourceFault::LoginRequired => (t::failures::source_wants_login(&name), t::failures::SOURCE_WANTS_LOGIN_TEXT.into(), site),
                SourceFault::NotFound => (t::failures::GONE.into(), t::failures::gone_text(&name), None),
                SourceFault::Outdated => (t::failures::source_is_outdated(&name), t::failures::SOURCE_IS_OUTDATED_TEXT.into(), to_sources(t::failures::LOOK_FOR_UPDATES)),
                SourceFault::NoPages => (t::failures::NO_PAGES.into(), t::reader::no_pages(&name), None),
                SourceFault::Locked => (t::failures::chapter_is_locked(&name), t::failures::CHAPTER_IS_LOCKED_TEXT.into(), site),
                SourceFault::TooLarge => (t::failures::TOO_LARGE.into(), t::failures::TOO_LARGE_TEXT.into(), None),
                SourceFault::FileTooLarge => (t::failures::SOMETHING_WENT_WRONG.into(), t::sources::THE_FILE_IS_TOO_LARGE.into(), None),
                SourceFault::NotInstalled => (t::moving::not_installed(&name).trim_end_matches(['.', '。']).to_owned(), t::failures::NOT_INSTALLED_TEXT.into(), to_sources(t::sources::GET_SOURCES)),
                SourceFault::ServerUnreachable => (t::failures::SERVER_IS_DOWN.into(), t::failures::SERVER_IS_DOWN_TEXT.into(), to_server()),
                SourceFault::ServerUntrusted => (t::failures::SERVER_IS_UNTRUSTED.into(), t::failures::SERVER_IS_UNTRUSTED_TEXT.into(), to_server()),
                SourceFault::LocalNetworkDenied => {
                    let step = RecoveryAction { label: t::failures::SYSTEM_SETTINGS.into(), target: RecoveryTarget::SystemSettings };
                    (t::failures::NETWORK_IS_CLOSED.into(), t::failures::NETWORK_IS_CLOSED_TEXT.into(), Some(step))
                }
                SourceFault::ServerLoginFailed => (t::failures::SERVER_REFUSES.into(), reason.clone().unwrap_or_default(), to_server()),
                SourceFault::NoServerConfigured => (t::failures::NO_SERVER.into(), t::failures::NO_SERVER_TEXT.into(), to_server()),
                SourceFault::Other => (t::failures::source_says(&name), reason.clone().unwrap_or_else(|| t::sources::THE_SOURCE_FAILED_WITHOUT_SAYING_WHY.into()), None),
            };
            let is_connection = matches!(fault, SourceFault::Unreachable | SourceFault::Blocked | SourceFault::ServerUnreachable);
            // For these, the title says less than the text.
            let summary = if matches!(fault, SourceFault::Other | SourceFault::ServerLoginFailed | SourceFault::FileTooLarge) && !text.is_empty() { text.clone() } else { title.clone() };
            ErrorDetails { title, text, summary, sentences: String::new(), suggested_action: action, is_connection_problem: is_connection, is_item_specific, is_temporary, is_source_problem, log_text: raw }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::FailedSource;

    fn fault(written: &str, offline: bool) -> Option<SourceFault> {
        match parse_source_error(written.to_owned(), offline) {
            CoreError::Source { fault, .. } => Some(fault),
            _ => None,
        }
    }

    #[test]
    fn runtime_errors_are_classified() {
        let thrown = |status: &str, kind: &str, reason: &str| format!(r#"{{"check":null,"status":{status},"kind":{kind},"reason":"{reason}"}}"#);
        for (status, expected) in [(401, SourceFault::LoginRequired), (403, SourceFault::Forbidden), (404, SourceFault::NotFound), (503, SourceFault::Unreachable), (400, SourceFault::Outdated)] {
            assert_eq!(fault(&thrown(&status.to_string(), "null", "x"), false), Some(expected), "{status}");
        }
        assert_eq!(parse_source_error(thrown("429", "null", "x"), false), CoreError::RateLimited { retry_after: 60 });
        let silent = thrown("null", r#""silent""#, "x");
        assert_eq!(fault(&silent, false), Some(SourceFault::Unreachable));
        assert!(parse_source_error(silent, true).is_offline());
        assert_eq!(fault(&thrown("null", r#""broken""#, "x"), true), Some(SourceFault::Outdated), "this doesn't depend on the connection");
        assert_eq!(fault(&thrown("null", "null", "Log in via WebView to read this"), false), Some(SourceFault::LoginRequired));
        assert_eq!(fault(&thrown("null", "null", "This chapter is locked"), false), Some(SourceFault::Other));
        let check = r#"{"check":"https://site.example/a","status":403,"kind":null,"reason":"x"}"#;
        assert_eq!(parse_source_error(check.into(), false), CoreError::Challenge { url: "https://site.example/a".into() });
        assert!(matches!(parse_error_message("HTTP error 522"), CoreError::Source { fault: SourceFault::Unreachable, .. }), "as servers forward it");
    }

    #[test]
    fn errors_below_a_form_are_sentences() {
        let sentences = |error| describe_error(error).sentences;
        assert_eq!(sentences(CoreError::plugin("The server is full.")), "The server is full.", "that something went wrong says nothing");
        assert_eq!(sentences(CoreError::plugin("This backup is too large")), "This backup is too large.");
        assert_eq!(describe_error(CoreError::plugin("This backup is too large")).summary, "This backup is too large", "for lines and lists");
        assert_eq!(sentences(CoreError::Cancelled), "Canceled.");
        assert_eq!(sentences(CoreError::NameTaken { name: "Weekend".into() }), "The name “Weekend” is already used.");
        let offline = CoreError::Network { reason: String::new(), is_offline: true };
        assert_eq!(sentences(offline), format!("{}. {}", t::failures::YOURE_OFFLINE.get(), t::failures::CHECK_YOUR_CONNECTION_AND_TRY.get()));
    }

    #[test]
    fn errors_have_text_and_recovery_actions() {
        let at = |site: Option<&str>| Some(FailedSource { backend: SourceBackend::Device, id: "1".into(), name: "Some Source".into(), site: site.map(str::to_owned) });
        let details = |fault, site, reason: Option<&str>| describe_error(CoreError::Source { fault, failed_source: at(site), reason: reason.map(str::to_owned) });
        let outdated = details(SourceFault::Outdated, None, Some("java.lang.NullPointerException"));
        assert_eq!(outdated.title, "Some Source needs an update");
        assert!(!outdated.text.contains("java"), "this only belongs in the log");
        assert_eq!(outdated.suggested_action.as_ref().unwrap().target, RecoveryTarget::Sources);
        assert_eq!(details(SourceFault::LoginRequired, Some("https://site.example"), None).suggested_action.unwrap().target, RecoveryTarget::Website { url: "https://site.example".into() });
        assert_eq!(details(SourceFault::LoginRequired, None, None).suggested_action, None);
        assert_eq!(details(SourceFault::Other, None, Some("Buy it")).text, "Buy it");
        assert_eq!((outdated.summary.as_str(), details(SourceFault::Other, None, Some("Buy it")).summary.as_str()), ("Some Source needs an update", "Buy it"));
        assert!(outdated.is_item_specific, "other series of the source can still work");
        assert!(!details(SourceFault::Unreachable, None, None).is_item_specific);
        assert!(outdated.is_source_problem && describe_error(CoreError::Http { status: 503 }).is_source_problem);
        assert!(!details(SourceFault::LoginRequired, None, None).is_source_problem);
        let unrelated = [CoreError::StorageFull, CoreError::Network { reason: String::new(), is_offline: true }, CoreError::Challenge { url: "https://site.example".into() }];
        assert!(!unrelated.into_iter().any(|e| describe_error(e).is_source_problem));
        let missing = details(SourceFault::NotInstalled, None, None);
        assert_eq!((missing.title.as_str(), missing.suggested_action.unwrap().label.as_str()), ("Some Source isn't installed", "Get Sources"));
        assert!(describe_error(CoreError::RateLimited { retry_after: 60 }).is_temporary && !describe_error(CoreError::LoginRequired).is_temporary);
        assert_eq!(describe_error(CoreError::source_fault(SourceFault::Unreachable)).title, "The source isn't answering");
    }
}
