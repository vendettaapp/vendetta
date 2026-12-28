//! Removes private data from the log: logins, addresses, the names of files, and titles unless the user wants them in it.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::{LazyLock, RwLock};

use base64::Engine;
use base64::prelude::BASE64_STANDARD_NO_PAD as STANDARD_NO_PAD;
use url::Url;

use crate::net::is_private_host;

/// Written around the title of a series, so that it can be removed.
pub(super) const TITLE_MARKS: [char; 2] = ['\u{2}', '\u{3}'];

/// Marks the title of a series in a message. The user can export the log without titles.
pub(crate) fn mark_title(name: impl std::fmt::Display) -> String {
    format!("{}{name}{}", TITLE_MARKS[0], TITLE_MARKS[1])
}
/// Written around the parts of an entry that can contain anything, such as the content of a request. They are only there if the user turned
/// that on, and can be removed again.
pub(super) const DETAIL_MARKS: [char; 2] = ['\u{4}', '\u{5}'];

/// Marks a part of a message that can't be made safe to share.
pub(crate) fn mark_private(text: &str) -> String {
    format!("{}{}{}", DETAIL_MARKS[0], text.replace(DETAIL_MARKS, "").replace(TITLE_MARKS, ""), DETAIL_MARKS[1])
}
/// Removes what `mark_private` marked.
pub(super) fn remove_details(text: &str) -> String {
    let mut parts = text.split(DETAIL_MARKS[0]);
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| all + "…" + part.split_once(DETAIL_MARKS[1]).map_or("", |(_, rest)| rest))
}
pub(super) fn remove_titles(text: &str) -> String {
    let mut parts = text.split(TITLE_MARKS[0]);
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| all + "(title)" + part.split_once(TITLE_MARKS[1]).map_or("", |(_, rest)| rest))
}

/// The hosts of the user's own servers. Their addresses can lead to the user, unlike those of public sites.
static OWN_HOSTS: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);

/// Hides the host of one of the user's own servers from now on.
pub(crate) fn hide_host_of(url: &str) {
    let Some(host) = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)) else { return };
    OWN_HOSTS.write().unwrap_or_else(|e| e.into_inner()).insert(host);
}
/// Whether a host is one of the user's own servers, or something in their network.
fn is_own_host(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).to_lowercase();
    !host.is_empty() && (host != "localhost" && is_private_host(&host) || host.parse::<IpAddr>().is_ok() || OWN_HOSTS.read().unwrap_or_else(|e| e.into_inner()).contains(&host))
}

/// Passwords and tokens that the app has stored, to find them wherever they appear.
static SECRETS: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);
/// The names of the user's accounts.
static NAMES: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);

