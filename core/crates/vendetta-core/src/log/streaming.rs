//! Sends the log to a computer of the user while it is written, so that it can be watched there. `scripts/log-server.ts` receives it. A thread
//! of its own does this, so that nothing waits for the network. The file always has everything, and is read again after an interruption.

use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use futures_executor::block_on;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use super::files::{StoredEntry, read_all};
use super::redaction::{DETAIL_MARKS, TITLE_MARKS, hide_host_of};
use super::repeats::Fold;
use super::{APP_DESCRIPTION, FOLDER, LOG_OPTIONS_SECONDS, LogArea, LogLevel, flush, is_within_a_day, lock, now_ms, write_log};
use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, HttpResponse, Platform, is_private_host};
use crate::settings::form::{FormQuestion, stored_name};
use crate::sources::servers::parse_server_url;
use crate::store::now;
use crate::{AppOptions, Vendetta, describe_error, t};

/// Where `scripts/log-server.ts` listens.
const DEFAULT_PORT: u16 = 8799;
/// Entries often come several at a time.
const COLLECTING_TIME: Duration = Duration::from_millis(500);
const MAX_BATCH_BYTES: usize = 512 * 1024;
/// If more wait, they are read from the file later.
const MAX_WAITING: usize = 2000;
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);
/// Has a `Position`.
const SENT_FILE: &str = "sent.txt";

/// A line for the computer, with the time of its entry. That is 0 if it is about earlier ones.
type Line = (i64, String);

#[derive(Clone)]
struct Target {
    platform: Arc<dyn Platform>,
    url: String,
}

#[derive(Default)]
struct Stream {
    target: Option<Target>,
    /// When it ends, in seconds since 1970, so that a forgotten switch doesn't send the log for ever.
    until: i64,
    /// Changes with the target. What was collected for one computer must never reach another.
    generation: u64,
    /// What the computer at the address answered first. In another network, the same address can belong to a stranger.
    computer: Option<String>,
    waiting: VecDeque<Line>,
    /// What was read from the file or couldn't be sent, and comes before `waiting`.
    unsent: VecDeque<Line>,
    /// Whether there are entries in the file that were neither sent nor are waiting.
    is_behind: bool,
    retry_wait: Duration,
    sent_count: u64,
    /// Whether the last request worked. `None` before the first one.
    result: Option<Result<()>>,
    has_thread: bool,
}

static STREAM: LazyLock<Mutex<Stream>> = LazyLock::new(Default::default);
static CHANGED: Condvar = Condvar::new();
static IS_ON: AtomicBool = AtomicBool::new(false);

impl Stream {
    fn push(&mut self, line: Line) {
        if self.waiting.len() >= MAX_WAITING {
            self.waiting.clear();
            self.is_behind = true;
        }
        if !self.is_behind {
            self.waiting.push_back(line);
        }
    }
    /// Forgets everything about the previous target.
    fn replace(&mut self, target: Option<Target>, until: i64) {
        IS_ON.store(target.is_some(), Ordering::Relaxed);
        *self = Stream { target, until, generation: self.generation + 1, has_thread: self.has_thread, ..Stream::default() };
        CHANGED.notify_all();
    }
    fn end_if_over(&mut self) {
        if self.target.is_some() && !is_within_a_day(self.until) {
            self.replace(None, 0);
            write_log(LogLevel::Normal, LogArea::App, "Sending the log to a computer turned itself off".into());
        }
    }
}
/// The stream, which has ended if its time is over.
fn stream() -> MutexGuard<'static, Stream> {
    let mut stream = lock(&STREAM);
    stream.end_if_over();
    stream
}
fn push(line: impl FnOnce() -> Line) {
    if IS_ON.load(Ordering::Relaxed) {
        let mut stream = stream();
        if stream.target.is_some() {
            stream.push(line());
            CHANGED.notify_all();
        }
    }
}

/// Whether a request sends the log, so that it isn't logged itself without end.
pub(super) fn is_log_request(url: &str) -> bool {
    IS_ON.load(Ordering::Relaxed) && stream().target.as_ref().is_some_and(|target| url.strip_prefix(&target.url) == Some("/log"))
}

