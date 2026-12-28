//! What the user can pass on: the log with a summary for whoever reads it, and the page to report a problem on.

use serde_json::{Value, json};
use url::Url;

use super::files::StoredEntry;
use super::redaction::{DETAIL_MARKS, TITLE_MARKS, redact, remove_details, remove_titles};
use super::*;
use crate::all_sources::BUILT_IN;
use crate::dates::format_iso;
use crate::error::Result;
use crate::settings::app::{deserialize_known, to_json_map};
use crate::settings::layers::ReaderScope;
use crate::store::JobKind;
use crate::{AppOptions, ReaderOptions, Vendetta};

/// GitHub accepts 65,536 characters for an issue, and the user writes some too.
const MAX_SHORT_CHARS: usize = 50_000;
const WARNING: &str = "WARNING: This file has the addresses or contents of network requests, or other details that can contain logins and what you read. Check it before you share it.";

/// How much of the log is shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LogSharing {
    /// Neither the titles of series nor private details.
    Plain,
    WithTitles,
    /// Also the private details, see `LogOption`.
    Everything,
}

fn format_time(at: i64) -> String {
    format!("{}.{:03}Z", &format_iso(at.div_euclid(1000))[..19], at.rem_euclid(1000))
}

fn format_entry(entry: &StoredEntry, sharing: LogSharing) -> String {
    let text = if sharing == LogSharing::Everything { entry.text.clone() } else { remove_details(&entry.text) };
    let text = if sharing == LogSharing::Plain { remove_titles(&text) } else { text }.replace(TITLE_MARKS, "").replace(DETAIL_MARKS, "");
    let level = match entry.level {
        LogLevel::Problem => "PROBLEM",
        LogLevel::Warning => "WARNING",
        LogLevel::Normal => "",
        LogLevel::Detail => "detail",
    };
    let repetition = if entry.repetition.count > 1 { format!("  [{} times until {}]", entry.repetition.count, format_time(entry.repetition.last_at)) } else { String::new() };
    let gap = if entry.is_start { "\n" } else { "" };
    format!("{gap}{}  {level:<8}{:<14}{text}{repetition}\n", format_time(entry.at), format!("{:?}", entry.area))
}

/// `facts` are lines about the app and the device.
fn summary(facts: &[String]) -> String {
    let about = APP_DESCRIPTION.get().map_or("Vendetta", String::as_str);
    let facts: String = facts.iter().map(|fact| remove_titles(&redact(fact)) + "\n").collect();
    format!("{about}\n{facts}Times are in UTC.\n")
}

fn export(entries: &[StoredEntry], sharing: LogSharing, facts: &[String]) -> String {
    let warning = if sharing == LogSharing::Everything && entries.iter().any(StoredEntry::has_private_details) { format!("{WARNING}\n\n") } else { String::new() };
    let lines: String = entries.iter().map(|entry| format_entry(entry, sharing)).collect();
    format!("{warning}{}\n{}\n", summary(facts), lines.trim())
}

/// The whole log as text, beginning with a summary. `facts` are what the app knows about the device, and `Vendetta::log_facts` if the library
/// could be opened. This reads files, so it must not run on the main thread.
#[uniffi::export]
pub fn export_log(sharing: LogSharing, facts: Vec<String>) -> String {
    flush();
    export(&stored_entries(), sharing, &facts)
}
/// The summary and the last entries, short enough to be pasted into an issue on GitHub, where it folds up. Has neither titles nor private
/// details.
#[uniffi::export]
pub fn short_log(facts: Vec<String>) -> String {
    flush();
    shorten(&stored_entries(), &facts)
}
fn shorten(entries: &[StoredEntry], facts: &[String]) -> String {
    let summary = summary(facts);
    let mut remaining = MAX_SHORT_CHARS.saturating_sub(summary.chars().count());
    let mut lines: Vec<_> = entries.iter().rev().map(|entry| format_entry(entry, LogSharing::Plain)).take_while(|line| {
        let length = line.chars().count();
        let fits = length <= remaining;
        remaining = remaining.saturating_sub(length);
        fits
    }).collect();
    lines.reverse();
    // Text in the log must not end the block.
    let text = format!("{summary}\n{}", lines.concat().trim()).replace("```", "'''");
    format!("<details><summary>Log</summary>\n\n```\n{text}\n```\n\n</details>\n")
}