/// Removes a password or token from everything that is logged from now on. Logins are stored as JSON with several.
pub(crate) fn hide_secret(value: &str) {
    fn collect(value: &serde_json::Value, found: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) if text.len() >= 8 && !text.contains(' ') => found.push(text.clone()),
            serde_json::Value::Array(all) => all.iter().for_each(|v| collect(v, found)),
            serde_json::Value::Object(all) => all.values().for_each(|v| collect(v, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    match serde_json::from_str(value) {
        Ok(json @ (serde_json::Value::Object(_) | serde_json::Value::Array(_))) => collect(&json, &mut found),
        _ if value.len() >= 4 => found.push(value.to_owned()),
        _ => {}
    }
    let mut secrets = SECRETS.write().unwrap_or_else(|e| e.into_inner());
    for secret in found {
        // As it is written in the body of a form.
        secrets.insert(url::form_urlencoded::byte_serialize(secret.as_bytes()).collect());
        secrets.insert(secret);
    }
}
/// Removes the name of an account from the contents of requests. Shorter ones could be a part of anything.
pub(crate) fn hide_name(name: &str) {
    if name.chars().count() >= 4 {
        NAMES.write().unwrap_or_else(|e| e.into_inner()).insert(name.to_owned());
    }
}
fn hide_known_secrets(text: &str) -> String {
    let secrets = SECRETS.read().unwrap_or_else(|e| e.into_inner());
    let mut found: Vec<_> = secrets.iter().filter(|secret| text.contains(secret.as_str())).collect();
    // One can be a part of another.
    found.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    found.into_iter().fold(text.to_owned(), |text, secret| text.replace(secret.as_str(), &HIDDEN.to_string()))
}

fn is_token(word: &str) -> bool {
    let digits = word.bytes().filter(u8::is_ascii_digit).count();
    // Names in code can be as long, but rarely contain digits.
    word.len() >= 20 && (digits >= 3 || word.len() >= 40 && digits > 0) && word.bytes().any(|b| b.is_ascii_alphabetic())
}
/// Numbers of errors, such as `Code=-1001`, which are the most useful part of a message. Codes that sign someone in are longer.
fn is_error_number(word: &str) -> bool {
    word.len() <= 6 && word.trim_start_matches('-').len() <= 5 && word.parse::<i32>().is_ok()
}

/// Folders of the system and of installed apps. What is in them has no names that the user gave.
const SYSTEM_FOLDERS: [&str; 7] = ["/apex/", "/system/", "/vendor/", "/data/app/", "/usr/lib/", "/System/Library/", "/private/var/containers/Bundle/"];
const CODE_FILES: [&str; 7] = [".rs", ".swift", ".kt", ".java", ".js", ".so", ".dylib"];

/// The place of a file outside of the system's folders.
fn is_path(word: &str) -> bool {
    word.starts_with('/') && word[1..].contains('/') && !SYSTEM_FOLDERS.iter().any(|folder| word.starts_with(folder)) && !word[1..].split(['/', ':']).next().is_some_and(|host| host.contains('.') && is_own_host(host))
}
/// Names can have spaces, commas and brackets in them. Hiding too much of a message is better than leaving a part of a name.
fn ends_path(word: &str, end: &str) -> bool {
    word.ends_with(':') || end.is_empty() || end.contains(['"', '\n'])
}
/// The name of a file with code and the line in it, for messages that say where something failed.
fn code_file(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    let file = name.split(':').next()?;
    CODE_FILES.iter().any(|end| file.ends_with(end)).then_some(name)
}

fn hide_address(url: &str, rest: &str) -> String {
    let scheme = &url[..url.len() - rest.len()];
    // A user name and password can precede the host. The port isn't private.
    let site = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = site.rsplit('@').next().unwrap_or_default();
    let name = if host.starts_with('[') { host.split_inclusive(']').next() } else { host.split(':').next() }.unwrap_or_default();
    let host = if is_own_host(name) { host.replacen(name, "(address)", 1) } else { host.to_owned() };
    format!("{scheme}{host}{}", if rest.len() > site.len() + 1 { "/…" } else { "" })
}

/// Stands for something that was removed, until the end. Unlike the text for it, it can't be mistaken for the end of an address.
const HIDDEN: char = '\u{6}';
/// Ways to sign in that a request can name before a login, as in `Basic bWU6aG9yc2U=`.
const LOGIN_SCHEMES: [&str; 9] = ["basic", "digest", "bearer", "token", "negotiate", "ntlm", "apikey", "hawk", "oauth"];
/// What can follow a value without being a part of it.
const PUNCTUATION: &str = "\"'<>)]},;:.|";

/// Whether a field, header, cookie or parameter with this name is a part of a login in every kind of text, also in a sentence such as
/// `wrong password: …`.
fn announces_secret(name: &str) -> bool {
    ["password", "passwd", "passphrase", "token", "secret", "authorization", "cookie", "apikey", "credential", "signature", "csrf", "xsrf", "verifier", "clearance", "sessid", "sessionid", "username", "email"].iter().any(|part| name.contains(part))
        || ["pwd", "auth", "xauth", "code", "authcode", "accesskey", "jwt", "bearer", "otp"].contains(&name)
}
/// The same with names that only say so together with a value, as in `pin=1234`.
fn is_private_field(name: &str, is_message: bool) -> bool {
    announces_secret(name) || name.contains("session") || ["pass", "key", "pin", "login", "sid"].contains(&name)
        // The app writes about states of its own.
        || !is_message && ["state", "nonce", "clientid"].contains(&name)
}

/// Removes logins in all their forms, before the text is taken apart: a password can contain whatever ends a word. `is_message` is set for what
/// the app writes, and not for the contents of requests, in which a colon says less.
fn hide_credentials(text: &str, is_message: bool) -> String {
    hide_private_fields(&hide_login_schemes(&hide_user_info(text, is_message)), is_message)
}

/// Removes the name and password before the host of an address, with and without a scheme.
fn hide_user_info(text: &str, is_message: bool) -> String {
    // JSON can escape slashes.
    let text = if text.contains(":\\/\\/") { text.replace("\\/", "/") } else { text.to_owned() };
    let mut hidden = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find("://") {
        let (before, after) = rest.split_at(start + 3);
        hidden.push_str(before);
        let is_quoted = before[..start].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || "+-.".contains(c)).ends_with('"');
        let line = after.split(|c: char| c == '\n' || c == '"' && is_quoted || TITLE_MARKS.contains(&c)).next().unwrap_or_default();
        let line = line.split("://").next().unwrap_or_default();
        let word = line.split(char::is_whitespace).next().unwrap_or_default();
        let site = word.split(['/', '?', '#']).next().unwrap_or_default();
        let length = if let Some(at) = site.rfind('@') {
            // The password can have slashes too, but a page can also be called `/@name`.
            word.rmatch_indices('@').map(|(at, _)| at).find(|at| !word[..*at].ends_with('/')).unwrap_or(at) + 1
        } else if has_valid_port(site, word) {
            0
        } else {
            word.rfind('@').or(line.find('@')).map_or(0, |at| at + 1)
        };
        rest = &after[length..];
    }
    hidden.push_str(rest);
    if !is_message || !hidden.contains('@') {
        return hidden;
    }
    let is_end = |c: char| c.is_whitespace() || c == '"' || TITLE_MARKS.contains(&c);
    hidden.split_inclusive(is_end).map(|piece| {
        let word = piece.trim_end_matches(is_end);
        match word.rsplit_once('@') {
            Some((login, host)) if login.contains(':') && !word.contains("://") => {
                let host = host.find(|c: char| !(c.is_alphanumeric() || "-.:[]".contains(c))).map_or("", |end| &host[end..]);
                format!("{HIDDEN}{host}{}", &piece[word.len()..])
            }
            _ => piece.to_owned(),
        }
    }).collect()
}
/// Whether what follows a host is a port, and not a password with characters that end an address.
fn has_valid_port(site: &str, word: &str) -> bool {
    let Some((host, port)) = site.split_once(':').filter(|_| !site.starts_with('[')) else { return true };
    let after = port.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_port = after.len() < port.len() && !after.starts_with(char::is_alphanumeric);
    !after.contains(char::is_alphanumeric) || !word.contains('@') && (is_port || host.contains('.'))
}

/// Removes what follows the name of a login scheme, wherever it is.
fn hide_login_schemes(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    let mut scheme: Option<String> = None;
    let mut hides_line = false;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let end = &piece[word.len()..];
        hides_line &= !word.contains(TITLE_MARKS);
        if hides_line {
            hides_line = !end.contains('\n');
            hidden.push_str(if hides_line { "" } else { end });
            continue;
        }
        let value = word.trim_start_matches(['"', '\'', '\\']);
        let start = word.len() - value.len();
        let value = value.trim_end_matches(|c: char| PUNCTUATION.contains(c) || c == '\\');
        if scheme.take().is_some_and(|scheme| is_login(&scheme, value)) {
            hidden.push_str(&word[..start]);
            hidden.push(HIDDEN);
            // Several values, as in `Digest username="me", response="…"`.
            hides_line = value.trim_end_matches('=').contains('=') && !end.contains('\n');
            hidden.push_str(if hides_line { "" } else { &piece[start + value.len()..] });
            continue;
        }
        hidden.push_str(piece);
        let name = &word[word.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len()..];
        scheme = Some(name.to_lowercase()).filter(|name| !end.contains('\n') && LOGIN_SCHEMES.contains(&name.as_str()));
    }
    hidden
}
/// The names of the schemes are ordinary words as well, as in `Basic information` or `the token expired`.
fn is_login(scheme: &str, value: &str) -> bool {
    let has_digit = value.contains(|c: char| c.is_ascii_digit());
    let is_mixed = value.contains(|c: char| c.is_ascii_lowercase()) && value.chars().skip(1).any(|c| c.is_ascii_uppercase());
    let is_name_and_password = || STANDARD_NO_PAD.decode(value.trim_end_matches('=').replace('-', "+").replace('_', "/")).ok()
        .and_then(|bytes| String::from_utf8(bytes).ok()).is_some_and(|text| text.contains(':') && !text.contains(char::is_control));
    match scheme {
        "bearer" => !value.is_empty(),
        "basic" if is_name_and_password() => true,
        "token" => value.len() >= 8 && has_digit,
        _ => value.trim_end_matches('=').contains('=') || value.len() >= 8 && (has_digit || is_mixed),
    }
}

