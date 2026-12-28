//! Update checks through the app's GitHub releases, and the first start.

use std::collections::HashMap;

use semver::Version;
use serde::Deserialize;

use crate::error::{CoreError, Result};
use crate::log::LogArea;
use crate::net::HttpRequest;
use crate::{Vendetta, app_version};

const RELEASES_URL: &str = "https://api.github.com/repos/vendettaapp/vendetta/releases?per_page=20";
/// The list of releases is cached for this long.
const CACHE_SECONDS: u32 = 3600;
const CACHE_OWNER: &str = "app";
const SKIPPED_KEY: &str = "skippedRelease";
const STARTED_KEY: &str = "hasStarted";

/// An available update.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AppRelease {
    pub version: String,
    /// The notes of all versions since the installed one, newest first.
    pub notes: Vec<ReleaseNote>,
    /// The page with the downloads.
    pub url: String,
}

/// One line of release notes. Its text can contain bold words and links, as in descriptions.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReleaseNote {
    Heading { text: String },
    Item { text: String },
    Text { text: String },
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
}

#[uniffi::export]
pub fn discord_url() -> String {
    "https://discord.gg/kZCwnaUakW".into()
}

#[uniffi::export]
impl Vendetta {
    /// Versions without the extension runtime come from a store, which updates them. The demo doesn't check either.
    pub fn can_check_for_updates(&self) -> bool {
        self.runtime.is_some()
    }

    /// Whether the welcome screen should be shown. Stays true until `complete_first_start`, even if the app is closed before that.
    pub fn is_first_start(&self) -> Result<bool> {
        if self.demo || self.store.setting(STARTED_KEY)?.is_some() {
            return Ok(false);
        }
        let is_new = self.store.trackers()?.is_empty();
        // Installed before the app stored this.
        if !is_new {
            self.complete_first_start()?;
        }
        Ok(is_new)
    }
    pub fn complete_first_start(&self) -> Result<()> {
        self.store.set_setting(STARTED_KEY, Some("true"))
    }

    /// Checks for a newer version when the user requests it.
    pub async fn check_for_update(&self) -> Result<Option<AppRelease>> {
        if !self.can_check_for_updates() { Ok(None) } else { self.newer_release(true).await }
    }
    /// Checks for a newer version at the start. `None` if checks are turned off or the user skipped that version.
    pub async fn check_for_update_at_start(&self) -> Result<Option<AppRelease>> {
        if !self.can_check_for_updates() || !self.app_options()?.checks_for_updates {
            return Ok(None);
        }
        self.unskipped_release().await
    }
    pub fn skip_release(&self, version: String) -> Result<()> {
        self.store.set_setting(SKIPPED_KEY, Some(&version))
    }
}

impl Vendetta {
    async fn unskipped_release(&self) -> Result<Option<AppRelease>> {
        let skipped = self.store.setting(SKIPPED_KEY)?;
        Ok(self.newer_release(false).await?.filter(|r| skipped.as_ref() != Some(&r.version)))
    }

    async fn newer_release(&self, skips_cache: bool) -> Result<Option<AppRelease>> {
        let cached = if skips_cache { None } else { self.store.cached_response(CACHE_OWNER, RELEASES_URL)? };
        let list = match cached {
            Some(list) => list,
            None => {
                let request = HttpRequest {
                    headers: HashMap::from([("Accept".into(), "application/vnd.github+json".into())]),
                    allowed_hosts: vec!["api.github.com".into()],
                    ..HttpRequest::get(RELEASES_URL)
                };
                let list = self.platform.http(request).await?.check(RELEASES_URL)?.body;
                self.store.cache_response(CACHE_OWNER, RELEASES_URL, &list, CACHE_SECONDS)?;
                list
            }
        };
        let update = find_update(serde_json::from_slice(&list).map_err(CoreError::internal)?, &app_version());
        self.platform.log_note(LogArea::App, update.as_ref().map_or("There is no newer version of the app".into(), |release| format!("Version {} of the app is available", release.version)));
        Ok(update)
    }
}

/// Prereleases are only offered to users who have one installed.
fn find_update(list: Vec<Listed>, current: &Version) -> Option<AppRelease> {
    let wanted = |r: &Listed, v: &Version| !r.draft && v > current && (!current.pre.is_empty() || !r.prerelease && v.pre.is_empty());
    let mut found: Vec<_> = list.into_iter().filter_map(|r| Some((r.tag_name.trim_start_matches('v').parse().ok()?, r))).filter(|(v, r)| wanted(r, v)).collect();
    found.sort_by(|(a, _), (b, _)| b.cmp(a));
    let (version, url) = found.first().map(|(v, r)| (v.to_string(), r.html_url.clone()))?;
    let several = found.len() > 1;
    let notes = found.iter().flat_map(|(version, r)| {
        let title = several.then(|| ReleaseNote::Heading { text: version.to_string() });
        title.into_iter().chain(parse_notes(r.body.as_deref().unwrap_or_default()))
    });
    Some(AppRelease { version, notes: notes.collect(), url })
}

