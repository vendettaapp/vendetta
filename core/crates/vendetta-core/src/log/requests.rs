//! Logs the requests of the app: always when one fails, and on request also the others and what is in them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use url::Url;

use super::redaction::mark_private;
use super::streaming::is_log_request;
use super::{LogArea, LogLevel, LogOption, hide_secret, is_recording, write_log};
use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, HttpResponse, Platform};

/// How much of a body is logged.
const MAX_BODY_CHARS: usize = 3000;

/// A finished request. The apps also report those that they send themselves, such as for images.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct RequestRecord {
    pub method: String,
    pub url: String,
    pub milliseconds: u64,
    /// `None` if there was no response.
    pub status: Option<u16>,
    /// Why there was no response. Must not be set for requests that were canceled, which aren't logged.
    pub error: Option<String>,
    pub byte_count: Option<u64>,
    /// Only needed if `LogOption::NetworkContents` is on, like the next ones.
    #[uniffi(default)]
    pub sent_headers: HashMap<String, String>,
    #[uniffi(default)]
    pub sent_body: Option<Vec<u8>>,
    #[uniffi(default)]
    pub headers: HashMap<String, String>,
    #[uniffi(default)]
    pub body: Option<Vec<u8>>,
}

fn format_size(bytes: u64) -> String {
    match bytes {
        0..10_000 => format!("{bytes} bytes"),
        10_000..10_000_000 => format!("{} KB", bytes / 1000),
        _ => format!("{} MB", bytes / 1_000_000),
    }
}
fn format_body(body: &[u8]) -> String {
    // The end can be in the middle of a character.
    let start = &body[..body.len().min(4 * MAX_BODY_CHARS)];
    let text = match std::str::from_utf8(start) {
        Ok(text) => text,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&start[..e.valid_up_to()]).unwrap_or_default(),
        Err(_) => return format!("({}, not text)", format_size(body.len() as u64)),
    };
    let shown: String = text.chars().take(MAX_BODY_CHARS).collect();
    if shown.len() < body.len() { format!("{shown}… ({} in all)", format_size(body.len() as u64)) } else { shown }
}
fn format_contents(headers: &HashMap<String, String>, body: Option<&[u8]>) -> String {
    let mut lines: Vec<_> = headers.iter().map(|(name, value)| format!("{name}: {value}")).collect();
    lines.sort();
    lines.extend(body.filter(|b| !b.is_empty()).map(format_body));
    lines.join("\n")
}

impl RequestRecord {
    fn is_failure(&self) -> bool {
        self.status.is_none_or(|status| status >= 400)
    }
    /// `None` if the user doesn't want it in the log.
    fn message(&self, shows_address: bool, shows_contents: bool) -> Option<String> {
        if !self.is_failure() && !shows_address && !shows_contents {
            return None;
        }
        // The core gives images of servers addresses of its own, which aren't sent anywhere.
        let mut url = Url::parse(&self.url).ok()?;
        let _ = (url.set_username(""), url.set_password(None));
        let host = &url[..url::Position::BeforePath];
        let path = &url[url::Position::BeforePath..];
        let path = if shows_address || shows_contents { mark_private(path) } else { String::new() };
        let outcome = match (self.status, &self.error) {
            (Some(status), _) => format!("status {status}"),
            (None, Some(error)) => error.trim_end_matches('.').to_owned(),
            (None, None) => "no response".into(),
        };
        let size = self.byte_count.map(|bytes| format!(", {}", format_size(bytes))).unwrap_or_default();
        let mut message = format!("{} {host}{path} – {outcome} after {} ms{size}", self.method, self.milliseconds);
        if shows_contents {
            for (title, headers, body) in [("Sent:", &self.sent_headers, &self.sent_body), ("Received:", &self.headers, &self.body)] {
                let contents = format_contents(headers, body.as_deref());
                if !contents.is_empty() {
                    message += &format!("\n{title}\n{}", mark_private(&contents));
                }
            }
        }
        Some(message)
    }
}

/// Logs a request that failed. Others are only logged if the user turned that on.
#[uniffi::export]
pub fn log_request(request: RequestRecord) {
    let shows_contents = is_recording(LogOption::NetworkContents);
    if let Some(message) = request.message(is_recording(LogOption::NetworkRequests), shows_contents) {
        write_log(if request.is_failure() { LogLevel::Warning } else { LogLevel::Detail }, LogArea::Network, message);
    }
}

