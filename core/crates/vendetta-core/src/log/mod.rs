//! A log that survives crashes, for finding out what went wrong. It doesn't need the database, because it matters most when that can't be
//! opened. A thread of its own writes it, so that nobody waits for the disk.

mod files;
mod frames;
mod redaction;
mod repeats;
mod report;
mod requests;
mod streaming;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::library::text_search::normalize_text;
use crate::net::Platform;
use crate::settings::options::choices;
use crate::t;
use self::files::{LogFiles, StoredEntry, read_all};
use self::redaction::redact;
pub use self::frames::{FrameReport, report_frames};
pub(crate) use self::redaction::{hide_host_of, hide_name, hide_secret, mark_private, mark_title};
use self::redaction::{DETAIL_MARKS, TITLE_MARKS, remove_details, remove_titles};
use self::repeats::{Fold, Repeats, Repetition, repeat_key};
pub(crate) use self::report::describe_settings;
pub use self::report::{LogSharing, export_log, issue_url, short_log};
pub(crate) use self::requests::LoggingPlatform;
pub use self::requests::{RequestRecord, log_request};
pub(crate) use self::streaming::set_target;
pub use self::streaming::{LogServerStatus, log_server_status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LogLevel {
    /// Something didn't work, and the user probably noticed.
    Problem,
    /// Something went wrong that the app can deal with, or that the user caused.
    Warning,
    Normal,
    /// Only written if the user turned it on.
    Detail,
}

choices! {
    /// The part of the app that an entry of the log is about.
    LogArea {
        #[default] App = t::log::APP,
        Settings = t::log::SETTINGS,
        Library = t::log::LIBRARY,
        Trackers = t::log::TRACKERS,
        Sources = t::log::SOURCES,
        Downloads = t::log::DOWNLOADS,
        Reader = t::log::READER,
        Backups = t::log::BACKUPS,
        Notifications = t::log::NOTIFICATIONS,
        Network = t::log::NETWORK,
    }
}

choices! {
    /// What the user can have logged in more detail. All of it is off at first, and turns itself off after a while.
    LogOption {
        /// The address and result of every request. This and the next one can log private data.
        #[default] NetworkRequests = t::log::NETWORK_REQUESTS,
        NetworkContents = t::log::NETWORK_CONTENTS,
        Trackers = t::log::TRACKERS_AND_SYNCING,
        /// Also what plugins and sources print.
        Sources = t::log::SOURCES_AND_PLUGINS,
        Downloads = t::log::DOWNLOADS,
        Reader = t::log::READER,
        /// Which page opened and what was tapped, which can be the title of a series.
        Interface = t::log::PAGES_AND_TAPS,
        Database = t::log::DATABASE,
        /// Jobs and checks, and what the system allows in the background.
        Background = t::log::BACKGROUND_WORK,
        /// Seconds in which frames were dropped, and where the user was, which can be the title of a series.
        Frames = t::log::DROPPED_FRAMES,
    }
}
impl LogOption {
    /// What it is for.
    pub(crate) fn note(self) -> &'static str {
        match self {
            Self::NetworkRequests => t::log::NETWORK_REQUESTS_TEXT,
            Self::NetworkContents => t::log::NETWORK_CONTENTS_TEXT,
            Self::Trackers => t::log::TRACKERS_AND_SYNCING_TEXT,
            Self::Sources => t::log::SOURCES_AND_PLUGINS_TEXT,
            Self::Downloads => t::log::DOWNLOADS_TEXT,
            Self::Reader => t::log::READER_TEXT,
            Self::Interface => t::log::PAGES_AND_TAPS_TEXT,
            Self::Database => t::log::DATABASE_TEXT,
            Self::Background => t::log::BACKGROUND_WORK_TEXT,
            Self::Frames => t::log::DROPPED_FRAMES_TEXT,
        }
        .get()
    }
    /// Whether what it logs can't be made safe to share.
    pub(crate) fn is_private(self) -> bool {
        matches!(self, Self::NetworkRequests | Self::NetworkContents | Self::Sources | Self::Interface | Self::Frames)
    }
    fn bit(self) -> u32 {
        1 << self as u32
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LogEntry {
    /// Stays the same while the log grows.
    pub id: String,
    /// Milliseconds since 1970.
    pub timestamp: i64,
    pub level: LogLevel,
    pub area: LogArea,
    pub text: String,
    /// How often it happened in a row.
    pub count: u32,
    /// When it last happened, if that was several times.
    pub last_timestamp: i64,
    /// Whether the app started here.
    pub is_start: bool,
    /// Whether it has parts that can contain private data, see `LogOption`.
    pub has_private_details: bool,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct LogFilter {
    pub shows_only_problems: bool,
    pub area: Option<LogArea>,
    pub search: String,
    /// The number of entries to return, beginning with the newest.
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LogContent {
    /// Newest first.
    pub entries: Vec<LogEntry>,
    /// The areas that have entries.
    pub areas: Vec<LogArea>,
    /// Whether the title of a series is in the log. Sharing it would tell others what the user reads.
    pub mentions_series: bool,
    /// Whether any entry has private details, also if the option for them is off again.
    pub has_private_details: bool,
    /// Whether there are older entries than those within the limit.
    pub has_more: bool,
}

enum Message {
    Entry(StoredEntry),
    Foreground(bool),
    Clear,
    /// Everything before it is in the file once this is answered.
    Flush(SyncSender<()>),
}

/// What waits for the thread that writes. Before the log is opened, the first messages are kept here.
struct Queue {
    sender: Option<Sender<Message>>,
    early: Vec<Message>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { sender: None, early: vec![] });
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
/// How often the log changed since the app started.
static REVISION: AtomicU64 = AtomicU64::new(0);
/// The bits of the options that are on, and until when, in seconds since 1970.
static RECORDED_OPTIONS: AtomicU32 = AtomicU32::new(0);
static RECORDED_UNTIL: AtomicI64 = AtomicI64::new(0);
/// How long details are logged and the log is sent to a computer, before they turn themselves off.
pub(crate) const LOG_OPTIONS_SECONDS: i64 = 24 * 3600;
/// The version of the app, the device and its system.
static APP_DESCRIPTION: OnceLock<String> = OnceLock::new();
const THREAD_NAME: &str = "log";
const MAX_EARLY_MESSAGES: usize = 200;
/// Longer than the disk usually needs. Waiting longer would keep a crashed app from ending.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
/// Whether something that ends after a day is still on. `until` is in seconds since 1970. If it is further away, the clock was ahead when it was
/// turned on, and it could stay on for years.
pub(crate) fn is_within_a_day(until: i64) -> bool {
    (1..=LOG_OPTIONS_SECONDS * 1000).contains(&until.saturating_mul(1000).saturating_sub(now_ms()))
}
fn send(message: Message) {
    let mut queue = lock(&QUEUE);
    match &queue.sender {
        Some(sender) => drop(sender.send(message)),
        None if queue.early.len() < MAX_EARLY_MESSAGES => queue.early.push(message),
        None => {}
    }
}

/// Writes the entries. Only used by the thread, except in tests.
struct Recorder {
    files: LogFiles,
    repeats: Repeats,
    about: String,
    is_in_foreground: Option<bool>,
    last_at: Option<i64>,
}
impl Recorder {
    fn open(folder: &Path, about: &str) -> std::io::Result<Self> {
        Ok(Self { files: LogFiles::open(folder)?, repeats: Repeats::default(), about: about.to_owned(), is_in_foreground: None, last_at: None })
    }
    /// Writes how the app starts, which is never folded.
    fn start(&mut self, at: i64) -> std::io::Result<()> {
        self.write_new(&StoredEntry { is_start: true, ..StoredEntry::new(at, LogLevel::Normal, LogArea::App, format!("Started: {}", self.about)) })?;
        if let Some(previous) = self.files.replace_description(&self.about).filter(|previous| *previous != self.about) {
            self.write(StoredEntry::new(at, LogLevel::Normal, LogArea::App, format!("Updated since the last start. Before: {previous}")))?;
        }
        if self.files.was_in_foreground() {
            self.write(StoredEntry::new(at, LogLevel::Warning, LogArea::App, "Last time, the app ended while it was open: it crashed, or the device ended it".into()))?;
            self.files.set_in_foreground(false);
        }
        Ok(())
    }
    fn write_new(&mut self, entry: &StoredEntry) -> std::io::Result<()> {
        if self.files.is_full(is_recording_any()) {
            self.files.rotate()?;
            self.repeats.forget_recent();
        }
        // Each has a time of its own, which identifies it.
        let at = self.last_at.filter(|last| (0..1000).contains(&(last - entry.at))).map_or(entry.at, |last| last + 1);
        self.last_at = Some(at);
        let entry = StoredEntry { at, repetition: Repetition { last_at: at, ..entry.repetition }, ..entry.clone() };
        streaming::push_entry(&entry);
        self.files.write(&entry)
    }
    fn write_fold(&mut self, fold: &Fold) -> std::io::Result<()> {
        streaming::push_fold(fold);
        self.files.write_fold(fold)
    }
    /// Removes private data and folds repetitions.
    fn write(&mut self, entry: StoredEntry) -> std::io::Result<()> {
        let entry = StoredEntry { text: redact(&entry.text), ..entry };
        let key = repeat_key((entry.level, entry.area), &entry.text);
        if let Some(fold) = self.repeats.continue_cycle(key, entry.at) {
            if let Some(fold) = fold {
                self.write_fold(&fold)?;
            };
        } else {
            self.save_counts(entry.at)?;
            match self.repeats.start_cycle(key, entry.at) {
                Some(fold) => self.write_fold(&fold)?,
                None => {
                    self.write_new(&entry)?;
                    self.repeats.push(key, entry.at);
                }
            }
        }
        // Loading many pictures at once is normal.
        if entry.level != LogLevel::Detail && let Some(count) = self.repeats.count(key, entry.at) {
            let example: String = entry.text.lines().next().unwrap_or_default().chars().take(200).collect();
            let text = format!("This happened {count} times within a minute, so something may be repeating without end: {example}");
            self.save_counts(entry.at)?;
            self.write_new(&StoredEntry::new(entry.at, LogLevel::Warning, entry.area, text))?;
            self.repeats.forget_recent();
        }
        Ok(())
    }
    fn save_counts(&mut self, at: i64) -> std::io::Result<()> {
        let fold = self.repeats.unsaved(at);
        fold.map_or(Ok(()), |fold| self.write_fold(&fold))
    }
    fn handle(&mut self, message: Message) -> std::io::Result<()> {
        match message {
            Message::Entry(entry) => self.write(entry),
            Message::Foreground(now) => {
                // iOS also says so after the user looked at their notifications.
                if self.is_in_foreground.replace(now) == Some(now) {
                    return Ok(());
                }
                self.files.set_in_foreground(now);
                self.write(StoredEntry::new(now_ms(), LogLevel::Normal, LogArea::App, if now { "Opened" } else { "In the background" }.into()))
            }
            Message::Clear => {
                self.files.clear()?;
                self.repeats.forget_recent();
                self.start(now_ms())
            }
            Message::Flush(done) => {
                let result = self.save_counts(now_ms());
                let _ = done.send(());
                result
            }
        }
    }
    /// Errors are ignored, because there is nowhere to report them.
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = match self.repeats.save_due_at() {
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(due) => messages.recv_timeout(Duration::from_millis((due - now_ms()).clamp(0, 60_000) as u64)),
            };
            let _ = match message {
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => self.save_counts(now_ms()),
                Err(RecvTimeoutError::Disconnected) => return,
            };
            REVISION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Opens the log. Must be called before everything else. `about` is the version of the app, the device and its system.
#[uniffi::export]
pub fn start_log(folder: String, about: String) {
    let folder = PathBuf::from(folder);
    let _ = APP_DESCRIPTION.set(about.clone());
    *lock(&FOLDER) = Some(folder.clone());
    let started_at = now_ms();
    let (sender, receiver) = channel();
    {
        let mut queue = lock(&QUEUE);
        queue.early.drain(..).for_each(|message| drop(sender.send(message)));
        queue.sender = Some(sender);
    }
    let _ = thread::Builder::new().name(THREAD_NAME.into()).spawn(move || {
        let Ok(mut recorder) = Recorder::open(&folder, &about) else { return };
        let _ = recorder.start(started_at);
        recorder.run(&receiver);
    });
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log_crash(format!("The core failed: {info}"));
            default_hook(info);
        }));
    });
}