/// The end of a text in quotes. In JSON inside of JSON, they have backslashes before them, and those inside of the text have more.
fn find_closing(text: &str, mark: char, backslashes: usize) -> Option<usize> {
    text.match_indices([mark, '\n']).find_map(|(at, found)| {
        let before = text[..at].trim_end_matches('\\').len();
        let count = at - before;
        let is_end = found == "\n" || if backslashes == 0 { count % 2 == 0 } else { count <= backslashes };
        is_end.then_some(if backslashes == 0 { at } else { before })
    })
}

/// Replaces the values of private fields in JSON, forms, headers, cookies, URLs and queries, also if the text is cut off in the middle.
fn hide_private_fields(text: &str, is_message: bool) -> String {
    let is_name = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let is_quote = |c: char| matches!(c, '"' | '\'' | '\\');
    let mut hidden = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(is_name) {
        let length = rest[start..].find(|c| !is_name(c)).unwrap_or(rest.len() - start);
        let (written_name, after) = rest[start..].split_at(length);
        let before = rest[..start].chars().last().or(hidden.chars().last());
        hidden.push_str(&rest[..start + length]);
        rest = after;
        let name = written_name.to_lowercase().replace(['-', '_'], "");
        if !is_private_field(&name, is_message) {
            continue;
        }
        let separator = after.trim_start_matches(|c| is_quote(c) || c == ')').trim_start_matches([' ', '\t']);
        let has_colon = separator.starts_with(':');
        // Queries inside of others are encoded.
        let Some(value) = [":", "=>", "=", "%3D", "%3d"].iter().find_map(|mark| separator.strip_prefix(mark)) else { continue };
        let value = value.trim_start_matches([' ', '\t']);
        let has_quoted_name = before.is_some_and(is_quote);
        // In a sentence, a colon follows other words too.
        let is_in_sentence = has_colon && !has_quoted_name && !value.starts_with(is_quote) && (is_message || before.is_some_and(|c| c != '\n'));
        if is_in_sentence && !(is_message && announces_secret(&name)) {
            continue;
        }
        let word = value.trim_start_matches(is_quote).split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).next().unwrap_or_default();
        // Numbers of errors are the most useful part of a message, unlike codes that sign someone in, which are longer. Or something is counted.
        let is_number = is_message && (name == "code" || name.ends_with('s')) && is_error_number(word);
        if is_number || ["true", "false", "null", "nil", "none"].contains(&word.to_lowercase().as_str()) {
            continue;
        }
        hidden.push_str(&after[..after.len() - value.len()]);
        let quoted = value.trim_start_matches('\\');
        let backslashes = value.len() - quoted.len();
        let mark = quoted.chars().next().filter(|c| matches!(c, '"' | '\''));
        let (quote, inner) = value.split_at(if mark.is_some() { backslashes + 1 } else { 0 });
        let is_header = name.contains("authorization") || name.contains("cookie");
        let has_whole_line = !has_quoted_name && if is_message { is_header } else { has_colon };
        let end = if let Some(mark) = mark {
            find_closing(inner, mark, backslashes)
        } else if inner.starts_with('[') {
            inner.find(']').map(|end| end + 1)
        } else if inner.starts_with('(') && is_message {
            inner.find(')').map(|end| end + 1)
        } else if inner.starts_with('{') {
            // The fields in it are checked by themselves.
            Some(0)
        } else if has_whole_line {
            // A header can have several values, such as cookies.
            inner.find('\n')
        } else if has_colon && has_quoted_name {
            inner.find(['\n', ',', '}'])
        } else if is_message {
            let is_in_quotes = hidden.matches('"').count() % 2 == 1;
            let end = inner.find(|c: char| c == '&' || c == '"' && is_in_quotes || c.is_whitespace()).unwrap_or(inner.len());
            let end = inner[..end].find("%26").unwrap_or(end);
            Some(inner[..end].trim_end_matches(|c| PUNCTUATION.contains(c)).len()).filter(|trimmed| *trimmed > 0).or(Some(end))
        } else {
            inner.find(|c: char| matches!(c, '&' | ';' | ',' | '#' | '"' | '\'' | ')') || c.is_whitespace())
        };
        let end = end.unwrap_or(inner.len());
        let end = inner[..end].find(TITLE_MARKS).unwrap_or(end);
        hidden.push_str(quote);
        if end > 0 {
            hidden.push(HIDDEN);
        }
        rest = &inner[end..];
    }
    hidden + rest
}

