//! Vendetta's shared core. `Vendetta` is the whole surface the native apps use.

mod all_sources;
mod awaited;
mod backup;
mod browse;
mod comments;
mod dates;
mod demo;
mod downloads;
mod error;
mod failures;
mod jobs;
mod library;
mod deep_links;
mod device_state;
mod log;
mod model;
mod net;
mod reader;
mod releases;
mod series;
mod settings;
mod sources;
mod store;
#[cfg(test)]
mod tests;
mod texts;
mod trackers;
mod work_loop;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use backup::BackupSummary;
pub use backup::account_import::{AccountImportState, AccountImporterInfo, ImportLink, ImportProgress, SignInField, SignInFieldKind, account_importers};
pub use backup::parts::{BackupPart, BackupPartSummary};
pub use backup::changed_series::ChangedSeries;
pub use backup::import::{ImportComparison, ImportFile, ImportMatch, ImportPick, ImportReport, ImportRow, ImportSummary};
pub use backup::import::ImportEffect;
pub use backup::local_backups::LocalBackup;
pub use backup::mihon_export::MihonExport;
pub use backup::set_aside::SetAsideLibrary;
pub use backup::webdav::{BackupServer, BackupServerInput, ServerBackup};
pub use browse::page_layout::{EditableSection, SearchLayout, SectionSuggestion, SectionSource};
pub use browse::filters::{ActiveFilter, FilterOptionState};
pub use browse::search_history::{SavedSearch, SearchHistory};
pub use browse::{CachedPage, CachedSection, CachedSeries};
pub use comments::{CommentTarget, CommentsProvider, chapter_comments_page};
pub use downloads::overview::{CurrentDownload, Download, DownloadOverview, DownloadProgress, DownloadedSeries};
pub use downloads::{DownloadBatch, DownloadState, RemovableDownloads};
pub use error::{CoreError, FailedSource, Result, SourceFault};
pub use deep_links::DeepLink;
pub use failures::{ErrorDetails, RecoveryAction, RecoveryTarget, describe_error, parse_source_error};
pub use library::details::{Priority, TrackingField, TrackingDetails};
pub use jobs::{DeviceConditions, WorkResult};
pub use library::last_activity::ImportedProgress;
pub use library::agenda::{AgendaDay, AgendaRow};
pub use library::history::{HistoryEntry, HistoryPeriod, ChapterProgress, ReadingTotals};
pub use library::activity::{BackgroundCheck, RefusedChange, SilentSeries, SyncActivity, TrackerActivity};
pub use library::new_chapters::{ChapterNews, NewChapters, NewsDigest};
pub use library::order::ShelfOrder;
pub use library::recent_changes::RecentChange;
pub use library::organization::{Bookmark, GroupChoice, GroupRule, GroupSetting, CategoryRule, SeriesCategory};
pub use library::shelf_list::ShelfSetting;
pub use library::tidying::{LikelyDuplicate, TidyingGroup, TidyingSuggestions};
pub use library::undo::{TrackingChange, Undo};
pub use library::unrefreshed::RefreshProblem;
pub use library::filters::{Breakdown, BreakdownCount, LibraryStatistics};
pub use library::view::*;
pub use library::widgets::{AppShortcut, AppShortcutKind, WidgetContent, WidgetKind, WidgetSeries};
pub use library::{LibraryEntry, Tracking, TrackingStatus};
pub use log::{
    FrameReport, LogArea, LogContent, LogEntry, LogFilter, LogLevel, LogOption, LogServerStatus, LogSharing, RequestRecord, clear_log, export_log, is_recording, issue_url, log_crash, log_request, log_revision, log_server_status, read_log, report_frames, set_app_in_foreground,
    short_log, start_log, system_log_text, write_log, write_log_detail,
};
pub use model::*;
pub use net::{HttpRequest, HttpResponse, Platform, is_local_network_host};
pub use reader::chapter_crop::{ChapterCrop, CropMargins};
pub use reader::chapter_transitions::{ChapterTransition, ChapterTransitionStyle, chapter_start_text, has_group_changed};
pub use reader::crop_windows::PageCropPurpose;
pub use reader::cropping::{CropRect, CropPage, CropPiece, CropPlan, CropSheet};
pub use reader::favorites::{FavoritePage, FavoriteSeries, find_favorite_page, favorite_crop_center};
pub use reader::inputs::{InputAction, ReaderInput, ReaderKey, ReaderState, TapZoneGrid};
pub use reader::spreads::{PageZoom, ScrollPosition, SpreadViewport, PageRegion, SpreadPage, SpreadLayout, PageMetrics, PlacedPage, WidePageChoice, WidePageOption, FoldLayout};
pub use reader::frames::{ReaderFrame, ScreenHinge, ScreenInsets, ScreenRect};
pub use reader::status_line::StatusLineInfo;
pub use reader::page_marks::{PageMark, PageMarks};
pub use reader::page_rebuilder::{PagePlan, PageRebuilder};
pub use reader::rebuilt_pages::PagePiece;
pub use reader::page_retries::{PageLoadStage, PageRetryPlan, PageRetryTracker};
pub use reader::notices::{ReaderNotice, queue_notice};
pub use reader::open_chapters::{OpenChapter, ReaderPart, ReaderTransition, ReturnPosition, source_order};
pub use reader::opening::{OfflineChapter, OpenedChapter, PageImage};
pub use reader::page_edges::{GrayscaleImage, PixelRect, RowRange, is_double_spread};
pub use reader::panels::PagePanel;
pub use reader::page_analysis::{PageGap, ColorLevels, PageAnalysis, PageProcessing, analyze_page};
pub use reader::long_strips::{LongStripTap, LongStripTransition, LongStripItem, snap_to_transition, long_strip_scroll_distance};
pub use reader::erased_copies::{EraseLayout, FilledArea, PartThumbnail, erased_copy_file_name, erased_copy_name, part_thumbnail};
pub use reader::erasing::{ErasedPage, PartialMatch, PageEraser};
pub use reader::session::*;
pub use reader::inpainting::{Inpainter, InpaintingModel, inpainting_window};
pub use releases::{AppRelease, ReleaseNote, discord_url};
pub use series::chapters::{CachedChapters, Chapter, NamedChapter, ReleaseGroup, Upload};
pub use series::chapter_filters::*;
pub use series::chapter_actions::{ChapterActions, ChapterPicks, ChapterPicksState, ReadUpToOption, chapter_actions};
pub use series::chapter_list::*;
pub use series::custom_covers::SeriesCover;
pub use series::form::series_preview;
pub use series::options::{NotificationChoice, NotificationRule};
pub use series::options::{AutoDownload, SeriesOptions};
pub use series::resume::{ReadingContinuation, InterruptedChapter};
pub use settings::buttons::ReaderButton;
pub use settings::colors::NamedColor;
pub use settings::licenses::License;
pub use settings::app::{AppOptions, SavedLibraryFilter};
pub use settings::form::*;
pub use settings::menu::{SettingsSearchResult, SettingsScreen};
pub use settings::options::*;
pub use settings::pages::{SettingChangeEffect, SettingRequirement, SettingsPage, setting_requirement};
pub use settings::illustrations::{ArrowDirection, IllustrationShape, Illustration, IllustrationColor};
pub use settings::layers::{ReaderScope, SeriesKind};
pub use settings::reader::ReaderOptions;
pub use settings::styles::*;
pub use settings::tabs::{TabBarItem, TabContent};
pub use settings::themes::ThemePart;
pub use sources::extensions::ExtensionRuntime;
pub use sources::search::{SourceSearchStatus, SearchedSeries, SourceSummary};
pub use sources::local_files::{AddFilesReport, LocalFile, LocalFileSeries, PickedFile};
pub use sources::chapter_matching::{ChapterChoice, ChapterMatch, SourceChapter};
pub use sources::problems::SourceProblem;
pub use sources::servers::{ServerInput, ServerForm, ServerKind, SourceServer};
pub use sources::migration::{MigratableSeries, SourceMatch, SeriesMigration, LinkedSource};
pub use sources::*;
pub use trackers::links::LinkedSeries;
pub use trackers::differences::{TrackerChange, TrackerDifference};
pub use trackers::manifest::*;
pub use trackers::linked_trackers::{GoneSeries, OtherTracker};
pub use trackers::repositories::Repository;
pub use work_loop::{RoundEnd, WorkLoop};

