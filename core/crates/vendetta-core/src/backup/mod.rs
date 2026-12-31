//! Backup files with the user's data, to move to another phone or to restore an earlier state.
//! They never contain logins: a person who gets the file can see the library, but can't act for the user.

pub(crate) mod account_import;
pub(crate) mod changed_series;
pub(crate) mod failed_backups;
pub(crate) mod folder_copies;
pub(crate) mod import;
pub(crate) mod local_backups;
pub(crate) mod mihon_export;
pub(crate) mod other_apps;
pub(crate) mod parts;
pub(crate) mod sealing;
pub(crate) mod set_aside;
mod settings;
pub(crate) mod webdav;

use std::collections::{BTreeMap, HashSet};
use std::io::{BufWriter, Read};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::all_sources::BUILT_IN;
use crate::backup::parts::{BackupCounts, BackupPart, BackupPartSummary};
use crate::backup::local_backups::WayBack;
use crate::browse::page_layout;
use crate::error::{CoreError, Result};
use crate::library::category_options::CategoryOptions;
use crate::library::history::ChapterProgress;
use crate::library::organization::{Bookmark, CategoryRule, GroupChoice};
use crate::library::text_search::NameKey;
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::reader::favorites::FavoritePage;
use crate::reader::hidden_pages::HiddenPage;
use crate::reader::page_marks::PageMark;
use crate::reader::page_rebuilder::SavedPages;
use crate::series::custom_covers::CustomCover;
use crate::series::options::SeriesOptions;
use crate::settings::MATURE_CONTENT;
use crate::settings::app::APP_PREFIX;
use crate::settings::layers::READER_PREFIX;
use crate::settings::themes::THEMES_KEY;
use crate::sources::extensions::ExtensionOrigin;
use crate::sources::{SourceLink, SourceBackend};
use crate::store::{ReadingRow, now};
use crate::t;
use crate::trackers::setting_keys;
use crate::{LibraryEntry, Tracking, Vendetta};

const FORMAT: &str = "vendetta-backup";
const VERSION: u32 = 2;
/// The limit for all backups after unpacking, because a small compressed file can expand to any size.
const MAX_UNPACKED_BYTES: u64 = 256 << 20;

/// The size of the largest file that can be a backup or a list. The apps check it before they read a file into memory.
#[uniffi::export]
pub fn max_backup_file_bytes() -> u64 {
    MAX_UNPACKED_BYTES
}
/// The year 2100. Damaged files can contain times that no calendar has.
const LATEST_TIME: i64 = 4_102_444_800;
/// The limit for the reading time of one row, so that the sum of all rows can't overflow.
const MAX_READING_SECONDS: i64 = 365 * 86_400;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Backup {
    format: String,
    version: u32,
    #[serde(rename = "made_at")]
    pub created_at: i64,
    pub trackers: Vec<TrackerRow>,
    repositories: Vec<RepositoryRow>,
    extension_repositories: Vec<RepositoryRow>,
    /// Package names.
    extensions: Vec<String>,
    /// Where the extensions come from, by package. Missing in old backups.
    #[serde(default)]
    extension_origins: BTreeMap<String, ExtensionOrigin>,
    settings: Vec<(String, String)>,
    /// Scope, key and JSON value of each option of the app and the reader. Version 1 had one JSON text for each of the two in `settings`.
    #[serde(default)]
    #[serde(rename = "general")]
    app_settings: Vec<(String, String, String)>,
    #[serde(flatten)]
    pub tables: BackupTables,
}
/// The fields that are checked before the rest of a backup is parsed.
#[derive(Default, Deserialize)]
#[serde(default)]
struct BackupHeader {
    format: Value,
    version: Value,
}
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct TrackerRow {
    pub id: String,
    /// Empty for trackers that ship with the app.
    repository: String,
}
#[derive(Debug, Serialize, Deserialize)]
struct RepositoryRow {
    url: String,
    /// The signing key. The repository is only restored if it still has the same key.
    key: Option<String>,
}