/// Writes an entry. `message` is English and can contain anything, private data is removed.
#[uniffi::export]
pub fn write_log(level: LogLevel, area: LogArea, message: String) {
    send(Message::Entry(StoredEntry::new(now_ms(), level, area, message)));
}
/// The message without private data and titles, for the log of the system. Others can read that, such as a computer with a cable.
#[uniffi::export]
pub fn system_log_text(message: String) -> String {
    remove_titles(&remove_details(&redact(&message)))
}
/// Writes something that is only logged while the option is on. `private_details` is for what can't be made safe to share, such as the text of a
/// button. The user can leave it out when they share the log.
#[uniffi::export]
pub fn write_log_detail(option: LogOption, area: LogArea, message: String, private_details: Option<String>) {
    if is_recording(option) {
        let details = private_details.map(|details| mark_private(&details)).unwrap_or_default();
        write_log(LogLevel::Detail, area, message + &details);
    }
}
/// Whether an option is on, to only collect what it needs then. Cheap enough to be called for everything.
#[uniffi::export]
pub fn is_recording(option: LogOption) -> bool {
    let options = RECORDED_OPTIONS.load(Ordering::Relaxed);
    if options & option.bit() == 0 {
        return false;
    }
    if is_within_a_day(RECORDED_UNTIL.load(Ordering::Relaxed)) {
        return true;
    }
    // Only one thread says so.
    if RECORDED_OPTIONS.swap(0, Ordering::Relaxed) != 0 {
        write_log(LogLevel::Normal, LogArea::App, "The options for a more detailed log turned themselves off".into());
    }
    false
}
fn is_recording_any() -> bool {
    RECORDED_OPTIONS.load(Ordering::Relaxed) != 0
}
/// Applies the settings of the user. `until` is in seconds since 1970.
pub(crate) fn set_recorded_options(options: &[LogOption], until: i64) {
    RECORDED_UNTIL.store(until, Ordering::Relaxed);
    RECORDED_OPTIONS.store(options.iter().filter(|_| is_within_a_day(until)).fold(0, |bits, option| bits | option.bit()), Ordering::Relaxed);
}
/// Writes why the app ends now, and waits until it is in the file.
#[uniffi::export]
pub fn log_crash(message: String) {
    write_log(LogLevel::Problem, LogArea::App, message);
    flush();
}
/// Waits until everything is in the file.
fn flush() {
    // The thread can't wait for itself.
    if thread::current().name() == Some(THREAD_NAME) || lock(&QUEUE).sender.is_none() {
        return;
    }
    let (done, finished) = sync_channel(1);
    send(Message::Flush(done));
    let _ = finished.recv_timeout(FLUSH_TIMEOUT);
}