/// Logs the requests of the core, and remembers the logins that go through it to keep them out of the log.
pub(crate) struct LoggingPlatform(pub Arc<dyn Platform>);

#[async_trait::async_trait]
impl Platform for LoggingPlatform {
    async fn http(&self, request: HttpRequest) -> Result<HttpResponse, CoreError> {
        if is_log_request(&request.url) {
            return self.0.http(request).await;
        }
        let mut record = RequestRecord { method: request.method.clone(), url: request.url.clone(), ..Default::default() };
        let shows_contents = is_recording(LogOption::NetworkContents);
        if shows_contents {
            (record.sent_headers, record.sent_body) = (request.headers.clone(), request.body.clone());
        }
        let started_at = Instant::now();
        let result = self.0.http(request).await;
        record.milliseconds = started_at.elapsed().as_millis() as u64;
        match &result {
            Ok(response) => {
                record.status = Some(response.status);
                record.byte_count = Some(response.body.len() as u64);
                if shows_contents {
                    (record.headers, record.body) = (response.headers.clone(), Some(response.body.clone()));
                }
            }
            // The user left the page that needed it.
            Err(CoreError::Cancelled) => return result,
            Err(e) => record.error = Some(e.log_text()),
        }
        log_request(record);
        result
    }
    async fn authorize(&self, url: String, callback_scheme: String) -> Result<String, CoreError> {
        self.0.authorize(url, callback_scheme).await
    }
    fn secret(&self, key: String) -> Option<String> {
        let secret = self.0.secret(key);
        secret.iter().for_each(|secret| hide_secret(secret));
        secret
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<(), CoreError> {
        value.iter().for_each(|secret| hide_secret(secret));
        self.0.set_secret(key, value)
    }
    fn log(&self, level: LogLevel, area: LogArea, message: String) {
        self.0.log(level, area, message);
    }
}

#[cfg(test)]
mod tests {
    use super::super::redaction::{redact, remove_details};
    use super::*;

    fn record(status: Option<u16>) -> RequestRecord {
        RequestRecord {
            method: "POST".into(), url: "https://site.example/api/list?q=some+title&api_key=abc".into(), milliseconds: 312, status, byte_count: Some(12_300),
            sent_headers: [("Authorization".into(), "Bearer abc".into())].into(), sent_body: Some(br#"{"password":"horse","page":2}"#.into()),
            body: Some("ä".repeat(5000).into_bytes()), ..Default::default()
        }
    }

    #[test]
    fn only_failures_are_logged_without_what_was_read() {
        assert_eq!(record(Some(200)).message(false, false), None);
        assert_eq!(redact(&record(Some(503)).message(false, false).unwrap()), "POST https://site.example – status 503 after 312 ms, 12 KB");
        let lost = RequestRecord { error: Some("The request timed out.".into()), byte_count: None, ..record(None) };
        assert_eq!(redact(&lost.message(false, false).unwrap()), "POST https://site.example – The request timed out after 312 ms");
    }

    #[test]
    fn logins_in_addresses_are_never_logged() {
        let request = RequestRecord { url: "https://alice:p,a)ss@site.example/api".into(), ..record(None) };
        assert_eq!(request.message(false, false).unwrap(), "POST https://site.example – no response after 312 ms, 12 KB");
        assert!(!request.message(true, true).unwrap().contains("alice"));
    }

    #[test]
    fn requests_and_their_contents_are_marked_as_private() {
        let public = "POST https://site.example… – status 200 after 312 ms, 12 KB";
        let address = redact(&record(Some(200)).message(true, false).unwrap());
        assert!(address.contains("/api/list?q=some+title&api_key=(hidden)"), "{address}");
        assert_eq!(remove_details(&address), public);
        let all = redact(&record(Some(200)).message(false, true).unwrap());
        assert!(all.contains("Authorization: (hidden)") && all.contains(r#"{"password":"(hidden)","page":2}"#) && all.contains("ä… (10 KB in all)"), "{all}");
        assert!(!["horse", "abc"].iter().any(|private| all.contains(private)));
        assert_eq!(remove_details(&all), format!("{public}\nSent:\n…\nReceived:\n…"));
    }

    #[test]
    fn pictures_are_only_counted() {
        assert_eq!(format_body(&[0xff, 0xd8, 0xff, 0xe0]), "(4 bytes, not text)");
        assert_eq!(format_body("short".as_bytes()), "short");
    }
}