use log::LoggingPlatform;
use store::Store;
use texts::t;
use trackers::auth::RefreshLock;

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, uniffi::Record)]
pub struct Config {
    /// Kept across app updates.
    pub data_dir: String,
    /// Folder with a repository `index.json` that ships inside the app, if any.
    pub bundled_repository: Option<String>,
    /// BCP 47, such as `en-US`.
    pub locale: String,
    /// Everything is made up then, and nothing is ever sent. It needs a `data_dir` of its own.
    #[uniffi(default = false)]
    pub demo: bool,
}

#[derive(uniffi::Object)]
pub struct Vendetta {
    platform: Arc<dyn Platform>,
    store: Arc<Store>,
    trackers_dir: PathBuf,
    extensions_dir: PathBuf,
    files_dir: PathBuf,
    backups_dir: PathBuf,
    /// Held while a backup is written, as all of them use the same temporary file and look for a free time.
    backup_lock: std::sync::Mutex<()>,
    downloads_dir: PathBuf,
    /// Covers and pages that the reader kept.
    covers_dir: PathBuf,
    job_state: jobs::JobState,
    runtime: Option<Arc<dyn ExtensionRuntime>>,
    bundled: Option<PathBuf>,
    locale: String,
    demo: bool,
    /// Whether the device has a screen that folds.
    can_fold: std::sync::atomic::AtomicBool,
    /// Read and checked once, by tracker.
    manifests: std::sync::Mutex<HashMap<String, Manifest>>,
    running: trackers::RunningPlugins,
    /// One for each tracker's login.
    refresh_locks: std::sync::Mutex<HashMap<String, RefreshLock>>,
    sync_lock: async_lock::Mutex<()>,
    /// Asking sources can take minutes, which other trackers don't wait for.
    updating: async_lock::Mutex<()>,
    /// When each library was last downloaded, by tracker.
    library_fetched_at: std::sync::Mutex<HashMap<String, i64>>,
    library_order: std::sync::Mutex<library::view::StableLibraryOrder>,
    server_connections: Arc<sources::servers::ServerConnections>,
    /// Looking up what is new on one tracker on the others.
    linking: async_lock::Mutex<()>,
    /// Held while the library of an account is loaded for an import, because a canceled import can still be waiting for an answer when the next one starts.
    account_import_lock: async_lock::Mutex<()>,
    /// The prompts that the user declined since the start, by tracker and series.
    declined_prompts: std::sync::Mutex<std::collections::HashSet<(String, String, library::library_prompts::LibraryPrompt)>>,
    /// Chapters far ahead of the progress that wasn't saved, by tracker and series.
    held_jumps: std::sync::Mutex<HashMap<(String, String), library::library_prompts::HeldJump>>,
    /// The reasons why edits couldn't be sent, by tracker and series.
    edit_failures: std::sync::Mutex<HashMap<(String, String), String>>,
    /// Why the last automatic backup failed.
    automatic_backup_failure: std::sync::Mutex<Option<backup::failed_backups::StoredBackupFailure>>,
    /// So that a backup isn't copied to the server twice.
    server_copy_lock: async_lock::Mutex<()>,
    /// How often the password of the backups changed since the start.
    backup_password_changes: std::sync::atomic::AtomicU32,
    /// For the code of sections, which can ask for more while it runs.
    me: std::sync::OnceLock<std::sync::Weak<Self>>,
}