/// For parts that the user chose to have in the log, such as the contents of requests: removes only what is recognizable as a login, or as the
/// user's own server.
fn redact_details(text: &str) -> String {
    let text = hide_credentials(&hide_known_secrets(text), false);
    let own_hosts = OWN_HOSTS.read().unwrap_or_else(|e| e.into_inner());
    let names = NAMES.read().unwrap_or_else(|e| e.into_inner());
    let is_end = |c: char| !(c.is_alphanumeric() || "-_.@+%".contains(c));
    text.split_inclusive(is_end).map(|piece| {
        let word = piece.trim_end_matches(is_end);
        let is_mail = word.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
        let is_login = word.starts_with("eyJ") && word.len() > 20;
        let end = &piece[word.len()..];
        if is_mail || is_login || names.contains(word) {
            format!("{HIDDEN}{end}")
        } else if own_hosts.contains(&word.to_lowercase()) || word.contains('.') && is_private_host(word) && word != "127.0.0.1" {
            format!("(address){end}")
        } else {
            piece.to_owned()
        }
    }).collect()
}

/// Removes private data from an entry.
pub(super) fn redact(text: &str) -> String {
    let mut parts = text.split(DETAIL_MARKS[0]);
    let first = redact_text(&hide_known_secrets(parts.next().unwrap_or_default()));
    parts.fold(first, |all, part| {
        let (details, rest) = part.split_once(DETAIL_MARKS[1]).unwrap_or((part, ""));
        format!("{all}{}{}{}{}", DETAIL_MARKS[0], redact_details(details), DETAIL_MARKS[1], redact_text(&hide_known_secrets(rest)))
    }).replace(HIDDEN, "(hidden)")
}

