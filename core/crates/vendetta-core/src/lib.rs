//! Vendetta's shared core. `Vendetta` is the whole surface the native apps use.

mod all_sources;
mod backup;
mod browse;
mod comments;
mod dates;
mod demo;
mod downloads;
mod error;
mod library;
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

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

pub use backup::BackupSummary;
pub use backup::import::{ImportFile, ImportMatch, ImportPick, ImportReport, ImportRow, ImportSummary};
pub use backup::kept::KeptBackup;
pub use browse::arranging::{PagePart, SearchLayout, SectionOffer, SectionSource};
pub use browse::filters::{ChosenFilter, FilterMark};
pub use browse::searches::{SavedSearch, Searches};
pub use browse::{CachedPage, CachedSection, CachedSeries};
pub use comments::{CommentPlace, CommentsProvider, chapter_comments};
pub use downloads::{Download, DownloadBatch, DownloadState};
pub use error::{CoreError, Result};
pub use library::history::{HistoryEntry, HistoryPeriod, Reading, ReadingTotals};
pub use library::news::NewChapters;
pub use library::shelf::{Bookmark, GroupChoice, GroupRule, GroupStanding, CategoryRule, SeriesCategory};
pub use library::undo::{TrackingChange, Undo};
pub use library::filters::{Breakdown, BreakdownCount, LibraryStatistics};
pub use library::view::*;
pub use library::{LibraryEntry, Tracking, TrackingStatus};
pub use model::*;
pub use net::{HttpRequest, HttpResponse, Platform};
pub use reader::leaves::{LeafPart, LeafPiece, PageShape};
pub use reader::opening::OpenedChapter;
pub use reader::page_lines::{PageCopy, PageFrame, PageRows};
pub use releases::{AppRelease, ReleaseNote, discord_address};
pub use series::chapters::{CachedChapters, Chapter, ReleaseGroup, Upload};
pub use series::chapter_list::*;
pub use series::covers::SeriesCover;
pub use series::form::series_preview;
pub use series::options::{KeepReady, SeriesOptions};
pub use series::resume::Continuation;
pub use settings::buttons::ReaderButton;
pub use settings::colors::NamedColor;
pub use settings::licences::Licence;
pub use settings::app::{AppOptions, LibraryFilterView};
pub use settings::form::*;
pub use settings::menu::{SettingsHit, SettingsScreen};
pub use settings::options::*;
pub use settings::pages::{SettingEffect, SettingsPage};
pub use settings::pictures::{Heading, Mark, Picture, Tone};
pub use settings::reader::ReaderOptions;
pub use settings::styles::*;
pub use settings::tabs::{BarTab, TabContent};
pub use settings::themes::ThemePart;
pub use sources::extensions::ExtensionRuntime;
pub use sources::files::{OwnFile, OwnFiles, PickedFile};
pub use sources::matching::{ChapterChoice, ChapterMatch, SourceChapter};
pub use sources::problems::SourceProblem;
pub use sources::moving::{MovableSeries, SourceMatch, SourceMove, SourceUse};
pub use sources::*;
pub use trackers::addresses::LinkedSeries;
pub use trackers::manifest::*;
pub use trackers::other_trackers::OtherTracker;
pub use trackers::repositories::Repository;

use store::Store;
use texts::t;
use trackers::auth::Turn;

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
    downloads_dir: PathBuf,
    covers_dir: PathBuf,
    downloader: downloads::Downloader,
    runtime: Option<Arc<dyn ExtensionRuntime>>,
    bundled: Option<PathBuf>,
    locale: String,
    demo: bool,
    running: trackers::Running,
    /// One for each tracker's login.
    turns: std::sync::Mutex<HashMap<String, Turn>>,
    syncing: async_lock::Mutex<()>,
    /// Asking sources can take minutes, which other trackers don't wait for.
    updating: async_lock::Mutex<()>,
    /// For the code of sections, which can ask for more while it runs.
    me: std::sync::OnceLock<std::sync::Weak<Self>>,
}

#[uniffi::export]
impl Vendetta {
    /// Without a `runtime`, reading sources need a server.
    #[uniffi::constructor]
    pub fn new(platform: Arc<dyn Platform>, config: Config, runtime: Option<Arc<dyn ExtensionRuntime>>) -> Result<Arc<Self>> {
        let data = PathBuf::from(config.data_dir);
        let trackers_dir = data.join("trackers");
        fs::create_dir_all(&trackers_dir)?;
        let core = Self {
            platform: if config.demo { Arc::new(demo::DemoPlatform::new(platform)) } else { platform },
            store: Arc::new(Store::open(&data.join("vendetta.db"))?),
            trackers_dir,
            extensions_dir: data.join("extensions"),
            files_dir: data.join("files"),
            backups_dir: data.join("backups"),
            downloads_dir: data.join("downloads"),
            covers_dir: data.join("covers"),
            downloader: Default::default(),
            runtime: runtime.filter(|_| !config.demo),
            bundled: config.bundled_repository.map(PathBuf::from).filter(|p| p.join("index.json").exists()),
            locale: config.locale,
            demo: config.demo,
            running: Default::default(),
            turns: Default::default(),
            syncing: async_lock::Mutex::default(),
            updating: async_lock::Mutex::default(),
            me: Default::default(),
        };
        core.speak(&core.app_options()?);
        if let Err(e) = core.update_bundled() {
            core.platform.log(format!("couldn't update bundled trackers: {e}"));
        }
        if core.demo {
            core.fill_demo()?;
        }
        let core = Arc::new(core);
        let _ = core.me.set(Arc::downgrade(&core));
        Ok(core)
    }

    pub fn app_version(&self) -> String {
        app_version().to_string()
    }
}