/// Opens the library and logs how that went.
fn open_store(path: &std::path::Path) -> Result<Store> {
    let started_at = std::time::Instant::now();
    let size = fs::metadata(path).map(|f| f.len());
    // SQLite takes an empty file for a new database. With backups next to it, it was a library, and nobody may notice that it is gone.
    let is_emptied = matches!(size, Ok(0)) && path.parent().is_some_and(|folder| backup::local_backups::has_copies(folder));
    let store = if is_emptied { Err(CoreError::internal("The file of the library is empty")) } else { Store::open(path) };
    let store = store.map_err(|e| {
        write_log(LogLevel::Problem, LogArea::Library, format!("The library couldn't be opened: {}", e.log_text()));
        // SQLite only has English words for these.
        match &e {
            CoreError::Internal { reason } if is_emptied || reason.contains("file is not a database") || reason.contains("malformed") => CoreError::internal(t::errors::THE_LIBRARY_IS_DAMAGED.get()),
            CoreError::Internal { reason } if reason.contains("database is locked") => CoreError::internal(t::errors::THE_LIBRARY_IS_IN_USE.get()),
            _ => e,
        }
    })?;
    write_log(LogLevel::Normal, LogArea::Library, format!("Opened the library with {} KB in {} ms", size.unwrap_or_default() / 1000, started_at.elapsed().as_millis()));
    Ok(store)
}