/// A page for a new GitHub issue with questions and the version filled in. Nothing is sent until the user submits it. `has_log` is whether the
/// short log is in the clipboard.
#[uniffi::export]
pub fn issue_url(has_log: bool) -> String {
    let about = APP_DESCRIPTION.get().map_or("Vendetta", String::as_str);
    let log = if has_log { t::log::PASTE_IT_HERE } else { t::settings::THE_LOG_HELPS };
    let text = format!("**{}**\n\n\n**{}**\n\n\n{log}\n\n---\n{about}", t::settings::WHAT_HAPPENED, t::settings::WHAT_DID_YOU_EXPECT);
    Url::parse_with_params("https://github.com/vendettaapp/vendetta/issues/new", [("body", text)]).map(String::from).unwrap_or_default()
}

/// Settings that say too much about the user, even without their value, and some that say nothing.
const LEFT_OUT_SETTINGS: [&str; 4] = ["blursMature", "hidesMatureReading", "logsUntil", "sendsLogUntil"];
/// Settings with any text that aren't private. The text of others can be the name of a category, or what the user doesn't want to see.
const PUBLIC_TEXTS: [&str; 5] = ["language", "chapterLanguage", "accent", "style", "bar"];

/// Settings as `name = value`, without anything that the user wrote or chose from what they read. `T` are the options that they belong to.
pub(crate) fn describe_settings<'a, T: serde::de::DeserializeOwned>(settings: impl IntoIterator<Item = (&'a String, &'a Value)>) -> Vec<String> {
    settings.into_iter().filter(|(name, _)| !LEFT_OUT_SETTINGS.contains(&name.as_str())).map(|(name, value)| {
        // Only one of a fixed set of choices refuses other texts.
        let refuses = |other: Value| serde_json::from_value::<T>(json!({ name.as_str(): other })).is_err();
        match value {
            Value::Bool(_) | Value::Number(_) | Value::Null => format!("{name} = {value}"),
            Value::String(text) if PUBLIC_TEXTS.contains(&name.as_str()) || refuses(json!("any other text")) => format!("{name} = {text}"),
            Value::Array(all) if all.iter().all(Value::is_string) && refuses(json!(["any other text"])) => format!("{name} = {}", join(all.iter().filter_map(Value::as_str).map(str::to_owned).collect())),
            Value::String(_) | Value::Array(_) | Value::Object(_) => format!("{name} (private)"),
        }
    }).collect()
}

#[uniffi::export]
impl Vendetta {
    /// What helps to understand the log, for its summary: the state of the library without anything private.
    pub fn log_facts(&self) -> Vec<String> {
        // One that fails shouldn't take the others with it.
        let fact = |name: &str, value: Result<String>| format!("{name}: {}", value.unwrap_or_else(|e| format!("unknown, {}", e.log_text())));
        vec![
            fact("Trackers", self.describe_trackers()),
            fact("Sources", self.describe_sources()),
            fact("Library", self.describe_library()),
            fact("Downloads", self.describe_downloads()),
            fact("Changed settings", self.describe_changed_settings()),
        ]
    }
}

fn join(all: Vec<String>) -> String {
    if all.is_empty() { "none".into() } else { all.join(", ") }
}

