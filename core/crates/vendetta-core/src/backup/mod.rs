//! One file with everything that is the reader's own, to move to another phone or go back to.
//! It never has logins: who gets hold of the file can see what was read, but not act for the reader.

pub(crate) mod foreign;
pub(crate) mod import;
pub(crate) mod kept;

use std::io::{Read, Write};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::all_sources::BUILT_IN;
use crate::browse::arranging;
use crate::error::{CoreError, Result};
use crate::library::history::Reading;
use crate::library::shelf::{Bookmark, CategoryRule, GroupChoice};
use crate::library::statistics::TimeRow;
use crate::model::SeriesItem;
use crate::reader::hidden_pages::HiddenPage;
use crate::series::covers::OwnCover;
use crate::series::options::SeriesOptions;
use crate::settings::MATURE;
use crate::settings::app::APP;
use crate::settings::reader::READER;
use crate::settings::themes::THEMES;
use crate::sources::extensions::Installed;
use crate::sources::{ExtensionChange, SourceLink, SourcePlace};
use crate::store::now;
use crate::t;
use crate::trackers::other_trackers::Twin;
use crate::trackers::setting_keys;
use crate::{LibraryEntry, Tracking, Vendetta};

const FORMAT: &str = "vendetta-backup";
const VERSION: u32 = 1;
/// Unpacked. A small file can grow to anything.
const LIMIT: u64 = 256 << 20;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Backup {
    format: String,
    version: u32,
    pub made_at: i64,
    pub trackers: Vec<TrackerRow>,
    repositories: Vec<RepositoryRow>,
    extension_repositories: Vec<RepositoryRow>,
    /// By package.
    extensions: Vec<String>,
    settings: Vec<(String, String)>,
    #[serde(flatten)]
    pub tables: Tables,
}
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct TrackerRow {
    pub id: String,
    /// Empty for those that ship with the app.
    repository: String,
}
#[derive(Debug, Serialize, Deserialize)]
struct RepositoryRow {
    url: String,
    /// It has to be the same one still.
    key: Option<String>,
}