/// Only called with entries that private data was removed from.
pub(super) fn push_entry(entry: &StoredEntry) {
    push(|| entry_line(entry));
}
pub(super) fn push_fold(fold: &Fold) {
    push(|| (0, line(fold.entries.last().map_or(json!({}), |last| json!({ "repeats": fold.entries.len(), "count": last.count, "lastAt": last.last_at })))));
}
fn entry_line(entry: &StoredEntry) -> Line {
    let level = match entry.level {
        LogLevel::Problem => "problem",
        LogLevel::Warning => "warning",
        LogLevel::Normal => "normal",
        LogLevel::Detail => "detail",
    };
    let mut all = json!({ "at": entry.at, "level": level, "area": stored_name(&entry.area), "text": entry.text.replace(TITLE_MARKS, "").replace(DETAIL_MARKS, "") });
    if entry.repetition.count > 1 {
        (all["count"], all["lastAt"]) = (json!(entry.repetition.count), json!(entry.repetition.last_at));
    }
    if entry.has_private_details() {
        all["isPrivate"] = json!(true);
    }
    if entry.is_start {
        all["isStart"] = json!(true);
    }
    (entry.at, line(all))
}
fn line(mut content: Value) -> String {
    content["device"] = json!(APP_DESCRIPTION.get());
    format!("{content}\n")
}

/// Sends the log as the settings say, or no longer. `continues` is set when a library is opened, to go on after the last entry that was sent to
/// the same computer.
pub(crate) fn set_target(platform: &Arc<dyn Platform>, options: &AppOptions, continues: bool) {
    #[cfg(test)]
    {
        if tests::is_turn_of_another() {
            return;
        }
    }
    let mut stream = stream();
    let url = Some(options.log_server.as_str()).filter(|_| options.sends_log && is_within_a_day(options.sends_log_until));
    if stream.target.as_ref().map(|target| target.url.as_str()) == url {
        stream.until = options.sends_log_until;
        return;
    }
    stream.replace(url.map(|url| Target { platform: platform.clone(), url: url.to_owned() }), options.sends_log_until);
    let folder = lock(&FOLDER).clone();
    let Some(url) = url else {
        // Entries from the time while it is off are never sent.
        let _ = folder.map(|folder| fs::remove_file(folder.join(SENT_FILE)));
        return;
    };
    hide_host_of(url);
    if let Some(folder) = &folder {
        match Position::read(folder).filter(|position| continues && position.url == url) {
            Some(position) => (stream.computer, stream.is_behind) = (position.computer, true),
            None => Position { at: now_ms(), url: url.to_owned(), computer: None }.save(folder),
        }
    }
    if !stream.has_thread {
        stream.has_thread = thread::Builder::new().name("log sender".into()).spawn(run).is_ok();
    }
}

/// How far the log was sent, and to which computer.
#[derive(Serialize, Deserialize)]
struct Position {
    /// The time of the last entry that was sent.
    at: i64,
    url: String,
    computer: Option<String>,
}
impl Position {
    fn read(folder: &Path) -> Option<Self> {
        serde_json::from_str(&fs::read_to_string(folder.join(SENT_FILE)).ok()?).ok()
    }
    fn save(&self, folder: &Path) {
        let _ = serde_json::to_string(self).map(|text| fs::write(folder.join(SENT_FILE), text));
    }
}
/// The entries in the file after the last one that was sent.
fn read_unsent(folder: &Path) -> Vec<Line> {
    let Some(sent) = Position::read(folder) else { return vec![] };
    read_all(folder).iter().filter(|entry| entry.at > sent.at).map(entry_line).collect()
}