#[uniffi::export]
impl Vendetta {
    /// Without a `runtime`, reading sources need a server.
    #[uniffi::constructor]
    pub fn new(platform: Arc<dyn Platform>, config: Config, runtime: Option<Arc<dyn ExtensionRuntime>>) -> Result<Arc<Self>> {
        // Until the library says which language it is, and when it can't.
        texts::set_language(&config.locale);
        let data = PathBuf::from(config.data_dir);
        let trackers_dir = data.join("trackers");
        fs::create_dir_all(&trackers_dir)?;
        let platform: Arc<dyn Platform> = Arc::new(LoggingPlatform(if config.demo { Arc::new(demo::DemoPlatform::new(platform)) } else { platform }));
        backup::set_aside::finish_replacing(&data);
        let store = open_store(&data.join("vendetta.db"))?;
        let bundled = config.bundled_repository.map(PathBuf::from).filter(|p| p.join("index.json").exists());
        let core = Self { bundled, demo: config.demo, ..Self::with_store(platform, &data, store, config.locale, runtime.filter(|_| !config.demo)) };
        core.hide_private_values()?;
        core.migrate_settings()?;
        if let Err(e) = core.match_device_state() {
            core.platform.log_problem(LogArea::Library, format!("It couldn't be checked whose logins these are: {}", e.log_text()));
        }
        let options = core.app_options()?;
        core.apply_log_options(&options)?;
        core.apply_language(&options);
        if let Err(e) = core.update_bundled() {
            core.platform.log_problem(LogArea::Trackers, format!("The trackers of the app couldn't be updated: {}", e.log_text()));
        }
        if core.demo {
            core.open_demo()?;
        }
        let core = Arc::new(core);
        let _ = core.me.set(Arc::downgrade(&core));
        Ok(core)
    }

    pub fn app_version(&self) -> String {
        app_version().to_string()
    }
}

impl Vendetta {
    /// A core for a library that is already open. Without the setup of `new`, which can change files that all libraries share.
    pub(crate) fn with_store(platform: Arc<dyn Platform>, data: &Path, store: Store, locale: String, runtime: Option<Arc<dyn ExtensionRuntime>>) -> Self {
        Self {
            platform,
            store: Arc::new(store),
            trackers_dir: data.join("trackers"),
            extensions_dir: data.join("extensions"),
            files_dir: data.join("files"),
            backups_dir: data.join("backups"),
            backup_lock: Default::default(),
            downloads_dir: data.join("downloads"),
            covers_dir: data.join("covers"),
            job_state: Default::default(),
            runtime,
            bundled: None,
            locale,
            demo: false,
            can_fold: Default::default(),
            manifests: Default::default(),
            running: Default::default(),
            refresh_locks: Default::default(),
            sync_lock: async_lock::Mutex::default(),
            updating: async_lock::Mutex::default(),
            library_fetched_at: Default::default(),
            library_order: Default::default(),
            server_connections: Default::default(),
            linking: async_lock::Mutex::new(()),
            account_import_lock: Default::default(),
            declined_prompts: Default::default(),
            held_jumps: Default::default(),
            edit_failures: Default::default(),
            automatic_backup_failure: Default::default(),
            server_copy_lock: Default::default(),
            backup_password_changes: Default::default(),
            me: Default::default(),
        }
    }

    /// Keeps the names of the user's accounts and the addresses of their servers out of the log.
    fn hide_private_values(&self) -> Result<()> {
        for tracker in self.store.trackers()? {
            if let Some(account) = self.store.account(&tracker.id)? {
                log::hide_name(&account.name);
            }
        }
        self.saved_servers()?.iter().for_each(sources::servers::hide_from_log);
        self.hide_backup_server()?;
        Ok(())
    }
}