/// Changes whenever the log may have changed, so that a page that shows it knows when to read it again.
#[uniffi::export]
pub fn log_revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}
/// Reads the log. This reads files, so it must not run on the main thread.
#[uniffi::export]
pub fn read_log(filter: LogFilter) -> LogContent {
    flush();
    content(stored_entries(), &filter)
}
/// Deletes the log. It begins again with the version of the app.
#[uniffi::export]
pub fn clear_log() {
    send(Message::Clear);
}
/// Must be called when the app enters or leaves the foreground, see `LogFiles::foreground_marker`.
#[uniffi::export]
pub fn set_app_in_foreground(now: bool) {
    send(Message::Foreground(now));
}

fn stored_entries() -> Vec<StoredEntry> {
    lock(&FOLDER).as_ref().map(|folder| read_all(folder)).unwrap_or_default()
}

fn content(stored: Vec<StoredEntry>, filter: &LogFilter) -> LogContent {
    let areas = LogArea::ALL.iter().copied().filter(|area| stored.iter().any(|e| e.area == *area)).collect();
    let mentions_series = stored.iter().any(|e| e.text.contains(TITLE_MARKS));
    let has_private_details = stored.iter().any(StoredEntry::has_private_details);
    let search = normalize_text(filter.search.trim());
    let (mut entries, mut counts_by_time) = (VecDeque::new(), HashMap::new());
    let mut has_more = false;
    for entry in stored {
        // Several can have the same time, also far apart if the clock was set back. A list with the same id twice would crash.
        let number = counts_by_time.entry(entry.at).and_modify(|number| *number += 1).or_insert(0);
        let id = format!("{}-{number}", entry.at);
        if filter.shows_only_problems && !entry.is_problem() || filter.area.is_some_and(|area| area != entry.area) {
            continue;
        }
        let has_private_details = entry.has_private_details();
        let text = entry.text.replace(TITLE_MARKS, "").replace(DETAIL_MARKS, "");
        if !search.is_empty() && !normalize_text(&text).contains(&search) && !normalize_text(&entry.area.label()).contains(&search) {
            continue;
        }
        let StoredEntry { at: timestamp, level, area, is_start, repetition, .. } = entry;
        entries.push_front(LogEntry { id, timestamp, level, area, text, count: repetition.count, last_timestamp: repetition.last_at, is_start, has_private_details });
        if entries.len() > filter.limit as usize {
            entries.pop_back();
            has_more = true;
        }
    }
    LogContent { entries: entries.into(), areas, mentions_series, has_private_details, has_more }
}