/// What has rows in the database, as they are there.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tables {
    pub library: Vec<LibraryRow>,
    pub links: Vec<LinkRow>,
    pub choices: Vec<ChoiceRow>,
    pub history: Vec<HistoryRow>,
    pub categories: Vec<CategoryRow>,
    pub group_rules: Vec<GroupRow>,
    pub bookmarks: Vec<BookmarkRow>,
    pub covers: Vec<OwnCover>,
    pub unread: Vec<UnreadRow>,
    pub twins: Vec<Twin>,
    pub series_options: Vec<SeriesOptionsRow>,
    pub unwanted: Vec<UnwantedRow>,
    pub times: Vec<TimeRow>,
    pub hidden_pages: Vec<HiddenPage>,
    pub comment_series: Vec<CommentSeriesRow>,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentSeriesRow {
    /// Where the comments are.
    pub provider: String,
    pub tracker: String,
    pub series: String,
    pub item: SeriesItem,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SeriesOptionsRow {
    pub tracker: String,
    pub series: String,
    pub options: SeriesOptions,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct UnwantedRow {
    pub tracker: String,
    pub item: SeriesItem,
    pub added_at: i64,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct UnreadRow {
    pub tracker: String,
    pub series: String,
    pub chapter: String,
    pub marked_at: i64,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryRow {
    pub tracker: String,
    pub entry: LibraryEntry,
    /// The tracker doesn't have it yet.
    pub waits: bool,
    /// What the tracker had before that change.
    pub base: Option<Tracking>,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkRow {
    pub tracker: String,
    pub series: String,
    pub link: SourceLink,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoiceRow {
    pub tracker: String,
    pub series: String,
    pub source: String,
    pub manga: String,
    pub chapter: String,
    pub picked: String,
    pub tracker_number: Option<String>,
    pub source_number: Option<String>,
    pub chosen_at: i64,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryRow {
    pub tracker: String,
    pub item: SeriesItem,
    pub reading: Reading,
    pub seconds: i64,
    pub first_read_at: i64,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct CategoryRow {
    pub tracker: String,
    pub name: String,
    pub series: Vec<String>,
    #[serde(default)]
    pub rule: CategoryRule,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupRow {
    pub tracker: String,
    /// Empty for all of them.
    pub series: String,
    pub group: String,
    pub choice: GroupChoice,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct BookmarkRow {
    pub tracker: String,
    pub bookmark: Bookmark,
}

/// What a backup holds, to show before it's restored.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackupSummary {
    /// Seconds since 1970.
    pub made_at: i64,
    pub series: u32,
    pub chapters: u32,
    pub sources: u32,
    pub bookmarks: u32,
    pub categories: u32,
    /// What to know before it is restored, if anything.
    pub warning: Option<String>,
}

/// Later versions may add fields, which are skipped, but a higher number means that something else changed.
pub(crate) fn read(data: &[u8]) -> Result<Backup> {
    let not_one = || CoreError::plugin(t::backup::THIS_ISNT_A_VENDETTA_BACKUP.get());
    let mut text = String::new();
    let size = GzDecoder::new(data).take(LIMIT + 1).read_to_string(&mut text).map_err(|_| not_one())?;
    if size as u64 > LIMIT {
        return Err(CoreError::plugin(t::backup::THIS_BACKUP_IS_TOO_LARGE.get()));
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| not_one())?;
    if value["format"] != FORMAT {
        return Err(not_one());
    }
    if value["version"].as_u64().is_none_or(|v| v > u64::from(VERSION)) {
        return Err(CoreError::plugin(t::backup::THIS_BACKUP_IS_FROM_A_NEWER.get()));
    }
    serde_json::from_value(value).map_err(|e| CoreError::plugin(t::backup::damaged(e)))
}

/// Why it can't be restored, if so.
pub fn problem(data: &[u8]) -> Option<CoreError> {
    read(data).err()
}

#[uniffi::export]
impl Vendetta {
    pub fn make_backup(&self) -> Result<Vec<u8>> {
        let trackers = self.store.trackers()?;
        // Named one by one, so that no login can slip in.
        let mut keys = vec![APP.to_owned(), READER.to_owned(), MATURE.to_owned(), THEMES.to_owned(), crate::comments::SETTING.to_owned()];
        keys.extend(trackers.iter().map(|t| t.id.as_str()).chain([BUILT_IN]).flat_map(setting_keys));
        let mut settings = vec![];
        for key in keys {
            settings.extend(self.store.setting(&key)?.map(|value| (key, value)));
        }
        let mut tables = self.store.tables()?;
        self.pack_covers(&mut tables.covers);
        let backup = Backup {
            format: FORMAT.to_owned(),
            version: VERSION,
            made_at: now(),
            trackers: trackers.into_iter().map(|t| TrackerRow { id: t.id, repository: t.repository }).collect(),
            repositories: self.store.repositories()?.into_iter().map(|r| RepositoryRow { url: r.url, key: r.key }).collect(),
            extension_repositories: self.store.extension_repositories()?.into_iter().map(|r| RepositoryRow { url: r.url, key: Some(r.key) }).collect(),
            extensions: self.store.extensions()?.into_iter().map(|e: Installed| e.package).collect(),
            settings,
            tables,
        };
        let mut file = GzEncoder::new(vec![], Compression::default());
        file.write_all(&serde_json::to_vec(&backup).map_err(CoreError::internal)?)?;
        Ok(file.finish()?)
    }

    pub fn describe_backup(&self, data: Vec<u8>) -> Result<BackupSummary> {
        let b = read(&data)?;
        // By name, as far as they are known here.
        let scripts: Vec<_> = b.trackers.iter().filter(|t| b.settings.iter().any(|(key, text)| *key == arranging::key(&t.id) && Self::has_code(text)))
            .map(|t| self.manifest(&t.id).map_or(t.id.clone(), |m| m.name)).collect();
        Ok(BackupSummary {
            warning: (!scripts.is_empty()).then(|| t::backup::has_scripts(scripts.join(", "))),
            made_at: b.made_at,
            series: b.tables.library.len() as u32,
            chapters: b.tables.history.iter().filter(|h| h.reading.finished).count() as u32,
            sources: b.tables.links.len() as u32,
            bookmarks: b.tables.bookmarks.len() as u32,
            categories: b.tables.categories.len() as u32,
        })
    }

    /// Adds what the backup has to what is here. Nothing is removed, and settings become those of the backup, except for the lock.
    /// Trackers and extensions are downloaded again. Returns what couldn't be, in the reader's words.
    pub async fn restore_backup(&self, data: Vec<u8>) -> Result<Vec<String>> {
        let mut backup = read(&data)?;
        let mut failed = vec![];

        for r in &backup.repositories {
            if self.store.repositories()?.iter().any(|known| known.url == r.url) {
                continue;
            }
            match self.add_repository(r.url.clone()).await {
                Ok(_) if self.store.repositories()?.iter().any(|known| known.url == r.url && known.key == r.key) => {}
                Ok(_) => {
                    self.remove_repository(r.url.clone())?;
                    failed.push(t::backup::changed_key(&r.url));
                }
                Err(e) => failed.push(format!("{}: {e}", r.url)),
            }
        }
        for t in &backup.trackers {
            if !self.store.trackers()?.iter().any(|known| known.id == t.id)
                && let Err(e) = self.install(&t.id, Some(t.repository.clone()).filter(|r| !r.is_empty()), None).await
            {
                failed.push(format!("{}: {e}", t.id));
            }
        }

        // Signed in, the tracker knows better what is in the library.
        let mut is_signed_in = std::collections::HashMap::new();
        for row in &backup.tables.library {
            if !is_signed_in.contains_key(&row.tracker) {
                is_signed_in.insert(row.tracker.clone(), self.store.account(&row.tracker)?.is_some());
            }
        }
        backup.tables.covers = self.unpack_covers(backup.tables.covers)?;
        self.store.merge(&backup.tables, |tracker| !is_signed_in.get(tracker).copied().unwrap_or(false))?;
        self.tidy_pictures()?;
        self.restore_settings(&backup)?;

        if self.runs_extensions() {
            self.restore_extensions(&backup, &mut failed).await?;
        }
        Ok(failed)
    }
}

impl Vendetta {
    fn restore_settings(&self, backup: &Backup) -> Result<()> {
        let (locks, delay) = self.app_options().map(|o| (o.locks, o.lock_delay))?;
        let of_trackers: Vec<_> = backup.trackers.iter().map(|t| t.id.as_str()).chain([BUILT_IN]).flat_map(setting_keys).collect();
        for (key, value) in &backup.settings {
            // Whoever made the file doesn't get to write anything else.
            if [APP, READER, MATURE, THEMES, crate::comments::SETTING].contains(&key.as_str()) || of_trackers.contains(key) {
                self.store.set_setting(key, Some(value))?;
            }
        }
        // Someone else's file must not be a way around the lock.
        self.set_app_options(crate::AppOptions { locks, lock_delay: delay, ..self.app_options()? })
    }

    async fn restore_extensions(&self, backup: &Backup, failed: &mut Vec<String>) -> Result<()> {
        let device = SourcePlace::Device;
        for r in &backup.extension_repositories {
            if self.store.extension_repositories()?.iter().any(|known| known.url == r.url) {
                continue;
            }
            match self.add_extension_repository(device, r.url.clone()).await {
                Ok(()) if self.store.extension_repositories()?.iter().any(|known| known.url == r.url && Some(&known.key) == r.key.as_ref()) => {}
                Ok(()) => {
                    self.remove_extension_repository(device, r.url.clone()).await?;
                    failed.push(t::backup::changed_key(&r.url));
                }
                Err(e) => failed.push(format!("{}: {e}", r.url)),
            }
        }
        for package in &backup.extensions {
            if self.store.extensions()?.iter().any(|known| known.package == *package) {
                continue;
            }
            if let Err(e) = self.change_extension(device, package.clone(), ExtensionChange::Install).await {
                failed.push(format!("{}: {e}", package.rsplit('.').next().unwrap_or(package)));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{AppOptions, TrackingStatus};
    use futures::executor::block_on;
    use serde_json::json;

    fn item(id: &str) -> SeriesItem {
        serde_json::from_value(json!({ "id": id, "title": format!("Series {id}") })).unwrap()
    }
    fn reading(chapter: &str, finished: bool) -> Reading {
        Reading { chapter: chapter.into(), name: chapter.into(), page: 3, offset: 0.5, pages: 9, finished, read_at: 0 }
    }
    fn tracking(chapter: &str) -> Tracking {
        Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None }
    }

    #[test]
    fn everything_comes_back() {
        let (old, new, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let from = old.open();
        block_on(from.install_tracker(t(), None)).unwrap();
        from.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        for name in ["Second", "First"] {
            from.add_category(t(), name.into()).unwrap();
        }
        from.arrange_categories(t(), vec!["First".into(), "Second".into()]).unwrap();
        from.categorize(t(), "First".into(), vec!["a".into()], true).unwrap();
        let link = |manga: &str| SourceLink { place: SourcePlace::Device, source: "1".into(), source_name: "S".into(), manga: manga.into(), title: "T".into(), cover: None, detail: None };
        for manga in ["x", "y"] {
            from.link_source(t(), "a".into(), link(manga)).unwrap();
        }
        from.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        from.record_reading(t(), item("a"), reading("c2", false), 5).unwrap();
        from.set_group_rule(t(), None, "G".into(), Some(GroupChoice::Hide)).unwrap();
        from.add_bookmark(t(), Bookmark { item: item("a"), chapter: "c1".into(), name: "1".into(), added_at: 0 }).unwrap();
        from.mark_unread(t(), "a".into(), vec!["c2".into()]).unwrap();
        from.set_own_cover(t(), "a".into(), Some("https://example.com/a.jpg".into())).unwrap();
        from.set_app_options(AppOptions { columns: 4, locks: true, ..from.app_options().unwrap() }).unwrap();
        from.store.set_setting("source-server", Some("a password")).unwrap();
        let account = serde_json::from_value(json!({ "id": "me", "name": "Someone" })).unwrap();
        from.store.save_account("test", &account).unwrap();

        let file = from.make_backup().unwrap();
        let mut text = String::new();
        GzDecoder::new(file.as_slice()).read_to_string(&mut text).unwrap();
        assert!(!text.contains("password") && !text.contains("Someone"));
        let summary = from.describe_backup(file.clone()).unwrap();
        assert_eq!((summary.series, summary.chapters, summary.sources, summary.bookmarks, summary.categories), (1, 1, 2, 1, 2));

        let to = new.open();
        for _ in 0..2 {
            assert_eq!(block_on(to.restore_backup(file.clone())).unwrap(), Vec::<String>::new());
            assert_eq!(to.store.tables().unwrap(), from.store.tables().unwrap(), "and restoring twice changes nothing");
        }
        assert_eq!(to.trackers().unwrap().len(), 2);
        assert_eq!(to.source_links(t(), "a".into()).unwrap()[0].manga, "y", "the preferred one stays first");
        let options = to.app_options().unwrap();
        assert_eq!((options.columns, options.locks), (4, false));
        assert!(to.library(t()).unwrap()[0].pending);
    }

    #[test]
    fn newer_things_stay() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        core.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        core.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        let file = core.make_backup().unwrap();
        core.set_tracking(t(), item("a"), Some(tracking("9"))).unwrap();
        core.record_reading(t(), item("a"), Reading { page: 7, ..reading("c1", false) }, 60).unwrap();
        core.add_category(t(), "New".into()).unwrap();
        block_on(core.restore_backup(file)).unwrap();
        assert_eq!(core.library(t()).unwrap()[0].tracking.chapter.as_deref(), Some("9"));
        let history = core.series_history(t(), "a".into()).unwrap();
        assert!(history[0].page == 7 && history[0].finished);
        assert_eq!(core.categories(t()).unwrap().len(), 1);
    }

    #[test]
    fn other_files_are_refused() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let pack = |text: &str| {
            let mut file = GzEncoder::new(vec![], Compression::default());
            file.write_all(text.as_bytes()).unwrap();
            file.finish().unwrap()
        };
        for file in [b"hello".to_vec(), pack("hello"), pack("{}"), pack(r#"{"format":"vendetta-backup","version":2}"#), pack(r#"{"format":"vendetta-backup","version":1}"#)] {
            assert!(core.describe_backup(file).is_err());
        }
    }

    #[test]
    fn review_restore_keeps_existing_preferred_source_first() {
        let (old, new, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let link = |source: &str, manga: &str| SourceLink {
            place: SourcePlace::Device, source: source.into(), source_name: source.into(), manga: manga.into(), title: "T".into(), cover: None, detail: None,
        };
        let from = old.open();
        from.link_source(t(), "a".into(), link("old-source", "m1")).unwrap();
        let file = from.make_backup().unwrap();

        let to = new.open();
        to.link_source(t(), "a".into(), link("preferred-source", "m2")).unwrap();
        block_on(to.restore_backup(file)).unwrap();
        let links = to.source_links(t(), "a".into()).unwrap();
        assert_eq!(links[0].source, "preferred-source", "restoring an older backup overrode the preferred source");
    }
}