/// Takes as many lines as fit into one request.
fn take_batch(waiting: &mut VecDeque<Line>) -> Vec<Line> {
    let mut size = 0;
    let count = waiting.iter().take_while(|(_, line)| {
        size += line.len();
        size <= MAX_BATCH_BYTES
    }).count();
    waiting.drain(..count.max(1).min(waiting.len())).collect()
}
/// Sends the lines if the computer at the address is still the same. Returns what it calls itself.
fn send(target: &Target, known: Option<&str>, batch: &[Line]) -> Result<String> {
    let request = |request: HttpRequest| {
        let HttpResponse { status, body, .. } = block_on(target.platform.http(HttpRequest { timeout_seconds: 10, max_bytes: 10_000, ..request }))?;
        if (200..300).contains(&status) { Ok(String::from_utf8_lossy(&body).trim().to_owned()) } else { Err(CoreError::Http { status }) }
    };
    let url = format!("{}/log", target.url);
    let computer = request(HttpRequest::get(url.clone()))?;
    if known.is_some_and(|known| known != computer) {
        return Err(CoreError::plugin(t::log::ANOTHER_COMPUTER.get()));
    }
    request(HttpRequest {
        method: "POST".into(),
        headers: [("content-type".to_owned(), "application/x-ndjson".to_owned())].into(),
        body: Some(batch.iter().map(|(_, line)| line.as_str()).collect::<String>().into_bytes()),
        ..HttpRequest::get(url)
    })?;
    Ok(computer)
}