/// Parses the text of a GitHub release. Everything from the installation instructions on is for new users and left out.
fn parse_notes(text: &str) -> Vec<ReleaseNote> {
    let mut all = vec![];
    for line in text.lines() {
        let line = line.trim_start_matches(['>', ' ', '\t']).trim_end().replace('`', "");
        let bold = |l: &str| l.strip_prefix("**").and_then(|l| l.strip_suffix("**")).filter(|l| !l.contains("**")).map(str::to_owned);
        if line.starts_with('#') {
            let text = line.trim_start_matches('#').trim();
            let text = bold(text).unwrap_or_else(|| text.to_owned());
            if text.to_lowercase().contains("install") {
                break;
            }
            all.push(ReleaseNote::Heading { text });
        } else if let Some(text) = ["- ", "* ", "+ "].iter().find_map(|mark| line.strip_prefix(mark)) {
            all.push(ReleaseNote::Item { text: text.trim().to_owned() });
        } else if let Some(text) = bold(&line) {
            all.push(ReleaseNote::Heading { text });
        } else if !line.is_empty() && !line.starts_with(['|', '<']) && !["[!", "![", "---", "**Full Changelog"].iter().any(|start| line.starts_with(start)) {
            all.push(ReleaseNote::Text { text: line });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use futures::executor::block_on;
    use serde_json::{Value, json};

    use super::*;
    use crate::tests::Fixture;
    use crate::{Config, HttpResponse, Platform};

    fn release(version: &str, body: &str) -> Value {
        json!({ "tag_name": format!("v{version}"), "html_url": format!("https://x/{version}"), "draft": false, "prerelease": false, "body": body })
    }
    fn found(list: Value, current: &str) -> Option<AppRelease> {
        find_update(serde_json::from_value(list).unwrap(), &current.parse().unwrap())
    }

    #[test]
    fn offers_the_newest_with_what_changed_since() {
        let mut hidden = release("9.0.0", "");
        hidden["draft"] = true.into();
        let mut early = release("0.4.0", "");
        early["prerelease"] = true.into();
        let list = json!([hidden, early, release("0.10.0-beta.1", ""), release("0.2.0", "two"), release("0.3.0", "three"), release("0.1.0", "one"), { "tag_name": "nightly", "html_url": "", "body": null }]);
        let new = found(list.clone(), "0.1.0").unwrap();
        assert_eq!((new.version.as_str(), new.url.as_str()), ("0.3.0", "https://x/0.3.0"));
        let words: Vec<_> = new.notes.iter().map(|n| match n { ReleaseNote::Heading { text } | ReleaseNote::Item { text } | ReleaseNote::Text { text } => text.as_str() }).collect();
        assert_eq!(words, ["0.3.0", "three", "0.2.0", "two"]);
        assert_eq!(found(list.clone(), "0.2.0").unwrap().notes.len(), 1, "one needs no title");
        assert_eq!(found(list.clone(), "0.3.0"), None);
        assert_eq!(found(list, "0.10.0-alpha").unwrap().version, "0.10.0-beta.1", "who has a test version gets the next");
    }

    #[test]
    fn reads_notes_without_what_is_only_for_the_website() {
        let text = "### ✨ New\r\n\r\n> [!NOTE]\n> **Careful** with `this`\n\n**Reader**\n- One\n  - Two\n<!-- x -->\n![a](b)\n**Full Changelog**: https://x\n\n### 📦 Install\n| a |\n### About\nmore";
        let (heading, item) = (|t: &str| ReleaseNote::Heading { text: t.into() }, |t: &str| ReleaseNote::Item { text: t.into() });
        assert_eq!(parse_notes(text), [heading("✨ New"), ReleaseNote::Text { text: "**Careful** with this".into() }, heading("Reader"), item("One"), item("Two")]);
    }

    struct Web(Mutex<(u32, Value)>);
    #[async_trait::async_trait]
    impl Platform for Web {
        async fn http(&self, _: HttpRequest) -> Result<HttpResponse> {
            let mut web = self.0.lock().unwrap();
            web.0 += 1;
            Ok(HttpResponse { status: 200, headers: HashMap::new(), body: web.1.to_string().into_bytes() })
        }
        async fn authorize(&self, _: String, _: String) -> Result<String> { Err(CoreError::Cancelled) }
        fn secret(&self, _: String) -> Option<String> { None }
        fn set_secret(&self, _: String, _: Option<String>) -> Result<()> { Ok(()) }
        fn log(&self, _: crate::LogLevel, _: LogArea, _: String) {}
    }

    #[test]
    fn one_that_was_skipped_only_shows_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let web = std::sync::Arc::new(Web(Mutex::new((0, json!([release("90.0.0", "")])))));
        let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
        let core = Vendetta::new(web.clone(), config, None).unwrap();
        let start = || block_on(core.unskipped_release()).unwrap().map(|r| r.version);
        assert_eq!((start().as_deref(), start().as_deref(), web.0.lock().unwrap().0), (Some("90.0.0"), Some("90.0.0"), 1));
        core.skip_release("90.0.0".into()).unwrap();
        assert_eq!(start(), None);
        web.0.lock().unwrap().1 = json!([release("91.0.0", "")]);
        assert_eq!(block_on(core.newer_release(true)).unwrap().unwrap().version, "91.0.0");
        assert_eq!(start().as_deref(), Some("91.0.0"));
        // Without the extension runtime, updates come from a store.
        assert_eq!(block_on(core.check_for_update()).unwrap(), None);
    }

    #[test]
    fn the_first_start_ends_with_the_answer() {
        let fixture = Fixture::new();
        assert!(fixture.open().is_first_start().unwrap());
        assert!(fixture.open().is_first_start().unwrap(), "nobody answered yet");
        fixture.open().complete_first_start().unwrap();
        assert!(!fixture.open().is_first_start().unwrap());
        let older = Fixture::new();
        block_on(older.open().install_tracker("test".into(), None)).unwrap();
        assert!(!older.open().is_first_start().unwrap(), "someone was here before");
    }
}