/// The rows of the database. They refer to a series by one of its trackers and its id there. `members` lists the ids of a series on all trackers.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupTables {
    /// In version 1, only series on more than one tracker.
    #[serde(alias = "twins")]
    pub members: Vec<MemberRow>,
    pub library: Vec<LibraryRow>,
    pub links: Vec<LinkRow>,
    #[serde(rename = "choices")]
    pub chapter_matches: Vec<ChapterMatchRow>,
    #[serde(rename = "marks")]
    pub chapter_marks: Vec<ChapterMarkRow>,
    pub readings: Vec<ReadingRow>,
    pub categories: Vec<CategoryRow>,
    pub group_rules: Vec<GroupRuleRow>,
    pub bookmarks: Vec<BookmarkRow>,
    pub covers: Vec<CustomCover>,
    pub series_options: Vec<SeriesOptionsRow>,
    #[serde(rename = "counting")]
    pub chapter_offsets: Vec<ChapterOffsetRow>,
    #[serde(rename = "unwanted")]
    pub ignored_series: Vec<IgnoredSeriesRow>,
    pub hidden_pages: Vec<HiddenPage>,
    pub comment_series: Vec<CommentSeriesRow>,
    pub favorite_pages: Vec<FavoritePageRow>,
    pub page_marks: Vec<PageMarkRow>,
    pub rebuilt_pages: Vec<RebuiltPagesRow>,
    /// Reader options of single series.
    #[serde(rename = "own_settings")]
    pub series_settings: Vec<SettingRow>,

    // Only in version 1 and in imports from other apps.
    /// The last reading of each chapter.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<HistoryRow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<UnreadRow>,
    /// Reading times by hour.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<LegacyReadingTimeRow>,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct MemberRow {
    /// The same value for all members of one series.
    #[serde(alias = "cluster")]
    pub group: String,
    pub tracker: String,
    pub item: SeriesItem,
    /// Whether the tracker replaced this id with another one.
    #[serde(default)]
    #[serde(rename = "former")]
    pub is_former: bool,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ChapterMarkRow {
    pub tracker: String,
    pub series: String,
    pub chapter: String,
    pub name: String,
    pub page: u32,
    pub offset: f64,
    pub pages: u32,
    pub finished: bool,
    pub unread: bool,
    pub read_at: i64,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingRow {
    pub tracker: String,
    pub series: String,
    pub key: String,
    pub value: String,
}
/// `pages` is the page count. An upload with another page count is another version of the chapter.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct PageMarkRow {
    pub tracker: String,
    pub series: String,
    pub chapter: String,
    pub pages: u32,
    pub page: u32,
    pub mark: PageMark,
}
/// Pages that the user joined or split.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct RebuiltPagesRow {
    pub tracker: String,
    pub series: String,
    pub chapter: String,
    pub pages: SavedPages,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct FavoritePageRow {
    pub tracker: String,
    pub page: FavoritePage,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentSeriesRow {
    /// The plugin with the comments.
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
/// The chapter that the user started with, and the difference between the tracker's and the source's chapter numbers.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ChapterOffsetRow {
    pub tracker: String,
    pub series: String,
    pub first_chapter: u32,
    #[serde(rename = "ahead")]
    pub offset: i32,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct IgnoredSeriesRow {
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
    /// Whether the last edit wasn't sent to the tracker yet.
    #[serde(rename = "waits")]
    pub is_pending: bool,
    /// The tracking on the tracker before that edit.
    pub base: Option<Tracking>,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkRow {
    pub tracker: String,
    pub series: String,
    pub link: SourceLink,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ChapterMatchRow {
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
    pub reading: ChapterProgress,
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
    #[serde(default)]
    pub options: CategoryOptions,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupRuleRow {
    pub tracker: String,
    /// Empty for a rule that counts for all series.
    pub series: String,
    pub group: String,
    pub choice: GroupChoice,
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct BookmarkRow {
    pub tracker: String,
    pub bookmark: Bookmark,
}
/// The reading time and the number of finished chapters within one hour. Only version 1 has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegacyReadingTimeRow {
    pub tracker: String,
    pub series: String,
    /// Hours since 1970, UTC.
    pub hour: i64,
    pub seconds: i64,
    pub chapters: u32,
}

/// The contents of a backup, shown before it is restored.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackupSummary {
    /// Seconds since 1970.
    pub created_at: i64,
    /// Only the parts that the backup contains.
    pub parts: Vec<BackupPartSummary>,
    /// What restoring leaves out or does besides, or an empty text.
    pub note: String,
}

/// Later app versions may add fields, which are ignored. A higher version number means an incompatible change.
pub(crate) fn parse_backup(data: &[u8]) -> Result<Backup> {
    let not_a_backup = || CoreError::plugin(t::backup::THIS_ISNT_A_VENDETTA_BACKUP.get());
    let mut text = String::new();
    let unpacked_bytes = GzDecoder::new(data).take(MAX_UNPACKED_BYTES + 1).read_to_string(&mut text).map_err(|_| not_a_backup())?;
    if unpacked_bytes as u64 > MAX_UNPACKED_BYTES {
        return Err(CoreError::plugin(t::backup::THIS_BACKUP_IS_TOO_LARGE.get()));
    }
    let header: BackupHeader = serde_json::from_str(&text).map_err(|_| not_a_backup())?;
    if header.format != FORMAT {
        return Err(not_a_backup());
    }
    if header.version.as_u64().is_none_or(|v| v > u64::from(VERSION)) {
        return Err(CoreError::plugin(t::backup::THIS_BACKUP_IS_FROM_A_NEWER.get()));
    }
    let mut backup: Backup = serde_json::from_str(&text).map_err(|e| CoreError::plugin(t::backup::damaged(e)))?;
    backup.created_at = possible_time(backup.created_at);
    backup.tables.limit_times();
    Ok(backup)
}

fn possible_time(seconds: i64) -> i64 {
    seconds.clamp(0, LATEST_TIME)
}
impl BackupTables {
    fn limit_times(&mut self) {
        let limit_all = |times: &mut [&mut i64]| times.iter_mut().for_each(|time| **time = possible_time(**time));
        let limit_duration = |seconds: &mut i64| *seconds = (*seconds).clamp(0, MAX_READING_SECONDS);
        for r in &mut self.readings {
            limit_all(&mut [&mut r.started_at, &mut r.ended_at]);
            limit_duration(&mut r.seconds);
        }
        for r in &mut self.history {
            limit_all(&mut [&mut r.first_read_at, &mut r.reading.read_at]);
            limit_duration(&mut r.seconds);
        }
        for r in &mut self.times {
            r.hour = r.hour.clamp(0, LATEST_TIME / 3600);
            limit_duration(&mut r.seconds);
        }
        self.chapter_marks.iter_mut().for_each(|r| limit_all(&mut [&mut r.read_at]));
        self.unread.iter_mut().for_each(|r| limit_all(&mut [&mut r.marked_at]));
        self.bookmarks.iter_mut().for_each(|r| limit_all(&mut [&mut r.bookmark.added_at]));
        self.favorite_pages.iter_mut().for_each(|r| limit_all(&mut [&mut r.page.added_at]));
        self.ignored_series.iter_mut().for_each(|r| limit_all(&mut [&mut r.added_at]));
    }
}

/// The reason why a file can't be restored, or `None` if it is a valid backup.
pub fn backup_error(data: &[u8]) -> Option<CoreError> {
    parse_backup(data).err()
}

impl Vendetta {
    /// A backup that anyone can open. Files that leave the app come from `export_backup`.
    pub fn create_backup(&self) -> Result<Vec<u8>> {
        let trackers: Vec<_> = self.store.trackers()?.into_iter().map(|t| TrackerRow { id: t.id, repository: t.repository }).collect();
        let settings = self.changed_settings(&trackers)?;
        let mut tables = self.store.export_tables()?;
        self.embed_cover_images(&mut tables.covers);
        self.embed_page_images(&mut tables.favorite_pages);
        let extensions = self.store.extensions()?;
        let backup = Backup {
            format: FORMAT.to_owned(),
            version: VERSION,
            created_at: now(),
            trackers,
            repositories: self.store.repositories()?.into_iter().map(|r| RepositoryRow { url: r.url, key: r.key }).collect(),
            extension_repositories: self.store.extension_repositories()?.into_iter().map(|r| RepositoryRow { url: r.url, key: Some(r.key) }).collect(),
            extensions: extensions.iter().map(|e| e.package.clone()).collect(),
            extension_origins: extensions.into_iter().filter_map(|e| Some((e.package, e.origin?))).collect(),
            settings,
            app_settings: self.app_and_reader_settings()?,
            tables,
        };
        // The JSON of a large library is more than ten times as large as the file, so it is never in memory as a whole.
        let mut file = BufWriter::with_capacity(1 << 16, GzEncoder::new(vec![], Compression::new(3)));
        serde_json::to_writer(&mut file, &backup).map_err(CoreError::internal)?;
        Ok(file.into_inner().map_err(CoreError::internal)?.finish()?)
    }
    /// The settings that the user changed, except for those of the app and the reader. The keys are listed explicitly, so that no login gets into a backup.
    fn changed_settings(&self, trackers: &[TrackerRow]) -> Result<Vec<(String, String)>> {
        let mut keys = vec![MATURE_CONTENT.to_owned(), THEMES_KEY.to_owned(), crate::comments::SETTING.to_owned()];
        keys.extend(ids_with_settings(trackers).flat_map(setting_keys));
        let mut settings = vec![];
        for key in keys {
            settings.extend(self.store.setting(&key)?.map(|value| (key, value)));
        }
        Ok(settings)
    }
    /// Whether restoring the settings of a backup would replace anything.
    fn has_changed_settings(&self) -> Result<bool> {
        let trackers: Vec<_> = self.store.trackers()?.into_iter().map(|t| TrackerRow { id: t.id, repository: t.repository }).collect();
        Ok(self.store.has_settings("*", APP_PREFIX)? || self.store.has_settings("*", READER_PREFIX)? || !self.changed_settings(&trackers)?.is_empty())
    }
}

#[uniffi::export]
impl Vendetta {
    /// Exports the library as CSV for a spreadsheet, another app or another tracker.
    pub fn export_library_csv(&self, tracker: String) -> Result<Vec<u8>> {
        let (mut library, restricted) = (self.library(tracker.clone())?, self.restricted_series()?);
        // Everyone can read a CSV file, so locked series are left out.
        library.retain(|e| !std::iter::once(&e.item.id).chain(&e.other_ids).any(|id| self.is_locked(&restricted, &tracker, id)));
        library.sort_by_cached_key(|e| NameKey::of_title(&e.item.title));
        let scale = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking?.score);
        Ok(other_apps::csv::write_csv(&library, scale.map_or(10.0, |s| s.max)).into_bytes())
    }

    pub fn describe_backup(&self, data: Vec<u8>) -> Result<BackupSummary> {
        let mut backup = parse_backup(&data)?;
        // The names of trackers whose pages have custom code. Trackers that aren't installed here are named by id.
        let scripts: Vec<_> = ids_with_settings(&backup.trackers).filter(|t| backup.settings.iter().any(|(key, text)| *key == page_layout::key(t) && Self::has_code(text)))
            .map(|t| if t == BUILT_IN { t::everything::SOURCES.get().into() } else { self.manifest(t).map_or(t.to_owned(), |m| m.name) }).collect();
        let unknown_repositories = self.unknown_repositories(&backup)?;
        let (contents, additions, skipped_count) = self.count_contents(&backup)?;
        let notes = [
            (additions == BackupCounts::default()).then(|| t::backup::ADDS_NOTHING.get().to_owned()),
            (skipped_count > 0).then(|| t::backup::left_out(skipped_count.into())),
            (!scripts.is_empty()).then(|| t::backup::has_scripts(scripts.join(", "))),
            (!unknown_repositories.is_empty()).then(|| t::backup::adds_programs(unknown_repositories.join(", "))),
        ];
        Ok(BackupSummary {
            created_at: backup.created_at,
            note: notes.into_iter().flatten().collect::<Vec<_>>().join("\n\n"),
            parts: BackupPart::ALL.into_iter().filter(|p| backup.clear(*p)).map(|p| p.summary(&contents, &additions)).collect(),
        })
    }

    /// Adds the given parts of a backup to this device, or all of them with `None`. Nothing is removed. The backup's settings replace the current
    /// ones, except for the app lock. Trackers and extensions are downloaded again, but without all parts, only trackers that the given ones need.
    /// A local backup of the current state is created first. Returns a localized message for each tracker or extension that failed.
    pub async fn restore_backup(&self, data: Vec<u8>, parts: Option<Vec<BackupPart>>) -> Result<Vec<String>> {
        self.platform.log_note(LogArea::Backups, format!("Restores {} of a backup with {} KB", parts.as_ref().map_or("everything".into(), |parts| format!("{parts:?}")), data.len() / 1000));
        let result = self.restore_parts(data, parts).await;
        match &result {
            Ok(failed) => {
                failed.iter().for_each(|reason| self.platform.log_problem(LogArea::Backups, format!("Not restored: {reason}")));
                self.platform.log_note(LogArea::Backups, "Restored a backup");
            }
            Err(e) => self.platform.log_problem(LogArea::Backups, format!("The backup couldn't be restored: {}", e.log_text())),
        }
        result
    }
}

impl Vendetta {
    async fn restore_parts(&self, data: Vec<u8>, parts: Option<Vec<BackupPart>>) -> Result<Vec<String>> {
        let mut backup = parse_backup(&data)?;
        let parts = parts.unwrap_or_else(|| BackupPart::ALL.to_vec());
        let left_out: Vec<_> = BackupPart::ALL.into_iter().filter(|p| !parts.contains(p) && backup.clear(*p)).collect();
        let needed_trackers = if left_out.is_empty() {
            None
        } else {
            let known = self.store.series_numbers()?;
            Some(backup.leave_out_unused_series(parts.contains(&BackupPart::Library), |tracker, id| known.contains_key(&(tracker.to_owned(), id.to_owned()))))
        };
        self.create_way_back(WayBack::Restoring)?;
        let mut failed = vec![];

        let trackers: Vec<_> = backup.trackers.iter().filter(|t| needed_trackers.as_ref().is_none_or(|needed| needed.contains(&t.id))).collect();
        for r in backup.repositories.iter().filter(|r| needed_trackers.is_none() || trackers.iter().any(|t| t.repository == r.url)) {
            if self.store.repositories()?.iter().any(|existing| existing.url == r.url) {
                continue;
            }
            match self.add_repository(r.url.clone()).await {
                Ok(_) if self.store.repositories()?.iter().any(|existing| existing.url == r.url && existing.key == r.key) => {}
                Ok(_) => {
                    self.remove_repository(r.url.clone())?;
                    failed.push(t::backup::changed_key(&r.url));
                }
                Err(e) => failed.push(format!("{}: {e}", r.url)),
            }
        }
        for t in trackers {
            if !self.store.trackers()?.iter().any(|existing| existing.id == t.id)
                && let Err(e) = self.install(&t.id, Some(t.repository.clone()).filter(|r| !r.is_empty()), None).await
            {
                failed.push(format!("{}: {e}", t.id));
            }
        }

        let accepts_library = self.library_filter(&backup)?;
        backup.tables.covers = self.restore_cover_images(backup.tables.covers)?;
        self.restore_page_images(&mut backup.tables.favorite_pages)?;
        self.store.import_tables(&backup.tables, accepts_library)?;
        self.delete_unused_images()?;
        self.migrate_image_urls()?;
        if parts.contains(&BackupPart::Settings) {
            self.restore_settings(&backup)?;
        }

        if self.can_run_extensions() {
            self.restore_extensions(&backup, &mut failed).await?;
        }
        Ok(failed)
    }
}

/// The ids of the trackers whose settings are in a backup, with the built-in one.
fn ids_with_settings(trackers: &[TrackerRow]) -> impl Iterator<Item = &str> {
    trackers.iter().map(|t| t.id.as_str()).chain([BUILT_IN])
}

impl Vendetta {
    /// What a backup contains, what of it this device doesn't have yet, and the number of series that aren't restored, because the user is signed in
    /// to their tracker, which has the current library.
    fn count_contents(&self, backup: &Backup) -> Result<(BackupCounts, BackupCounts, u32)> {
        let tables = &backup.tables;
        let contents = BackupCounts {
            series_count: tables.count_series(|_| true),
            library_count: tables.library.iter().map(|row| &row.tracker).collect::<HashSet<_>>().len() as u32,
            read_chapter_count: (tables.history.iter().filter(|h| h.reading.is_finished).count() + tables.chapter_marks.iter().filter(|m| m.finished).count()) as u32,
            source_link_count: tables.links.len() as u32,
            bookmark_count: tables.bookmarks.len() as u32,
            category_count: tables.categories.iter().map(|c| &c.name).collect::<HashSet<_>>().len() as u32,
            row_count: (tables.library.len() + tables.categories.len()) as u32,
        };
        let (additions, skipped_count) = self.store.preview_import(tables, self.library_filter(backup)?)?;
        Ok((contents, additions, skipped_count))
    }
    /// The addresses of repositories that this device doesn't have yet. Restoring installs trackers and sources from them.
    fn unknown_repositories<'a>(&self, backup: &'a Backup) -> Result<Vec<&'a str>> {
        let known: HashSet<_> = self.store.repositories()?.into_iter().map(|r| r.url).chain(self.store.extension_repositories()?.into_iter().map(|r| r.url)).collect();
        let of_extensions = backup.extension_repositories.iter().filter(|_| self.can_run_extensions());
        Ok(backup.repositories.iter().chain(of_extensions).map(|r| r.url.as_str()).filter(|url| !known.contains(*url)).collect())
    }
    /// Returns a function that says whether to restore the library of a tracker. If the user is signed in, the tracker has the current library.
    fn library_filter(&self, backup: &Backup) -> Result<impl Fn(&str) -> bool + use<>> {
        let mut signed_in = HashSet::new();
        for tracker in backup.tables.library.iter().map(|r| &r.tracker).collect::<HashSet<_>>() {
            if self.store.account(tracker)?.is_some() {
                signed_in.insert(tracker.clone());
            }
        }
        Ok(move |tracker: &str| !signed_in.contains(tracker))
    }
    async fn restore_extensions(&self, backup: &Backup, failed: &mut Vec<String>) -> Result<()> {
        let device = SourceBackend::Device;
        for r in &backup.extension_repositories {
            if self.store.extension_repositories()?.iter().any(|existing| existing.url == r.url) {
                continue;
            }
            match self.add_extension_repository(device, r.url.clone()).await {
                Ok(()) if self.store.extension_repositories()?.iter().any(|existing| existing.url == r.url && Some(&existing.key) == r.key.as_ref()) => {}
                Ok(()) => {
                    self.remove_extension_repository(device, r.url.clone()).await?;
                    failed.push(t::backup::changed_key(&r.url));
                }
                Err(e) => failed.push(format!("{}: {e}", r.url)),
            }
        }
        for package in &backup.extensions {
            if self.store.extensions()?.iter().any(|existing| existing.package == *package) {
                continue;
            }
            if let Err(e) = self.restore_extension(package, backup.extension_origins.get(package)).await {
                failed.push(format!("{}: {e}", package.rsplit('.').next().unwrap_or(package)));
            }
        }
        // Jobs may have been waiting for these extensions.
        self.store.clear_backoff(None)
    }
    async fn restore_extension(&self, package: &str, origin: Option<&ExtensionOrigin>) -> Result<()> {
        let extensions = self.device_extensions()?;
        if origin.is_none() && extensions.has_several_origins(package)? {
            return Err(CoreError::plugin(t::backup::SEVERAL_REPOSITORIES.get()));
        }
        extensions.install(package, origin).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use crate::tests::Fixture;
    use crate::{AppOptions, ReaderMode, ReaderScope, TrackingStatus};
    use futures::executor::block_on;
    use serde_json::json;

    fn item(id: &str) -> SeriesItem {
        serde_json::from_value(json!({ "id": id, "title": format!("Series {id}") })).unwrap()
    }
    fn reading(chapter: &str, finished: bool) -> ChapterProgress {
        ChapterProgress { chapter: chapter.into(), name: chapter.into(), page: 3, page_offset: 0.5, page_count: 9, is_finished: finished, read_at: 0 }
    }
    fn tracking(chapter: &str) -> Tracking {
        Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() }
    }

    #[test]
    fn restoring_brings_back_everything() {
        let (source_device, target_device, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let source = source_device.open();
        block_on(source.install_tracker(t(), None)).unwrap();
        source.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        for name in ["Second", "First"] {
            source.add_category(t(), name.into()).unwrap();
        }
        source.reorder_categories(t(), vec!["First".into(), "Second".into()]).unwrap();
        source.set_category_membership(t(), "First".into(), vec!["a".into()], true).unwrap();
        source.change_category(t(), "First".into(), "checksChapters".into(), crate::FormValue::Toggle { is_on: false }).unwrap();
        let link = |manga: &str| SourceLink { backend: SourceBackend::Device, source: "1".into(), source_name: "S".into(), manga: manga.into(), title: "T".into(), cover: None, detail: None };
        for manga in ["x", "y"] {
            source.link_source(t(), "a".into(), link(manga)).unwrap();
        }
        source.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        source.record_reading(t(), item("a"), reading("c2", false), 5).unwrap();
        source.set_group_rule(t(), None, "G".into(), Some(GroupChoice::Hide)).unwrap();
        source.add_bookmark(t(), Bookmark { item: item("a"), chapter: "c1".into(), name: "1".into(), added_at: 0 }).unwrap();
        source.mark_chapters_unread(t(), "a".into(), vec!["c2".into()]).unwrap();
        source.set_custom_cover(t(), "a".into(), Some("https://example.com/a.jpg".into())).unwrap();
        source.set_app_options(AppOptions { columns: 4, uses_app_lock: true, ..source.app_options().unwrap() }).unwrap();
        let mode = |core: &Vendetta| core.reader_options(ReaderScope::Series { tracker: t(), id: "a".into() }).unwrap().mode;
        source.set_reader_mode(ReaderScope::Series { tracker: t(), id: "a".into() }, Some(ReaderMode::LongStrip)).unwrap();
        source.store.set_setting("source-server", Some("a password")).unwrap();
        let account = serde_json::from_value(json!({ "id": "me", "name": "Someone" })).unwrap();
        source.store.save_account("test", &account).unwrap();

        let file = source.create_backup().unwrap();
        let mut text = String::new();
        GzDecoder::new(file.as_slice()).read_to_string(&mut text).unwrap();
        assert!(!text.contains("password") && !text.contains("Someone"));
        let count = |core: &Vendetta| core.count_contents(&parse_backup(&file).unwrap()).unwrap();
        let contents = BackupCounts { series_count: 1, library_count: 1, read_chapter_count: 1, source_link_count: 2, bookmark_count: 1, category_count: 2, row_count: 3 };
        assert_eq!(count(&source), (contents, BackupCounts::default(), 0), "this device has everything already");

        let third_device = Fixture::new();
        let third = third_device.open();
        block_on(third.restore_backup(file.clone(), Some(vec![BackupPart::Library]))).unwrap();
        assert_eq!((third.library(t()).unwrap().len(), third.app_options().unwrap().columns), (1, AppOptions::default().columns), "settings weren't chosen");
        assert_eq!((mode(&third), mode(&source)), (ReaderMode::Automatic, ReaderMode::LongStrip));

        let target = target_device.open();
        let tables_before = target.store.export_tables().unwrap();
        assert_eq!(count(&target), (contents, BackupCounts { library_count: 0, ..contents }, 0), "the other device has nothing yet");
        assert_eq!(target.store.export_tables().unwrap(), tables_before, "describing a backup changes nothing");
        for _ in 0..2 {
            assert_eq!(block_on(target.restore_backup(file.clone(), None)).unwrap(), Vec::<String>::new());
            assert_eq!(target.store.export_tables().unwrap(), source.store.export_tables().unwrap(), "restoring twice changes nothing");
        }
        assert_eq!(target.trackers().unwrap().len(), 2);
        assert!(target.store.category_options("test", "First").unwrap().skips_checks);
        assert_eq!(target.source_links(t(), "a".into()).unwrap()[0].manga, "y", "the preferred source stays first");
        let options = target.app_options().unwrap();
        assert_eq!((options.columns, options.uses_app_lock), (4, false));
        assert!(target.library(t()).unwrap()[0].is_pending);
    }

    #[test]
    fn summary_counts_additions_and_skipped_series() {
        let (source_device, target_device, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let source = source_device.open();
        for id in ["a", "b", "c"] {
            source.set_tracking(t(), item(id), Some(tracking("5"))).unwrap();
        }
        source.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        source.record_reading(t(), item("b"), reading("c1", true), 60).unwrap();
        let file = source.create_backup().unwrap();

        let target = target_device.open();
        target.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        // A chapter that is unfinished here becomes finished, so it counts as an addition.
        target.record_reading(t(), item("a"), reading("c1", false), 60).unwrap();
        let count_additions = || {
            let (_, additions, skipped_count) = target.count_contents(&parse_backup(&file).unwrap()).unwrap();
            (additions, skipped_count)
        };
        assert_eq!(count_additions(), (BackupCounts { series_count: 2, read_chapter_count: 2, row_count: 2, ..Default::default() }, 0));
        let details = || target.describe_backup(file.clone()).unwrap().parts.into_iter().map(|p| p.detail).collect::<Vec<_>>();
        assert_eq!(details(), ["3 series\nAdds: 2 series.", "2 read chapters\nAdds: 2 read chapters.", t::backup::REPLACES_SETTINGS.get()], "it has no bookmarks and sources");

        target.store.save_account("test", &crate::Account { id: "1".into(), name: "R".into(), avatar: None }).unwrap();
        assert_eq!(count_additions(), (BackupCounts { read_chapter_count: 2, ..Default::default() }, 2), "the library of the signed-in tracker isn't restored");
        assert!(target.describe_backup(file.clone()).unwrap().note.starts_with("2 series stay out"));
        block_on(target.restore_backup(file, None)).unwrap();
        assert_eq!(target.library(t()).unwrap().len(), 1);
    }

    #[test]
    fn a_series_on_several_trackers_counts_once() {
        let (source_device, target_device) = (Fixture::new(), Fixture::new());
        let source = source_device.open();
        let on = |core: &Vendetta, tracker: &str, id: &str, title: &str| {
            let item = SeriesItem { id: id.into(), title: title.into(), ..Default::default() };
            core.store.save_edit(tracker, item, Some(tracking("5"))).unwrap();
        };
        for (tracker, id, title) in [("one", "1", "A"), ("one", "2", "Joined"), ("one", "3", "B"), ("two", "a", "a!"), ("two", "b", "Under another name")] {
            on(&source, tracker, id, title);
        }
        source.store.link_series(("one", &item("2")), ("two", &item("b"))).unwrap();
        for tracker in ["one", "two"] {
            source.add_category(tracker.into(), "Weekend".into()).unwrap();
        }
        let file = source.create_backup().unwrap();
        let target = target_device.open();
        on(&target, "one", "1", "A");
        let details = || target.describe_backup(file.clone()).unwrap();
        assert_eq!(details().parts[0].detail, "3 series in 2 libraries · 1 category\nAdds: 2 series · 1 category.");
        for (id, title) in [("2", "Joined"), ("3", "B")] {
            on(&target, "one", id, title);
        }
        target.add_category("one".into(), "Weekend".into()).unwrap();
        assert_eq!((details().parts[0].detail.as_str(), details().note.as_str()), ("3 series in 2 libraries · 1 category", ""), "nothing new to see, but the other tracker gets its part");
        assert_eq!(crate::store::count_series(&std::path::Path::new(&source_device.data()).join("vendetta.db")).unwrap(), (3, 2), "also for a library that isn't open");
    }

    #[test]
    fn only_chosen_parts_are_restored() {
        let (source_device, t) = (Fixture::new(), || "test".to_owned());
        let source = source_device.open();
        source.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        source.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        source.add_bookmark(t(), Bookmark { item: item("a"), chapter: "c1".into(), name: "1".into(), added_at: 0 }).unwrap();
        source.link_source(t(), "a".into(), SourceLink { backend: SourceBackend::Device, source: "1".into(), source_name: "S".into(), manga: "x".into(), title: "T".into(), cover: None, detail: None }).unwrap();
        source.set_app_options(AppOptions { columns: 4, ..source.app_options().unwrap() }).unwrap();
        let file = source.create_backup().unwrap();
        assert_eq!(source.describe_backup(file.clone()).unwrap().parts.into_iter().map(|p| p.part).collect::<Vec<_>>(), BackupPart::ALL);
        for (i, part) in BackupPart::ALL.into_iter().enumerate() {
            let target_device = Fixture::new();
            let target = target_device.open();
            block_on(target.restore_backup(file.clone(), Some(vec![part]))).unwrap();
            let tables = target.store.export_tables().unwrap();
            let restored = [
                !tables.library.is_empty(), !tables.readings.is_empty() && !tables.chapter_marks.is_empty(), !tables.bookmarks.is_empty(), !tables.links.is_empty(),
                target.app_options().unwrap().columns == 4,
            ];
            assert_eq!(restored, std::array::from_fn(|n| n == i), "{part:?}");
        }
        let mut backup = parse_backup(&file).unwrap();
        assert!(BackupPart::ALL.into_iter().all(|part| backup.clear(part)));
        assert_eq!(backup.tables, BackupTables { members: std::mem::take(&mut parse_backup(&file).unwrap().tables.members), ..Default::default() });
    }

    #[test]
    fn summary_warns_about_custom_code() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        block_on(core.install_tracker(t(), None)).unwrap();
        let home = || crate::PageRef { id: "home".into(), title: None, params: Default::default() };
        let warning = || core.describe_backup(core.create_backup().unwrap()).unwrap().note;
        assert_eq!(warning(), t::backup::ADDS_NOTHING.get());
        let code = r#"{ "id": "hi", "title": "Hi", "component": { "type": "notice", "text": "Hello" } }"#;
        for (tracker, name) in [(BUILT_IN.to_owned(), "Sources"), (t(), "Test, Sources")] {
            block_on(core.set_section_code(tracker, home(), None, code.into())).unwrap();
            assert!(warning().contains(&format!("for {name}.")), "{}", warning());
        }
    }

    #[test]
    fn restoring_keeps_newer_progress() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        core.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        core.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        let file = core.create_backup().unwrap();
        core.set_tracking(t(), item("a"), Some(tracking("9"))).unwrap();
        core.record_reading(t(), item("a"), ChapterProgress { page: 7, ..reading("c1", false) }, 60).unwrap();
        core.add_category(t(), "New".into()).unwrap();
        block_on(core.restore_backup(file, None)).unwrap();
        assert_eq!(core.library(t()).unwrap()[0].tracking.chapter.as_deref(), Some("9"));
        let history = core.series_history(t(), "a".into()).unwrap();
        assert!(history[0].page == 7 && history[0].is_finished);
        assert_eq!(core.categories(t()).unwrap().len(), 1);
    }

    #[test]
    fn invalid_files_are_rejected() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let pack = |text: &str| {
            let mut file = GzEncoder::new(vec![], Compression::default());
            file.write_all(text.as_bytes()).unwrap();
            file.finish().unwrap()
        };
        for file in [b"hello".to_vec(), pack("hello"), pack("{}"), pack(r#"{"format":"vendetta-backup","version":3}"#), pack(r#"{"format":"vendetta-backup","version":1}"#)] {
            assert!(core.describe_backup(file).is_err());
        }
    }

    /// Damage inside the packed content gets past the checksum if another program packed it again.
    #[test]
    fn damaged_files_crash_nothing_and_change_nothing() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.set_tracking("test".into(), item("a"), Some(tracking("5"))).unwrap();
        core.record_reading("test".into(), item("a"), reading("c5", true), 60).unwrap();
        let backup = core.create_backup().unwrap();
        let pack = |data: &[u8]| {
            let mut file = GzEncoder::new(vec![], Compression::fast());
            file.write_all(data).unwrap();
            file.finish().unwrap()
        };
        for file in [backup, crate::backup::other_apps::tests::mihon_file()] {
            for length in 0..file.len() {
                assert!(core.describe_backup(file[..length].to_vec()).is_err() && core.open_import(file[..length].to_vec()).is_err_and(|e| !e.to_string().is_empty()));
            }
            let mut content = vec![];
            GzDecoder::new(file.as_slice()).read_to_end(&mut content).unwrap();
            for i in 0..content.len() {
                for change in [1, 0x40, 0xff] {
                    content[i] ^= change;
                    let damaged = pack(&content);
                    let _ = core.describe_backup(damaged.clone());
                    if let Ok(import) = core.open_import(damaged) {
                        let _ = (import.summary(), import.series());
                    }
                    content[i] ^= change;
                }
            }
        }
        let library = core.library("test".into()).unwrap();
        assert_eq!((library.len(), library[0].tracking.chapter.as_deref()), (1, Some("5")));
    }

    #[test]
    fn impossible_times_are_limited() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for time in [i64::MIN, i64::MAX] {
            let history: Vec<_> = ["c1", "c2"].into_iter().map(|chapter| HistoryRow {
                tracker: t(), item: item("a"), reading: ChapterProgress { read_at: time, ..reading(chapter, true) }, seconds: time, first_read_at: time,
            }).collect();
            let readings: Vec<_> = [1, 2].into_iter().map(|id| ReadingRow {
                id, tracker: t(), series: "a".into(), chapter: Some(format!("d{id}")), name: "1".into(), page: 0, offset: 0.0, pages: 9, finished: true, continued: false,
                chapters: 1, seconds: time, started_at: time, ended_at: time,
            }).collect();
            let times: Vec<_> = ["a", "b"].into_iter().map(|id| LegacyReadingTimeRow { tracker: t(), series: id.into(), hour: time, seconds: time, chapters: 1 }).collect();
            let bookmark = Bookmark { item: item("a"), chapter: "c1".into(), name: "1".into(), added_at: time };
            let backup = json!({
                "format": "vendetta-backup", "version": 1, "made_at": time, "trackers": [], "repositories": [], "extension_repositories": [], "extensions": [], "settings": [],
                "history": history, "readings": readings, "times": times, "bookmarks": [BookmarkRow { tracker: t(), bookmark }],
                "unread": [UnreadRow { tracker: t(), series: "a".into(), chapter: "c3".into(), marked_at: time }],
            });
            let mut file = GzEncoder::new(vec![], Compression::default());
            file.write_all(backup.to_string().as_bytes()).unwrap();
            let file = file.finish().unwrap();
            let is_possible = |time: i64| (0..=LATEST_TIME).contains(&time);
            assert!(is_possible(core.describe_backup(file.clone()).unwrap().created_at));
            block_on(core.restore_backup(file, None)).unwrap();
            core.reading_statistics(t(), crate::library::statistics::StatisticsPeriod::All, 0, vec![]).unwrap();
            let tables = core.store.export_tables().unwrap();
            assert!(tables.readings.iter().all(|r| is_possible(r.started_at) && is_possible(r.ended_at)), "{:?}", tables.readings);
            assert!(tables.chapter_marks.iter().all(|m| is_possible(m.read_at)) && tables.bookmarks.iter().all(|b| is_possible(b.bookmark.added_at)));
        }
    }

    #[test]
    fn restoring_keeps_preferred_source_first() {
        let (source_device, target_device, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let link = |source: &str, manga: &str| SourceLink {
            backend: SourceBackend::Device, source: source.into(), source_name: source.into(), manga: manga.into(), title: "T".into(), cover: None, detail: None,
        };
        let source = source_device.open();
        source.link_source(t(), "a".into(), link("old-source", "m1")).unwrap();
        let file = source.create_backup().unwrap();

        let target = target_device.open();
        target.link_source(t(), "a".into(), link("preferred-source", "m2")).unwrap();
        block_on(target.restore_backup(file, None)).unwrap();
        let links = target.source_links(t(), "a".into()).unwrap();
        assert_eq!(links[0].source, "preferred-source", "restoring replaced the preferred source");
    }

    #[test]
    fn restoring_a_newer_backup_adds_new_readings() {
        let (source_device, target_device) = (Fixture::new(), Fixture::new());
        let (source, target) = (source_device.open(), target_device.open());
        let read_and_back_up = |page: u32, finished: bool, at: i64, seconds| {
            source.store.record_reading("test", &item("a"), &ChapterProgress { page, read_at: 1_700_000_000 + at, ..reading("c1", finished) }, seconds).unwrap();
            source.create_backup().unwrap()
        };
        let restore = |file: &Vec<u8>| assert!(block_on(target.restore_backup(file.clone(), None)).unwrap().is_empty());
        let assert_same_readings = || assert_eq!(target.store.export_tables().unwrap().readings, source.store.export_tables().unwrap().readings);
        // Two readings on the same evening and one on each of the next two days.
        let files = [read_and_back_up(3, false, 0, 120), read_and_back_up(5, false, 600, 240), read_and_back_up(6, false, 86_400, 60), read_and_back_up(8, true, 172_800, 60)];
        for file in &files {
            restore(file);
        }
        assert_same_readings();
        files.iter().for_each(restore);
        assert_same_readings();
    }

    #[test]
    fn reading_time_of_linked_series_is_added_up() {
        let member = |tracker: &str, id: &str| MemberRow { group: "7".into(), tracker: tracker.into(), item: item(id), is_former: false };
        let time = |tracker: &str, series: &str| LegacyReadingTimeRow { tracker: tracker.into(), series: series.into(), hour: 400_000, seconds: 600, chapters: 2 };
        let backup = BackupTables { members: vec![member("one", "a"), member("two", "x")], times: vec![time("one", "a"), time("two", "x")], ..Default::default() };
        let fixtures = [(); 4].map(|()| Fixture::new());
        let [core, other, partial, third] = fixtures.each_ref().map(|f| f.open());
        let totals = |core: &Vendetta| {
            let readings = core.store.export_tables().unwrap().readings;
            (readings.iter().map(|r| r.seconds).sum::<i64>(), readings.iter().map(|r| r.chapters).sum::<u32>())
        };
        for _ in 0..2 {
            core.store.import_tables(&backup, |_| true).unwrap();
            assert_eq!(totals(&core), (1200, 4));
            other.store.import_tables(&core.store.export_tables().unwrap(), |_| true).unwrap();
            assert_eq!(totals(&other), (1200, 4));
        }
        // On a device that already has the time of one of the trackers.
        partial.store.import_tables(&BackupTables { times: vec![time("one", "a")], ..Default::default() }, |_| true).unwrap();
        partial.store.import_tables(&backup, |_| true).unwrap();
        assert_eq!(totals(&partial), (1200, 4));
        // From a device that imported the same hours itself.
        third.store.import_tables(&backup, |_| true).unwrap();
        other.store.import_tables(&third.store.export_tables().unwrap(), |_| true).unwrap();
        assert_eq!(totals(&other), (1200, 4));
    }

    #[test]
    fn unmergeable_series_keeps_its_title() {
        let core = Fixture::new().open();
        core.store.link_series(("one", &item("a")), ("two", &item("x"))).unwrap();
        let member = |tracker: &str, id: &str| MemberRow { group: "7".into(), tracker: tracker.into(), item: item(id), is_former: false };
        core.store.import_tables(&BackupTables { members: vec![member("one", "b"), member("two", "x")], ..Default::default() }, |_| true).unwrap();
        assert_eq!(core.store.stored_item("one", "b").unwrap().unwrap().title, "Series b");
        assert_ne!(core.store.series_number("one", "b").unwrap(), core.store.series_number("two", "x").unwrap());
    }

    #[test]
    fn parts_that_are_not_chosen_change_nothing() {
        let (source_device, t) = (Fixture::new(), || "test".to_owned());
        let source = source_device.open();
        block_on(source.install_tracker(t(), None)).unwrap();
        source.set_tracking(t(), item("a"), Some(tracking("5"))).unwrap();
        source.store.link_series(("test", &item("a")), ("two", &item("x"))).unwrap();
        source.record_reading(t(), item("a"), reading("c1", true), 60).unwrap();
        source.set_app_options(AppOptions { columns: 4, ..source.app_options().unwrap() }).unwrap();
        let file = source.create_backup().unwrap();
        // The number of trackers and of linked series afterwards, on a device that knows some of the series already.
        let restore = |known: &[(&str, &str)], parts: Option<Vec<BackupPart>>| {
            let device = Fixture::new();
            let core = device.open();
            for (tracker, id) in known {
                core.add_bookmark((*tracker).into(), Bookmark { item: item(id), chapter: "c1".into(), name: "1".into(), added_at: 0 }).unwrap();
            }
            assert_eq!(block_on(core.restore_backup(file.clone(), parts)).unwrap(), Vec::<String>::new());
            let linked_series: HashSet<_> = core.store.all_linked_series().unwrap().into_iter().map(|(series, _)| series).collect();
            (core.trackers().unwrap().len() - 1, linked_series.len())
        };
        let both = [("test", "a"), ("two", "x")];
        assert_eq!(restore(&both, Some(vec![BackupPart::Settings])), (0, 0));
        assert_eq!(restore(&[], Some(vec![BackupPart::Settings])), (0, 0));
        assert_eq!(restore(&both, Some(vec![BackupPart::History])), (1, 0), "history needs its tracker, but no link");
        assert_eq!(restore(&both[1..], Some(vec![BackupPart::History])), (1, 1), "the history belongs to the known series");
        assert_eq!(restore(&both[..1], Some(vec![BackupPart::History])), (1, 0));
        assert_eq!(restore(&[], Some(vec![BackupPart::History])), (1, 1));
        assert_eq!(restore(&both, Some(vec![BackupPart::Library])), (1, 1));
        assert_eq!(restore(&both, Some(vec![BackupPart::Library, BackupPart::History, BackupPart::Settings])), (1, 1), "the backup has no other parts");
        assert_eq!(restore(&both, None), (1, 1));
    }

    #[test]
    fn replaced_settings_can_be_restored() {
        let (fixture, new_device) = (Fixture::new(), Fixture::new());
        let (core, new) = (fixture.open(), new_device.open());
        let file = new.create_backup().unwrap();
        block_on(new.restore_backup(file.clone(), None)).unwrap();
        assert!(new.local_backups().is_empty(), "there was nothing to replace");
        core.set_app_options(AppOptions { columns: 4, ..core.app_options().unwrap() }).unwrap();
        block_on(core.restore_backup(file, None)).unwrap();
        assert_ne!(core.app_options().unwrap().columns, 4);
        let way_back = core.local_backups().remove(0);
        block_on(core.restore_backup(core.read_local_backup(way_back.created_at).unwrap(), None)).unwrap();
        assert_eq!(core.app_options().unwrap().columns, 4);
    }
}