/// Replaces IPv6 addresses in URLs with a name in the local network, which is hidden like all others. Their brackets and colons look like the
/// end of the address.
fn without_brackets(text: &str) -> String {
    let mut parts = text.split("://[");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| match part.split_once(']') {
        Some((host, rest)) if host.contains(':') => format!("{all}://hidden.local{rest}"),
        _ => format!("{all}://[{part}"),
    })
}

/// Removes logins, paths of URLs and files, the user's own servers and mail addresses.
fn redact_text(text: &str) -> String {
    const ENDS: &str = "\"'<>)]},;|\u{2}\u{3}";
    const BETWEEN: [char; 8] = ['.', '/', ':', '=', '&', '?', '$', '('];
    let is_end = |c: char| c.is_whitespace() || ENDS.contains(c);
    let text = without_brackets(&hide_credentials(text, true));
    let mut redacted = String::with_capacity(text.len());
    // Inside of a path. The names of files can have spaces in them.
    let mut is_in_path = false;
    for piece in text.split_inclusive(is_end) {
        let word = piece.trim_end_matches(is_end);
        let end = &piece[word.len()..];
        if is_in_path && !word.starts_with('(') {
            is_in_path = !ends_path(word, end);
            if !is_in_path {
                redacted.push_str(if word.ends_with(':') { ":" } else { "" });
                redacted.push_str(end);
            }
            continue;
        }
        if is_in_path {
            redacted.push(' ');
            is_in_path = false;
        }
        if let Some((_, rest)) = word.split_once("://") {
            redacted.push_str(&hide_address(word, rest));
        } else if is_path(word) {
            match code_file(word) {
                Some(file) => redacted.push_str(&format!("…/{file}")),
                None => {
                    redacted.push_str("(path)");
                    is_in_path = !ends_path(word, end);
                    redacted.push_str(if word.ends_with(':') { ":" } else { "" });
                    if is_in_path {
                        continue;
                    }
                }
            }
        } else if word.contains('@') && word.rsplit('@').next().is_some_and(|host| host.contains('.')) {
            redacted.push(HIDDEN);
        } else {
            let start = redacted.len();
            for part in word.split_inclusive(BETWEEN) {
                let name = part.trim_end_matches(BETWEEN);
                if is_token(name) { redacted.push(HIDDEN) } else { redacted.push_str(name) }
                redacted.push_str(&part[name.len()..]);
            }
            // Java writes addresses as `nas.lan/192.168.1.5:80`. IPv6 addresses have colons in them.
            let names = word.split('/').flat_map(|part| [part.trim_start_matches('[').split(']').next().unwrap_or_default().trim_end_matches(':'), part.split(':').next().unwrap_or_default()]).map(|name| name.trim_end_matches('.'));
            let is_hidden = |name: &str| {
                let host = name.split('%').next().unwrap_or_default();
                if host.contains(':') { host.parse::<IpAddr>().is_ok() } else { host.contains('.') && is_own_host(host) }
            };
            for name in names.filter(|name| is_hidden(name)) {
                let hidden = redacted[start..].replace(name, "(address)");
                redacted.replace_range(start.., &hidden);
            }
        }
        redacted.push_str(end);
    }
    redacted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_private_is_written() {
        hide_host_of("https://comics.someone.example:8443/base");
        for (text, wanted) in [
            ("no answer from https://site.example/comic/some-title?token=abc: timeout", "no answer from https://site.example/… timeout"),
            ("https://site.example refused", "https://site.example refused"),
            ("couldn't refresh http://me:pass@192.168.1.20:4567/api/v1", "couldn't refresh http://(address):4567/…"),
            ("Failed to connect to /10.0.0.7:8080", "Failed to connect to /(address):8080"),
            ("Authorization: Bearer abc.def", "Authorization: (hidden)"),
            ("token=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOjEyMzQ1Njc4OTB9 expired", "token=(hidden) expired"),
            ("signed in as someone@mail.example", "signed in as (hidden)"),
            ("at party.cleo.vendetta.reader.ReaderModel$load$1.invokeSuspend(ReaderModel.kt:55)", "at party.cleo.vendetta.reader.ReaderModel$load$1.invokeSuspend(ReaderModel.kt:55)"),
            ("Vendetta 0.1.1 on iOS 26.1", "Vendetta 0.1.1 on iOS 26.1"),
        ] {
            assert_eq!(redact(text), wanted);
        }
    }

    /// Everything private in them has `s3c` or `alice` in it.
    #[test]
    fn logins_are_hidden_in_every_form() {
        let basic = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, "alice:s3cret");
        let with_basic = [
            "Authorization: Basic BASIC", "authorization=Basic BASIC, x", "sent Basic BASIC", "['Basic BASIC']", r#"{"Authorization": "Basic BASIC"}"#,
            r#"[AnyHashable("Authorization"): Basic BASIC]"#, "{Authorization=[Basic BASIC], Accept=[x]}",
        ].map(|text| text.replace("BASIC", &basic));
        let mut leaks = vec![];
        for text in with_basic.iter().map(String::as_str).chain([
            // Before the host of an address, with everything that could end it.
            "https://alice:s3c,ret@site.example/api", "https://alice:s3c)ret@nas:4567", "https://alice:s3c'ret;s3c|x@site.example", "https://alice:s3c]}ret@nas",
            "https://alice:s3c/r,s3c@nas:80/x", "https://alice:s3c?a#s3c@site.example", "https://alice:s3c@s3c@site.example", "https://alice:s3c@s3c/s3c,s3c@nas",
            "https://alice:s3c ret@site.example", r#"https://alice:"s3c"@site.example"#, "https://alice:<s3c>@site.example", "https://s3ctoken@site.example/x",
            r#"no "https://alice:s3c,s3c@nas" there"#, "https://alice:s3c,x@[fe80::1]:80/x", r#"{"url":"https:\/\/alice:s3c,s3c@site.example\/x"}"#,
            "http://site.example and https://alice:s3c,s3c@nas", "alice:s3c@nas:4567 refused", "alice:s3c,s3c@site.example", "to (alice:s3c;s3c@nas)",
            // Schemes, with and without the name of the header.
            r#"Proxy-Authorization: Digest username="alice", realm="a b", response="s3c""#, r#"with Digest username="alice", realm="a b", response="s3c""#,
            "Authorization: Token s3c", "used Token s3cretabc1", "Authorization: s3c", "WWW Bearer s3c.x-y_z, gone", r#"Token token="s3c,s3c""#,
            // Cookies.
            "Cookie: a=s3c1; cf_clearance=s3c2; b=s3c3", "Set-Cookie: a=1; session=s3c, b=s3c; Path=/", "sent Cookie: a=s3c; b=s3c d", "cookie=a=s3c; b=s3c",
            r#"{"Cookie":"a=s3c; b=s3c"}"#, "cf_clearance=s3c", "PHPSESSID=s3c;",
            // JSON.
            r#"{"password":"s3c","access_token":"s3c"}"#, r#"{"password" : "s3c \"s3c, s3c", "a": 1}"#, r#"{"body":"{\"password\":\"s3c, s3c\"}"}"#,
            r#"{"refreshToken":["s3c","s3c"]}"#, "{'token': 's3c'}", r#"{"username":"alice","password":"s3c"#, r#"{"password":"","token":"s3c"}"#, r#"password = "s3c s3c";"#,
            // Queries, forms and sentences.
            "?user=x&password=s3c,s3c&page=2", "api_key=s3c;s3c", "next=a%3Ftoken%3Ds3c%26page%3D2", "wrong password: s3c,s3c", "Password:s3c", "client-secret: s3c",
            "x-api-key: s3c", "pwd=s3c", "password => s3c", "pin=s3c",
        ]) {
            let is_private = |text: &str| ["s3c", "alice", &basic].iter().any(|private| text.contains(private));
            let hidden = redact(text);
            if is_private(&hidden) {
                leaks.push(format!("{text}\n    {hidden}"));
            }
            // Contents have the same addresses, JSON and schemes.
            let hidden = redact(&mark_private(text));
            if (text.contains("://") || text.starts_with('{') || text.contains(&basic)) && is_private(&hidden) {
                leaks.push(format!("in contents: {text}\n    {hidden}"));
            }
        }
        assert!(leaks.is_empty(), "{}", leaks.join("\n"));
        assert_eq!(redact("password: 12345 and pin=1234"), "password: (hidden) and pin=(hidden)");
        assert_eq!(redact(&format!("{}: gone", mark_title("Cookie: A Story"))), format!("{}: gone", mark_title("Cookie: (hidden)")), "the end of a title stays");
    }

    #[test]
    fn ordinary_messages_stay_readable() {
        for text in [
            "Basic information of 5 series, the token expired", "Basic authentication is required", "Basic auth failed: status 401", "Digest mismatch after 3 tries",
            "The site refused to renew the login: status 400, invalid_grant", "state: paused, key: none, session: over", "Login: the server refused",
            "Changed downloadsOnMobile = false", "cookies: 3, hasToken=true, password: null", "Code=-1001 \"timeout\", status code: 503, errorCode: NOT_FOUND",
            "Unexpected token < in JSON at position 0", "https://site.example: timeout", "https://site.example:8443, https://other.example",
            "party.cleo.vendetta.Reader@1a2b3c is gone", "The jobs of c1 wait for 30 s after failure 2: status 503", "Vendetta 0.1.2 on iOS 26.1, iPhone17,1",
            "(https://site.example), gone", "POST https://site.example – The request timed out after 312 ms",
        ] {
            assert_eq!(redact(text), text);
        }
        assert_eq!(redact("failed: https://alice:s3c,ret@site.example/a/b?c=d after 5 ms"), "failed: https://site.example/… after 5 ms");
        assert_eq!(redact(r#"status 401: {"error":"expired","token":"abc","page":2} after 5 ms"#), r#"status 401: {"error":"expired","token":"(hidden)","page":2} after 5 ms"#);
    }

    #[test]
    fn own_servers_are_hidden_in_every_form() {
        hide_host_of("https://comics.someone.example:8443/base");
        for (text, wanted) in [
            ("GET https://Comics.Someone.example:8443/api failed", "GET https://(address):8443/… failed"),
            ("Unable to resolve host \"comics.someone.example\": no address", "Unable to resolve host \"(address)\": no address"),
            ("http://nas:4567/api and http://nas.local refused", "http://(address):4567/… and http://(address) refused"),
            ("Failed to connect to nas.lan/192.168.1.5:80", "Failed to connect to (address)/(address):80"),
            ("It ended. At nas.local. Then it began", "It ended. At (address). Then it began"),
            ("failed at http://[fe80::1]:80/x", "failed at http://(address):80/…"),
            ("to box.tail1.ts.net now", "to (address) now"),
            ("Failed to connect to [fe80::1]:80, fd00::5%en0: gone", "Failed to connect to [(address)]:80, (address): gone"),
            ("NSErrorFailingURLStringKey=http://nas:4567/api/v1, x", "NSErrorFailingURLStringKey=http://(address):4567/…, x"),
        ] {
            assert_eq!(redact(text), wanted);
        }
    }

    #[test]
    fn names_of_files_are_hidden_and_places_in_code_stay() {
        for (text, wanted) in [
            ("FileNotFoundException: /storage/emulated/0/Comics/Some Title/1 of 5.cbz: open failed: ENOENT", "FileNotFoundException: (path): open failed: ENOENT"),
            ("can't read /storage/0/Some Title.cbz (No such file)", "can't read (path) (No such file)"),
            ("can't read /storage/0/Some, Title (1)/2.cbz: gone", "can't read (path) (1)/2.cbz: gone"),
            ("no \"/var/mobile/Some Title/a.zip\" there", "no \"(path)\" there"),
            ("content://com.provider/tree/Some%20Title gone", "content://com.provider/… gone"),
            ("panicked at /home/me/.cargo/registry/serde-1.0/src/lib.rs:10:5", "panicked at …/lib.rs:10:5"),
            ("#01 pc 000123 /apex/com.android.art/lib64/libart.so (art::Thread+12)", "#01 pc 000123 /apex/com.android.art/lib64/libart.so (art::Thread+12)"),
        ] {
            assert_eq!(redact(text), wanted);
        }
    }

    #[test]
    fn numbers_of_errors_stay() {
        assert_eq!(redact("Error Domain=NSURLErrorDomain Code=-1001 \"x\", status code: 503"), "Error Domain=NSURLErrorDomain Code=-1001 \"x\", status code: 503");
        assert_eq!(redact("code=4f8a and code: 123456"), "code=(hidden) and code: (hidden)");
    }

    #[test]
    fn logins_are_removed_from_contents() {
        for (text, wanted) in [
            (r#"{"user":{"access_token":"abc","id":5},"password" : "a, b"}"#, r#"{"user":{"access_token":"(hidden)","id":5},"password" : "(hidden)"}"#),
            (r#"{"refreshToken":["a","b"],"n":1,"code":123456,"cookies":{"id":1}}"#, r#"{"refreshToken":(hidden),"n":1,"code":(hidden),"cookies":{"id":1}}"#),
            (r#"{"body":"{\"password\":\"horse\",\"a\":1}"}"#, r#"{"body":"{\"password\":\"(hidden)\",\"a\":1}"}"#),
            (r#"{"a":1,"password":"cut o"#, r#"{"a":1,"password":"(hidden)"#),
            ("grant_type=password&username=me&password=horse&page=2", "grant_type=password&username=(hidden)&password=(hidden)&page=2"),
            ("/api/list?page=2&api_key=abc&sort=new", "/api/list?page=2&api_key=(hidden)&sort=new"),
            ("Authorization: Bearer abc\nSet-Cookie: a=b; c=d\nX-Auth-Token: x\nAccept: */*", "Authorization: (hidden)\nSet-Cookie: (hidden)\nX-Auth-Token: (hidden)\nAccept: */*"),
            ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOjEyMzQ1Njc4OTB9 and me@mail.example", "(hidden) and (hidden)"),
            ("from 192.168.1.5 or nas.local", "from (address) or (address)"),
            (r#"{"title":"The Key: Code of Tokens","chapter":"12"}"#, r#"{"title":"The Key: Code of Tokens","chapter":"12"}"#),
        ] {
            let text = redact(&mark_private(text));
            assert_eq!(text.trim_matches(DETAIL_MARKS), wanted);
        }
    }

    #[test]
    fn stored_logins_are_found_anywhere() {
        hide_secret(r#"{"access":"stored/access+token","expires":5}"#);
        hide_secret("correct horse");
        hide_name("stored_reader");
        assert_eq!(redact("x stored/access+token correct horse"), "x (hidden) (hidden)");
        let text = redact(&mark_private("<b>stored/access+token</b> stored%2Faccess%2Btoken correct+horse by stored_reader, stored_readers"));
        assert_eq!(text.trim_matches(DETAIL_MARKS), "<b>(hidden)</b> (hidden) (hidden) by (hidden), stored_readers");
    }

    #[test]
    fn private_parts_can_be_left_out() {
        let text = redact(&format!("GET https://site.example{}: status 200\n{}", mark_private("/comic/some-title?q=x"), mark_private("a \u{5}b\u{4}")));
        assert_eq!(text.replace(DETAIL_MARKS, ""), "GET https://site.example/comic/some-title?q=x: status 200\na b");
        assert_eq!(remove_details(&text), "GET https://site.example…: status 200\n…");
        assert_eq!(remove_details("cut off \u{4}in the mid"), "cut off …");
    }

    #[test]
    fn titles_can_be_left_out() {
        let text = format!("no chapters of {}, or {}: gone", mark_title("Some Title 2"), mark_title("Other"));
        assert_eq!(remove_titles(&redact(&text)), "no chapters of (title), or (title): gone");
        assert_eq!(remove_titles("cut off \u{2}in the mid"), "cut off (title)");
    }
}