impl Vendetta {
    fn describe_trackers(&self) -> Result<String> {
        let trackers = self.trackers()?.into_iter().filter(|t| !t.is_built_in);
        Ok(join(trackers.map(|t| format!("{} {}{}", t.name, t.version, if t.account.is_some() { " (signed in)" } else { "" })).collect()))
    }
    fn describe_sources(&self) -> Result<String> {
        let extensions = self.store.extensions()?;
        let servers: Vec<_> = self.servers()?.iter().map(|s| s.kind.label()).collect();
        Ok(format!("{} installed from {} repositories, servers: {}", extensions.len(), self.store.extension_repositories()?.len(), join(servers)))
    }
    fn describe_library(&self) -> Result<String> {
        let mut all = vec![];
        for tracker in self.trackers()? {
            let (count, pending) = (self.store.cached_library(&tracker.id)?.entries.len(), self.store.pending_edit_count(&tracker.id)?);
            if count > 0 || pending > 0 {
                all.push(format!("{count} series on {}{}", tracker.name, if tracker.id != BUILT_IN { format!(" with {pending} changes to send") } else { String::new() }));
            }
        }
        Ok(join(all))
    }
    fn describe_downloads(&self) -> Result<String> {
        let (done, size) = (self.store.downloads(None)?.len(), self.store.downloads_size()?);
        let jobs: Vec<_> = self.store.jobs(None)?.into_iter().filter(|job| job.kind == JobKind::Download).collect();
        let waiting = jobs.iter().filter(|job| job.is_pending()).count();
        Ok(format!("{done} chapters with {} MB, {waiting} waiting, {} failed", size / 1_000_000, jobs.len() - waiting))
    }
    fn describe_changed_settings(&self) -> Result<String> {
        // Through the types, which know only the settings of this version.
        fn changed<T: Default + serde::Serialize + serde::de::DeserializeOwned>(options: &T) -> Result<Vec<String>> {
            let (all, defaults) = (to_json_map(options)?, to_json_map(&T::default())?);
            Ok(describe_settings::<T>(all.iter().filter(|(name, value)| defaults.get(*name) != Some(value))))
        }
        let app: AppOptions = deserialize_known(self.app_settings()?);
        let reader: ReaderOptions = self.reader_options(ReaderScope::All)?;
        Ok(join(changed(&app)?.into_iter().chain(changed(&reader)?.into_iter().map(|setting| format!("reader.{setting}"))).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::redaction::{mark_private, mark_title};
    use super::*;
    use crate::tests::Fixture;

    fn entries() -> Vec<StoredEntry> {
        let mut again = StoredEntry::new(1_700_000_061_500, LogLevel::Problem, LogArea::Sources, format!("no chapters of {}", mark_title("Some Title")));
        (again.repetition.count, again.repetition.last_at) = (12, 1_700_000_100_000);
        vec![
            StoredEntry { is_start: true, ..StoredEntry::new(1_700_000_000_000, LogLevel::Normal, LogArea::App, "Started".into()) },
            again,
            StoredEntry::new(1_700_000_200_000, LogLevel::Detail, LogArea::Network, format!("GET https://site.example{} – status 200", mark_private("/some-title"))),
        ]
    }

    #[test]
    fn a_shared_log_begins_with_a_summary() {
        let facts = ["Storage: 12 GB free".into(), format!("Folder: {}, {}", "http://nas.local/x", mark_title("A"))];
        let text = export(&entries(), LogSharing::Plain, &facts);
        let (summary, lines) = text.split_once("\n\n").unwrap();
        assert!(summary.contains("Storage: 12 GB free\nFolder: http://(address)/…, (title)\nTimes are in UTC."), "{summary}");
        assert_eq!(lines, "2023-11-14T22:13:20.000Z          App           Started\n2023-11-14T22:14:21.500Z  PROBLEM Sources       no chapters of (title)  [12 times until 2023-11-14T22:15:00.000Z]\n2023-11-14T22:16:40.000Z  detail  Network       GET https://site.example… – status 200\n");
    }

    #[test]
    fn private_details_are_only_shared_with_a_warning() {
        let export = |sharing| export(&entries(), sharing, &[]);
        for sharing in [LogSharing::Plain, LogSharing::WithTitles] {
            assert!(!export(sharing).contains("some-title") && !export(sharing).contains("WARNING:"));
        }
        assert!(export(LogSharing::WithTitles).contains("Some Title") && !export(LogSharing::Plain).contains("Some Title"));
        let everything = export(LogSharing::Everything);
        assert!(everything.starts_with("WARNING:") && everything.contains("site.example/some-title") && everything.contains("Some Title"));
        assert!(!everything.contains(TITLE_MARKS) && !everything.contains(DETAIL_MARKS));
        let without = super::export(&entries()[..2], LogSharing::Everything, &[]);
        assert!(!without.contains("WARNING:"), "there is nothing to warn about");
    }

    #[test]
    fn the_short_log_fits_and_has_the_newest() {
        let many: Vec<_> = (0..5000).map(|n| StoredEntry::new(n, LogLevel::Normal, LogArea::App, format!("entry {n} {} ```", mark_title("Some Title")))).collect();
        let text = shorten(&many, &["Storage: 5 GB free".into()]);
        assert!((40_000..52_000).contains(&text.chars().count()), "{}", text.chars().count());
        assert!(text.contains("Storage") && text.contains("entry 4999") && !text.contains("entry 5 ") && !text.contains("Some Title"));
        assert_eq!(text.matches("```").count(), 2);
    }

    #[test]
    fn a_report_asks_what_happened_and_names_the_version() {
        for (has_log, wanted) in [(true, t::log::PASTE_IT_HERE), (false, t::settings::THE_LOG_HELPS)] {
            let url = Url::parse(&issue_url(has_log)).unwrap();
            let (name, body) = url.query_pairs().next().unwrap();
            assert_eq!((url.host_str(), &*name), (Some("github.com"), "body"));
            assert!(body.starts_with("**What happened?**") && body.contains(wanted.get()) && body.lines().last().unwrap().starts_with("Vendetta"), "{body}");
        }
    }

    /// Fills every setting that can hold any text with something that must not get out.
    #[test]
    fn the_summary_has_nothing_that_the_user_wrote() {
        // Changing the address of the computer for the log ends what the test of that sends.
        let _beside_others = IN_TEST.read().unwrap_or_else(|e| e.into_inner());
        let fixture = Fixture::new();
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        let private = "Something Private";
        let mut options = to_json_map(&core.app_options().unwrap()).unwrap();
        let mut filled = 0;
        for (name, value) in options.clone() {
            let candidates = [json!(private), json!([private]), json!({ private: private }), json!({ private: [private] }), json!({ private: { private: private } }), json!([{ "name": private, "address": private, "url": private }])];
            let fits = |candidate: &Value| *candidate != value && serde_json::from_value::<AppOptions>(json!({ name.as_str(): candidate })).is_ok();
            if let Some(candidate) = candidates.into_iter().find(fits).filter(|_| !["language", "chapterLanguage", "accent", "style"].contains(&name.as_str())) {
                options.insert(name, candidate);
                filled += 1;
            }
        }
        assert!(filled > 8, "{filled}");
        options.insert("blursMature".into(), json!(true));
        options.insert("isPrivate".into(), json!(true));
        options.insert("swipeLeft".into(), json!("bookmark"));
        core.set_app_options(serde_json::from_value(Value::Object(options)).unwrap()).unwrap();
        let facts = core.log_facts().join("\n");
        assert!(facts.contains("hiddenWords (private)") && facts.contains("isPrivate = true") && facts.contains("swipeLeft = bookmark"), "{facts}");
        assert!(facts.contains("Test 1.0.0") && facts.contains("0 chapters"), "{facts}");
        assert!(!facts.contains("Private\"") && !facts.contains(private) && !facts.contains("Mature"), "{facts}");
        assert!(!facts.contains("unknown"), "{facts}");
    }
}