fn run() {
    loop {
        let (target, generation) = {
            let mut stream = stream();
            loop {
                match &stream.target {
                    Some(target) if stream.is_behind || !stream.waiting.is_empty() || !stream.unsent.is_empty() => break (target.clone(), stream.generation),
                    _ => stream = CHANGED.wait(stream).unwrap_or_else(|e| e.into_inner()),
                }
                stream.end_if_over();
            }
        };
        thread::sleep(COLLECTING_TIME);
        // `None` once the user has turned it off or changed the address, or its time is over.
        let current = || Some(stream()).filter(|stream| stream.generation == generation);
        let folder = lock(&FOLDER).clone();
        let Some(is_behind) = current().map(|mut stream| std::mem::take(&mut stream.is_behind)) else { continue };
        if is_behind && let Some(folder) = &folder {
            flush();
            let unsent = read_unsent(folder);
            let Some(mut stream) = current() else { continue };
            // Entries that came in the meantime can be in both.
            let last = unsent.last().map_or(0, |line| line.0);
            stream.waiting.retain(|line| line.0 > last);
            stream.unsent = unsent.into();
        }
        let Some((batch, known)) = current().map(|mut stream| {
            let batch = if stream.unsent.is_empty() { take_batch(&mut stream.waiting) } else { take_batch(&mut stream.unsent) };
            (batch, stream.computer.clone())
        }) else { continue };
        if batch.is_empty() {
            continue;
        }
        let result = send(&target, known.as_deref(), &batch);
        let Some(mut stream) = current() else { continue };
        stream.result = Some(result.clone().map(|_| ()));
        if let Ok(computer) = result {
            stream.sent_count += batch.len() as u64;
            stream.retry_wait = Duration::ZERO;
            stream.computer = Some(computer.clone());
            if let Some(folder) = &folder && let Some(at) = batch.iter().map(|line| line.0).filter(|at| *at > 0).max() {
                Position { at, url: target.url, computer: Some(computer) }.save(folder);
            }
            continue;
        }
        batch.into_iter().rev().for_each(|line| stream.unsent.push_front(line));
        stream.retry_wait = (stream.retry_wait * 2).clamp(Duration::from_secs(1), MAX_RETRY_WAIT);
        // Continues at once when the user changes the address.
        let wait = stream.retry_wait;
        let _ = CHANGED.wait_timeout_while(stream, wait, |stream| stream.generation == generation);
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LogServerStatus {
    pub is_connected: bool,
    pub text: String,
}

/// Whether the computer receives the log. `None` if it isn't sent.
#[uniffi::export]
pub fn log_server_status() -> Option<LogServerStatus> {
    let stream = stream();
    stream.target.as_ref()?;
    let text = match &stream.result {
        None => t::log::CONNECTING.into(),
        Some(Ok(())) => t::log::connected(stream.sent_count),
        Some(Err(e)) => t::log::not_connected(describe_error(e.clone()).summary),
    };
    Some(LogServerStatus { is_connected: matches!(stream.result, Some(Ok(()))), text })
}

#[uniffi::export]
impl Vendetta {
    /// What to ask before the log is sent to a computer.
    pub fn log_server_question(&self) -> Result<FormQuestion> {
        let is_private = self.app_options()?.log_options.iter().any(|option| option.is_private());
        let message = [Some(t::log::SEND_QUESTION_TEXT.get()), Some(t::log::SEND_QUESTION_PRIVATE.get()).filter(|_| is_private)];
        Ok(FormQuestion { title: t::log::SEND_QUESTION.into(), message: message.into_iter().flatten().collect::<Vec<_>>().join("\n\n"), button: t::log::TURN_ON.into() })
    }
    /// Sends the log to a computer for a day, or stops that. Must only be called after the user has confirmed it, never because of a link.
    pub fn set_log_server(&self, address: String, is_on: bool) -> Result<()> {
        let mut options = self.app_options()?;
        if is_on {
            options.log_server = parse_address(&address)?;
            // Before the change itself is logged.
            hide_host_of(&options.log_server);
        }
        (options.sends_log, options.sends_log_until) = (is_on, if is_on { now() + LOG_OPTIONS_SECONDS } else { 0 });
        self.set_app_options(options)?;
        if is_on {
            // The first entry shows whether the computer can be reached.
            self.platform.log_note(LogArea::App, "The log is sent to a computer from now on");
        }
        Ok(())
    }
}

/// Completes a typed address. Without https, only computers in the local network are allowed, as everybody on the way could read along.
fn parse_address(typed: &str) -> Result<String> {
    let url = parse_server_url(typed).and_then(|url| Url::parse(&url).ok()).ok_or_else(|| CoreError::plugin(t::sources::no_server_address("192.168.1.10")))?;
    let mut url = url;
    if url.scheme() == "http" {
        if !url.host_str().is_some_and(is_private_host) {
            return Err(CoreError::plugin(t::device::WITHOUT_HTTPS_ONLY_SERVERS_ON.get()));
        }
        if url.port().is_none() {
            let _ = url.set_port(Some(DEFAULT_PORT));
        }
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::super::files::LogFiles;
    use super::super::{mark_private, mark_title};
    use crate::tests::Fixture;
    use super::*;

    fn note(at: i64, text: &str) -> StoredEntry {
        StoredEntry::new(at, LogLevel::Normal, LogArea::App, text.into())
    }

    #[test]
    fn only_computers_nearby_can_do_without_https() {
        for (typed, wanted) in [("192.168.1.5", "http://192.168.1.5:8799"), ("http://nas.local:80/", "http://nas.local:8799"), ("10.0.0.2:9000/x/", "http://10.0.0.2:9000/x"), ("logs.example", "https://logs.example")] {
            assert_eq!(parse_address(typed).unwrap(), wanted);
        }
        for typed in ["http://logs.example", "", "ftp://192.168.1.5", "http://me:pass@192.168.1.5"] {
            assert!(parse_address(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn lines_have_everything_but_the_marks() {
        let entry = StoredEntry { is_start: true, ..note(5, &format!("{} {}", mark_title("Some Title"), mark_private("/path"))) };
        let line: Value = serde_json::from_str(&entry_line(&entry).1).unwrap();
        assert_eq!((&line["at"], &line["level"], &line["area"], &line["text"]), (&json!(5), &json!("normal"), &json!("app"), &json!("Some Title /path")));
        assert_eq!((&line["isPrivate"], &line["isStart"], &line["count"]), (&json!(true), &json!(true), &Value::Null));
    }

    #[test]
    fn large_logs_are_sent_in_parts() {
        let mut waiting: VecDeque<Line> = (0..5).map(|n| (n, "x".repeat(200_000))).collect();
        assert_eq!([take_batch(&mut waiting).len(), take_batch(&mut waiting).len(), take_batch(&mut waiting).len(), take_batch(&mut waiting).len()], [2, 2, 1, 0]);
        waiting.push_back((1, "x".repeat(MAX_BATCH_BYTES * 2)));
        assert_eq!(take_batch(&mut waiting).len(), 1, "one that is too long doesn't stop the rest");
    }

    #[test]
    fn what_does_not_fit_is_read_from_the_file() {
        let mut stream = Stream::default();
        (0..MAX_WAITING as i64 + 5).for_each(|n| stream.push((n, String::new())));
        assert!(stream.is_behind && stream.waiting.is_empty());
        let folder = tempfile::tempdir().unwrap();
        let mut files = LogFiles::open(folder.path()).unwrap();
        (1..=5).for_each(|n| files.write(&note(n, "x")).unwrap());
        Position { at: 3, url: String::new(), computer: None }.save(folder.path());
        assert_eq!(read_unsent(folder.path()).iter().map(|line| line.0).collect::<Vec<_>>(), [4, 5]);
    }

    /// Stands for all computers. `name` is the one that answers now, or empty if none does.
    #[derive(Default)]
    struct Network {
        name: Mutex<String>,
        received: Mutex<Vec<(String, Value)>>,
    }
    impl Network {
        /// The entries of this test that arrived, with their address.
        fn texts(&self) -> Vec<(String, String)> {
            lock(&self.received).iter().filter_map(|(url, line)| Some((url.clone(), line["text"].as_str().filter(|text| text.contains("marked"))?.to_owned()))).collect()
        }
        fn answers_as(&self, name: &str) {
            *lock(&self.name) = name.into();
        }
    }
    #[async_trait::async_trait]
    impl Platform for Network {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            let name = lock(&self.name).clone();
            if name.is_empty() {
                return Err(CoreError::Network { reason: "gone".into(), is_offline: false });
            }
            let lines = r.body.map(|body| String::from_utf8(body).unwrap()).unwrap_or_default();
            lock(&self.received).extend(lines.lines().map(|line| (r.url.clone(), serde_json::from_str(line).unwrap())));
            Ok(HttpResponse { status: 200, headers: HashMap::new(), body: name.into_bytes() })
        }
        async fn authorize(&self, _: String, _: String) -> Result<String> {
            Err(CoreError::Cancelled)
        }
        fn secret(&self, _: String) -> Option<String> {
            None
        }
        fn set_secret(&self, _: String, _: Option<String>) -> Result<()> {
            Ok(())
        }
        fn log(&self, _: LogLevel, _: LogArea, _: String) {}
    }

    /// The tests here share one stream, and libraries that other tests open must not stop it.
    static TURN: Mutex<Option<thread::ThreadId>> = Mutex::new(None);
    pub fn is_turn_of_another() -> bool {
        lock(&TURN).is_some_and(|thread| thread != thread::current().id())
    }
    struct Turn(#[expect(dead_code, reason = "held until the test ends")] std::sync::RwLockWriteGuard<'static, ()>);
    impl Turn {
        fn new() -> Self {
            let alone = super::super::IN_TEST.write().unwrap_or_else(|e| e.into_inner());
            *lock(&TURN) = Some(thread::current().id());
            Self(alone)
        }
    }
    impl Drop for Turn {
        fn drop(&mut self) {
            lock(&STREAM).replace(None, 0);
            *lock(&TURN) = None;
        }
    }

    const HOME: &str = "http://192.168.1.5:8799";
    fn sending_to(url: &str) -> AppOptions {
        AppOptions { log_server: url.into(), sends_log: true, sends_log_until: now() + 3600, ..AppOptions::default() }
    }
    fn wait_until(is_done: impl Fn() -> bool) -> bool {
        (0..200).any(|_| is_done() || { thread::sleep(Duration::from_millis(50)); false })
    }
    fn has_failed() -> bool {
        matches!(lock(&STREAM).result, Some(Err(_)))
    }
    fn at(url: &str, text: &str) -> (String, String) {
        (format!("{url}/log"), text.to_owned())
    }

    #[test]
    fn nothing_is_lost_while_the_computer_is_away() {
        let _turn = Turn::new();
        let network = Arc::new(Network::default());
        let platform: Arc<dyn Platform> = network.clone();
        push_entry(&note(1, "marked, before it was turned on"));
        set_target(&platform, &sending_to(HOME), false);
        assert!(log_server_status().is_some_and(|s| !s.is_connected));
        push_entry(&note(2, "a marked first entry"));
        assert!(wait_until(has_failed));
        push_entry(&note(3, "a marked second entry"));
        network.answers_as("home");
        assert!(wait_until(|| network.texts().len() == 2), "{:?}", network.texts());
        assert_eq!(network.texts(), [at(HOME, "a marked first entry"), at(HOME, "a marked second entry")]);
        assert!(wait_until(|| log_server_status().unwrap().is_connected));
        set_target(&platform, &AppOptions::default(), false);
        push_entry(&note(4, "a marked third entry"));
        assert!(log_server_status().is_none());
        thread::sleep(COLLECTING_TIME * 2);
        assert_eq!(network.texts().len(), 2, "nothing is sent any more");
    }

    #[test]
    fn another_computer_never_gets_what_was_meant_for_the_first() {
        const OTHER: &str = "http://192.168.1.6:8799";
        let _turn = Turn::new();
        let network = Arc::new(Network::default());
        let platform: Arc<dyn Platform> = network.clone();
        set_target(&platform, &sending_to(HOME), false);
        push_entry(&note(1, "marked for the first"));
        assert!(wait_until(has_failed));
        // Turned off and on again before the thread notices.
        set_target(&platform, &AppOptions::default(), false);
        set_target(&platform, &sending_to(OTHER), false);
        network.answers_as("other");
        push_entry(&note(2, "marked for the other"));
        assert!(wait_until(|| !network.texts().is_empty()));
        // The same address in another network.
        network.answers_as("stranger");
        push_entry(&note(3, "marked at home"));
        assert!(wait_until(has_failed));
        assert!(log_server_status().unwrap().text.contains(t::log::ANOTHER_COMPUTER.get()));
        assert_eq!(network.texts(), [at(OTHER, "marked for the other")]);
        network.answers_as("other");
        assert!(wait_until(|| network.texts().len() == 2));
        assert_eq!(network.texts()[1], at(OTHER, "marked at home"));
    }

    #[test]
    fn it_ends_after_a_day() {
        let _turn = Turn::new();
        let network = Arc::new(Network::default());
        let platform: Arc<dyn Platform> = network.clone();
        for until in [now() - 1, now() + 365 * 86_400] {
            set_target(&platform, &AppOptions { sends_log_until: until, ..sending_to(HOME) }, true);
            assert!(log_server_status().is_none());
        }
        set_target(&platform, &sending_to(HOME), false);
        push_entry(&note(1, "marked, too late"));
        assert!(wait_until(has_failed));
        lock(&STREAM).until = now() - 1;
        network.answers_as("home");
        push_entry(&note(2, "marked, later"));
        assert!(log_server_status().is_none());
        thread::sleep(Duration::from_secs(2));
        assert!(network.texts().is_empty());
    }

    #[test]
    fn opening_a_library_where_it_is_off_stops_it() {
        let _turn = Turn::new();
        let (with_log, without) = (Fixture::new(), Fixture::new());
        let core = with_log.open();
        core.set_log_server("192.168.1.5".into(), true).unwrap();
        let options = core.app_options().unwrap();
        assert!(options.sends_log && (1..=LOG_OPTIONS_SECONDS).contains(&(options.sends_log_until - now())));
        with_log.open();
        assert!(log_server_status().is_some(), "it continues with the same library");
        without.open();
        assert!(log_server_status().is_none());
        // The clock was ahead when all of it was turned on.
        let later = now() + 365 * 86_400;
        core.set_app_options(AppOptions { log_options: vec![crate::LogOption::Database], log_options_until: later, sends_log_until: later, ..options }).unwrap();
        let options = with_log.open().app_options().unwrap();
        assert!(!options.sends_log && options.log_options.is_empty());
        let stored = core.app_settings().unwrap();
        assert!(!["logs", "logsUntil", "sendsLog", "sendsLogUntil"].iter().any(|key| stored.contains_key(*key)), "it doesn't begin again a year later");
    }

    #[test]
    fn it_continues_only_with_the_same_address() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read_unsent(folder.path()).is_empty() && Position::read(folder.path()).is_none());
        fs::write(folder.path().join(SENT_FILE), "1700000000000").unwrap();
        assert!(Position::read(folder.path()).is_none(), "of an older version, without the address");
    }
}