/// Shorter names for the levels.
impl dyn Platform {
    pub(crate) fn log_problem(&self, area: LogArea, message: impl Into<String>) {
        self.log(LogLevel::Problem, area, message.into());
    }
    pub(crate) fn log_warning(&self, area: LogArea, message: impl Into<String>) {
        self.log(LogLevel::Warning, area, message.into());
    }
    pub(crate) fn log_note(&self, area: LogArea, message: impl Into<String>) {
        self.log(LogLevel::Normal, area, message.into());
    }
    /// Only if the option is on.
    pub(crate) fn log_detail(&self, option: LogOption, area: LogArea, message: impl FnOnce() -> String) {
        if is_recording(option) {
            self.log(LogLevel::Detail, area, message());
        }
    }
}

/// The entries of all tests go to the same computer, so the test of that must run alone. Thousands from others would push its own ones out.
#[cfg(test)]
static IN_TEST: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const HOUR: i64 = 3_600_000;
    const ALL: LogFilter = LogFilter { shows_only_problems: false, area: None, search: String::new(), limit: 1000 };

    struct TestLog {
        folder: tempfile::TempDir,
        recorder: Recorder,
        _beside_others: std::sync::RwLockReadGuard<'static, ()>,
    }
    impl TestLog {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let recorder = Recorder::open(folder.path(), "Vendetta 0.1.2").unwrap();
            Self { folder, recorder, _beside_others: IN_TEST.read().unwrap_or_else(|e| e.into_inner()) }
        }
        fn note(&mut self, at: i64, text: &str) {
            self.recorder.write(StoredEntry::new(at, LogLevel::Normal, LogArea::Downloads, text.into())).unwrap();
        }
        fn problem(&mut self, at: i64, text: &str) {
            self.recorder.write(StoredEntry::new(at, LogLevel::Problem, LogArea::Sources, text.into())).unwrap();
        }
        fn entries(&mut self) -> Vec<StoredEntry> {
            self.recorder.save_counts(0).unwrap();
            read_all(self.folder.path())
        }
        /// The text, count and last time of each entry.
        fn summary(&mut self) -> Vec<(String, u32, i64)> {
            self.entries().into_iter().map(|e| (e.text, e.repetition.count, e.repetition.last_at)).collect()
        }
        fn size(&self) -> u64 {
            fs::read_dir(self.folder.path()).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum()
        }
    }

    #[test]
    fn repeated_entries_become_one_with_a_count() {
        let mut log = TestLog::new();
        for n in 0..10 {
            log.note(n * 60_000, "waiting");
        }
        log.note(700_000, "done");
        log.note(701_000, "done");
        assert_eq!(log.summary(), [("waiting".into(), 10, 540_000), ("done".into(), 2, 701_000)]);
        assert_eq!(log.entries()[0].at, 0, "it keeps when it began");
    }

    #[test]
    fn short_cycles_are_folded_too() {
        let mut log = TestLog::new();
        log.note(0, "before");
        for n in 0..5 {
            for (i, text) in ["asked", "refused", "waits"].iter().enumerate() {
                log.note(1000 + n * 30_000 + i as i64, text);
            }
        }
        // The last round isn't complete.
        log.note(160_000, "asked");
        log.note(170_000, "done");
        assert_eq!(log.summary(), [("before".into(), 1, 0), ("asked".into(), 6, 160_000), ("refused".into(), 5, 121_001), ("waits".into(), 5, 121_002), ("done".into(), 1, 170_000)]);
    }

    #[test]
    fn what_is_far_apart_or_different_stays() {
        let mut log = TestLog::new();
        log.note(0, "checked");
        log.note(HOUR, "checked");
        log.problem(HOUR + 1, "checked");
        assert_eq!(log.entries().iter().map(|e| e.repetition.count).collect::<Vec<_>>(), [1, 1, 1]);
    }

    #[test]
    fn counts_survive_a_crash() {
        let mut log = TestLog::new();
        for n in 0..100 {
            log.note(n * 5000, "waiting");
        }
        // Nothing was flushed.
        assert!(read_all(log.folder.path())[0].repetition.count > 85);
    }

    /// Issue 1: the app asked the system for the same thing every second, all day, and nothing in the log said so.
    #[test]
    fn a_loop_is_noticed_and_fills_nothing() {
        let mut log = TestLog::new();
        for n in 0..50_000 {
            log.note(n * 1500, "Asked for time in the background");
            log.note(n * 1500 + 700, "Time in the background was refused");
        }
        let entries = log.entries();
        let warnings: Vec<_> = entries.iter().filter(|e| e.level == LogLevel::Warning).collect();
        assert!((1..=2 * 21).contains(&warnings.len()), "at most one for each and hour: {}", warnings.len());
        assert!(warnings[0].text.starts_with("This happened 21 times within a minute") && warnings[0].text.ends_with("Asked for time in the background"), "{}", warnings[0].text);
        assert_eq!(warnings[0].area, LogArea::Downloads);
        assert!(entries.len() < 200, "{}", entries.len());
        assert!(log.size() < 100_000, "{}", log.size());
        let total: u32 = entries.iter().filter(|e| e.level == LogLevel::Normal).map(|e| e.repetition.count).sum();
        assert_eq!(total, 100_000, "none is missing");
    }

    #[test]
    fn the_size_is_limited_and_problems_stay_longer() {
        let mut log = TestLog::new();
        log.note(0, "an ordinary entry");
        log.problem(1, &format!("no chapters of {}", mark_title("Some Title")));
        log.problem(2, &format!("no chapters of {}", mark_title("Some Title")));
        for n in 0..12_000 {
            log.note(HOUR + n * 1000, &format!("entry {n} with a few words"));
        }
        let entries = log.entries();
        assert_eq!((entries[0].level, entries[0].repetition.count), (LogLevel::Problem, 2));
        assert!(entries.iter().all(|e| e.text != "an ordinary entry"));
        assert_eq!(entries.last().unwrap().text, "entry 11999 with a few words");
        assert!(content(entries, &ALL).mentions_series, "the marks stay as well");
        for n in 0..3000 {
            log.problem(20 * HOUR + n * HOUR, &format!("problem {n}: {}", "word ".repeat(200)));
        }
        assert!(log.size() < 700_000, "{}", log.size());
        assert!(log.entries().last().unwrap().text.starts_with("problem 2999"));
    }

    #[test]
    fn everything_is_redacted() {
        let mut log = TestLog::new();
        log.problem(0, "no answer from http://me:pass@192.168.1.20:4567/api/v1?token=abc");
        for n in 0..30 {
            log.note(HOUR + n, "signed in as someone@mail.example");
        }
        let files: String = ["log.txt"].iter().map(|f| fs::read_to_string(log.folder.path().join(f)).unwrap()).collect();
        assert!(!["me:pass", "192.168", "abc", "someone"].iter().any(|private| files.contains(private)), "{files}");
    }

    #[test]
    fn the_log_of_the_system_has_nothing_private() {
        let message = format!("No app opens https://me:pa,ss@site.example/x for {}{}", mark_title("Some Title"), mark_private("/details"));
        assert_eq!(system_log_text(message), "No app opens https://site.example/… for (title)…");
    }

    #[test]
    fn a_clock_that_was_ahead_keeps_nothing_on() {
        let now = now_ms() / 1000;
        assert_eq!([-1, 60, LOG_OPTIONS_SECONDS, LOG_OPTIONS_SECONDS + 60, 365 * 86_400, i64::MAX - now].map(|seconds| is_within_a_day(now + seconds)), [false, true, true, false, false, false]);
    }

    #[test]
    fn the_start_says_what_changed_and_how_the_app_ended() {
        let folder = tempfile::tempdir().unwrap();
        let start = |about: &str, stays_open: bool| {
            let mut recorder = Recorder::open(folder.path(), about).unwrap();
            recorder.start(0).unwrap();
            recorder.handle(Message::Foreground(true)).unwrap();
            recorder.handle(Message::Foreground(true)).unwrap();
            if !stays_open {
                recorder.handle(Message::Foreground(false)).unwrap();
            }
        };
        start("Vendetta 0.1.1", false);
        start("Vendetta 0.1.2", true);
        start("Vendetta 0.1.2", false);
        let texts: Vec<_> = read_all(folder.path()).into_iter().map(|e| (e.is_start, e.text)).collect();
        let texts: Vec<_> = texts.iter().map(|(is_start, text)| (*is_start, text.as_str())).collect();
        assert_eq!(texts, [
            (true, "Started: Vendetta 0.1.1"), (false, "Opened"), (false, "In the background"),
            (true, "Started: Vendetta 0.1.2"), (false, "Updated since the last start. Before: Vendetta 0.1.1"), (false, "Opened"),
            (true, "Started: Vendetta 0.1.2"), (false, "Last time, the app ended while it was open: it crashed, or the device ended it"), (false, "Opened"), (false, "In the background"),
        ]);
    }

    #[test]
    fn a_cleared_log_still_has_its_start() {
        let mut log = TestLog::new();
        log.problem(0, "gone");
        log.recorder.handle(Message::Clear).unwrap();
        let entries = log.entries();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_start && entries[0].text == "Started: Vendetta 0.1.2");
    }

    #[test]
    fn every_entry_has_an_id_of_its_own() {
        let entry = |at| StoredEntry::new(at, LogLevel::Normal, LogArea::App, "x".into());
        let ids: Vec<_> = content(vec![entry(5), entry(7), entry(5), entry(5)], &ALL).entries.into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["5-2", "5-1", "7-0", "5-0"]);
    }

    #[test]
    fn filters_and_searches() {
        let mut log = TestLog::new();
        log.note(0, "paused");
        log.note(0, &format!("downloading {}", mark_title("Pokémon")));
        log.problem(2, "status 503");
        let entries = log.entries();
        let texts = |filter: LogFilter| content(entries.clone(), &filter).entries.into_iter().map(|e| e.text).collect::<Vec<_>>();
        let filter = ALL;
        assert_eq!(texts(filter.clone()), ["status 503", "downloading Pokémon", "paused"], "newest first");
        assert_eq!(texts(LogFilter { shows_only_problems: true, ..filter.clone() }), ["status 503"]);
        assert_eq!(texts(LogFilter { area: Some(LogArea::Downloads), search: " POKEMON".into(), ..filter.clone() }), ["downloading Pokémon"]);
        assert!(texts(LogFilter { shows_only_problems: true, area: Some(LogArea::Downloads), ..filter.clone() }).is_empty());
        let newest = content(entries.clone(), &LogFilter { limit: 1, ..filter.clone() });
        assert_eq!((newest.entries[0].text.as_str(), newest.entries.len(), newest.has_more), ("status 503", 1, true));
        let all = content(entries.clone(), &filter);
        assert!(!all.has_more);
        assert_eq!(all.areas, [LogArea::Sources, LogArea::Downloads]);
        assert_eq!(all.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["2-0", "1-0", "0-0"], "each has a time of its own");
    }
}
