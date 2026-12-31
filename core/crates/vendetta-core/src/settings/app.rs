//! The settings of the app, except for those of the reader.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::error::{CoreError, Result};
use crate::library::library_prompts::UpdatePolicy;
use crate::library::order::ShelfOrder;
use crate::log::{self, LogArea, LogOption};
use crate::model::FilterValue;
use crate::series::custom_links::CustomLink;
use crate::jobs::lock;
use crate::texts;
use crate::{AutoDownload, ChapterListOptions, LibraryPriority, LibrarySort, Vendetta};
use super::layers::{OLD_READER_KEY, SeriesKind};
use super::options::*;
use super::reader::*;

/// The prefix of the app's settings in the database.
pub(crate) const APP_PREFIX: &str = "app.";
/// Before version 0.2, all of them were stored as one JSON text under this key.
pub(crate) const OLD_APP_KEY: &str = "options";
/// The scope of settings that apply everywhere. Those with the scope `DEVICE` only apply to this device.
pub(crate) const GLOBAL_SCOPE: &str = "";
const DEVICE: &str = "device";
/// Settings that depend on the device: its screen, storage and connection, and who uses it.
const DEVICE_SETTINGS: [&str; 23] = [
    "columns", "columnsSideways", "locks", "lockDelay", "coversSwitcher", "showsTouches", "showsFrames", "vibrates", "downloadsOnMobile", "downloadsAhead", "pageLimit", "backupEvery", "backupsKept", "eink", "boldText",
    "textSize", "pageContrast", "fullRefresh", "logs", "logsUntil", "logServer", "sendsLog", "sendsLogUntil",
];

/// Settings of one tracker. Without a value, the one in `AppOptions` or the tracker's default applies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackerOptions {
    pub updates_tracker: Option<bool>,
    /// Without a value, this setting and the next one ask the user.
    pub adds_when_reading: Option<bool>,
    pub changes_status: Option<bool>,
    /// The category for newly added series.
    pub new_series: Option<NewSeriesPlacement>,
    pub fills_dates: Option<bool>,
    #[serde(rename = "linksNew")]
    pub links_new_series: Option<bool>,
    #[serde(rename = "bar")]
    pub tab_order: Option<TabOrder>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum NewSeriesPlacement {
    /// The user is asked each time.
    Ask,
    Category { name: String },
}

/// The tabs in the tab bar of a tracker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct TabOrder {
    /// The ids of the tabs, in order. New tabs are inserted at their default position.
    pub order: Vec<String>,
    /// Whether a tab is visible, if that differs from the default.
    #[serde(rename = "shown")]
    pub visibility: HashMap<String, bool>,
}

/// Filters of the library that the user saved under a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SavedLibraryFilter {
    pub name: String,
    pub filters: HashMap<String, FilterValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct AppOptions {
    // General
    /// A language in `texts/`, such as `uk`. `None` follows the device.
    pub language: Option<String>,
    #[serde(rename = "start")]
    pub start_tab: StartTab,
    #[serde(rename = "opensLinksInside")]
    pub opens_links_in_app: bool,
    pub vibrates: bool,
    /// Checks for a newer version when the app starts.
    #[serde(rename = "checksReleases")]
    pub checks_for_updates: bool,

    // Appearance
    /// `#rrggbb`. `None` uses the tracker's accent color.
    pub accent: Option<String>,
    pub black_background: bool,
    /// Uses Android's dynamic colors instead of the tracker's.
    #[serde(rename = "phoneColors")]
    pub uses_dynamic_colors: bool,
    /// The number of covers in a row. 0 depends on the width of the screen.
    pub columns: u32,
    /// The same in landscape orientation.
    #[serde(rename = "columnsSideways")]
    pub landscape_columns: u32,
    pub corners: CornerStyle,
    /// The id of one of `styles()`. `None` uses the tracker's style.
    pub style: Option<String>,
    pub titles_below_covers: bool,
    pub marks_tracked: bool,
    /// Which title of a series is shown, by its country of origin.
    pub titles_japanese: TitleLanguage,
    pub titles_korean: TitleLanguage,
    pub titles_chinese: TitleLanguage,
    pub dates: DateStyle,
    pub shows_genre_colors: bool,
    /// By tracker and name of the genre.
    pub genre_colors: HashMap<String, HashMap<String, String>>,
    /// By tracker. Series with these genres are hidden from lists, unless they are in the library.
    pub hidden_genres: HashMap<String, Vec<String>>,
    /// The kinds, words in titles and authors whose series don't show in the lists of any tracker, except for those in the library.
    pub hidden_kinds: Vec<SeriesKind>,
    pub hidden_words: Vec<String>,
    /// Hides series from search results if they are in the library.
    #[serde(rename = "hidesLibrary")]
    pub hides_library_in_search: bool,
    pub library_in_lists: LibraryInLists,
    /// For the screens of e-readers: black and white, without movement. Nothing as long as nobody was asked.
    #[serde(rename = "eink")]
    pub uses_eink: Option<bool>,
    /// This and the next ones only count there.
    pub bold_text: bool,
    /// Next to the size that the device has for all apps.
    pub text_size: f64,
    pub page_contrast: f64,
    /// The screen flashes black after so many pages. 0 is never.
    #[serde(rename = "fullRefresh")]
    pub full_refresh_pages: u32,

    // Library
    /// The shelf that the library opens with, see `start_value`, or `LAST_USED`. `None` shows all series.
    #[serde(rename = "libraryStatus")]
    pub library_start: Option<String>,
    pub library_sort: LibrarySort,
    #[serde(rename = "libraryReversed")]
    pub is_library_reversed: bool,
    #[serde(rename = "libraryFirst")]
    pub library_priority: LibraryPriority,
    /// By tracker and shelf, for shelves with a custom order.
    pub library_orders: HashMap<String, HashMap<String, ShelfOrder>>,
    /// By tracker, the shelves that the library leaves out.
    pub hidden_shelves: HashMap<String, Vec<String>>,
    /// Shows a row with recently read series at the top of the library.
    #[serde(rename = "continuesInLibrary")]
    pub shows_continue_reading: bool,
    /// Shows a grid of covers instead of a list.
    #[serde(rename = "libraryCovers")]
    pub shows_library_covers: bool,
    /// By tracker and id of the filter.
    pub library_filters: HashMap<String, HashMap<String, FilterValue>>,
    #[serde(alias = "showsUnread", deserialize_with = "unread_mark")]
    pub unread_mark: UnreadMark,
    /// Shows a progress bar at the lower edge of covers.
    pub shows_progress: bool,
    pub library_grouping: LibraryGrouping,
    /// The titles of collapsed groups in the library.
    #[serde(rename = "foldedGroups")]
    pub collapsed_groups: Vec<String>,
    /// By tracker. They are shown next to the categories.
    #[serde(rename = "libraryViews")]
    pub saved_library_filters: HashMap<String, Vec<SavedLibraryFilter>>,
    pub refreshes_library: bool,
    pub library_tap: LibraryTap,
    /// Shows one row per series and day.
    pub groups_history: bool,
    /// The hour at which a day ends. Reading before it counts for the previous day.
    #[serde(rename = "dayEnds")]
    pub day_end_hour: u32,
    /// After this many days without reading, a series offers its last read chapter again. 0 turns this off.
    #[serde(rename = "breakDays")]
    pub recap_after_days: u32,

    // Chapters
    /// Empty for the language of the device.
    pub chapter_language: String,
    #[serde(flatten)]
    pub chapter_list: ChapterListOptions,
    #[serde(rename = "showsMissing")]
    pub shows_missing_chapters: bool,
    pub shows_groups: bool,
    /// Titles can contain spoilers.
    pub chapter_titles: ChapterTitles,
    /// The actions of a swipe to the left and to the right.
    pub swipe_left: ChapterSwipe,
    pub swipe_right: ChapterSwipe,
    /// The names of preferred groups, in order. The first one that has released a chapter is used.
    pub group_order: Vec<String>,
    /// Shown with the links of every series.
    #[serde(rename = "ownLinks")]
    pub custom_links: Vec<CustomLink>,

    // Sources
    /// Links a source automatically when a chapter of an unlinked series is opened, if the match is certain.
    #[serde(rename = "linksSources")]
    pub links_sources_automatically: bool,
    #[serde(rename = "checksExtensions")]
    pub checks_extension_updates: bool,
    #[serde(rename = "updatesExtensions")]
    pub updates_extensions_automatically: bool,
    pub pinned_sources: Vec<String>,
    pub hidden_sources: Vec<String>,
    /// Searches only pinned sources by default.
    #[serde(rename = "searchesPinned")]
    pub searches_pinned_only: bool,
    /// Some networks block sites through their DNS server.
    #[serde(rename = "nameLookup")]
    pub dns_provider: DnsProvider,
    /// The codes of the languages whose sources are shown. Empty for English and the language of the device.
    pub source_languages: Vec<String>,

    /// Blurs covers of mature series, except on their own pages.
    pub blurs_mature: bool,
    /// Hides ratings until the user taps them on the page of a series.
    pub hides_ratings: bool,

    // Privacy
    #[serde(rename = "locks")]
    pub uses_app_lock: bool,
    /// The app locks after this many seconds in the background.
    pub lock_delay: u32,
    #[serde(rename = "coversSwitcher")]
    pub hides_in_app_switcher: bool,
    /// Shows a dot under each finger, for screen recordings.
    pub shows_touches: bool,
    /// Shows how many frames are drawn per second, and writes to the log when the app stalls.
    pub shows_frames: bool,
    /// Reading isn't recorded or sent to trackers.
    pub is_private: bool,
    /// The same, only for series that a tracker marks as mature.
    pub hides_mature_reading: bool,

    // Backups
    #[serde(rename = "backupEvery")]
    pub backup_interval: BackupInterval,
    /// The number of regular backups to keep.
    #[serde(rename = "backupsKept")]
    pub max_backup_count: u32,

    // Downloads
    /// When off, chapters are downloaded only on Wi-Fi.
    #[serde(rename = "downloadsOnMobile")]
    pub downloads_on_mobile_data: bool,
    /// Downloads wait until the device is charging.
    #[serde(rename = "downloadsCharging")]
    pub downloads_only_while_charging: bool,
    /// The limit for all downloads together. 0 is no limit.
    #[serde(rename = "downloadsLimit")]
    pub download_limit_gigabytes: u32,
    /// Applies to all series with the status Reading, unless a series has its own setting.
    #[serde(rename = "downloadsReady")]
    pub auto_download: AutoDownload,
    /// The number of chapters to download after the current one.
    #[serde(rename = "downloadsAhead")]
    pub download_ahead_count: u32,
    #[serde(alias = "removesReadDownloads", deserialize_with = "after_reading")]
    pub after_reading: AfterReading,
    /// Bookmarked chapters are never removed automatically.
    #[serde(rename = "keepsBookmarked")]
    pub keeps_bookmarked_downloads: bool,

    // Notifications
    #[serde(rename = "notifiesChapters")]
    pub notifies_new_chapters: bool,
    /// Leaves out series that already had unread chapters.
    #[serde(rename = "notifiesCaughtUp")]
    pub notifies_only_caught_up: bool,
    /// Of series that were completed.
    pub notifies_sequels: bool,
    #[serde(deserialize_with = "notification_names")]
    #[serde(rename = "namesNotifications")]
    pub notification_names: NotificationNames,
    #[serde(rename = "notifiesWhen")]
    pub notification_time: NotificationTime,
    /// The hours without notifications, by the reader's clock.
    #[serde(rename = "quietFrom")]
    pub quiet_from_hour: u32,
    #[serde(rename = "quietUntil")]
    pub quiet_until_hour: u32,
    /// When all of a day come as one.
    #[serde(rename = "digestAt")]
    pub digest_hour: u32,
    /// How many hours to wait until the app checks again while it is closed. 0 is as each system has it.
    #[serde(rename = "checksEvery")]
    pub check_interval_hours: u32,
    /// Leaves out series in the background while no new chapter is due, see due_checks.rs.
    pub checks_only_when_due: bool,
    /// Shows the number of series with new chapters on the app icon. iPhone only.
    pub shows_badge: bool,

    /// What is logged in more detail.
    #[serde(rename = "logs")]
    pub log_options: Vec<LogOption>,
    /// When they turn themselves off, in seconds since 1970.
    #[serde(rename = "logsUntil")]
    pub log_options_until: i64,
    /// The computer that the log is sent to while `sends_log` is on.
    pub log_server: String,
    pub sends_log: bool,
    /// When that turns itself off, in seconds since 1970.
    pub sends_log_until: i64,

    /// The limit for cached pages.
    #[serde(rename = "pageLimit")]
    pub page_cache_limit_bytes: u64,

    /// By tracker.
    pub trackers: HashMap<String, TrackerOptions>,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            language: None,
            start_tab: StartTab::First,
            opens_links_in_app: true,
            vibrates: true,
            checks_for_updates: true,
            accent: None,
            black_background: false,
            uses_dynamic_colors: false,
            columns: 0,
            landscape_columns: 0,
            corners: CornerStyle::Tracker,
            style: None,
            titles_below_covers: true,
            marks_tracked: true,
            titles_japanese: TitleLanguage::Site,
            titles_korean: TitleLanguage::Site,
            titles_chinese: TitleLanguage::Site,
            dates: DateStyle::Relative,
            shows_genre_colors: true,
            genre_colors: HashMap::new(),
            hidden_genres: HashMap::new(),
            hidden_kinds: vec![],
            hidden_words: vec![],
            hides_library_in_search: false,
            library_in_lists: LibraryInLists::Shown,
            uses_eink: None,
            bold_text: false,
            text_size: 1.0,
            page_contrast: 1.2,
            full_refresh_pages: 0,
            library_start: None,
            library_sort: LibrarySort::Updated,
            is_library_reversed: false,
            library_priority: LibraryPriority::Off,
            library_orders: HashMap::new(),
            hidden_shelves: HashMap::new(),
            shows_continue_reading: true,
            shows_library_covers: false,
            library_filters: HashMap::new(),
            unread_mark: UnreadMark::Number,
            shows_progress: false,
            library_grouping: LibraryGrouping::Off,
            collapsed_groups: vec![],
            saved_library_filters: HashMap::new(),
            refreshes_library: true,
            library_tap: LibraryTap::Page,
            groups_history: false,
            day_end_hour: 0,
            recap_after_days: 60,
            chapter_language: String::new(),
            chapter_list: ChapterListOptions::default(),
            shows_missing_chapters: true,
            shows_groups: true,
            chapter_titles: ChapterTitles::Shown,
            swipe_left: ChapterSwipe::Read,
            // Off, because on newer iPhones a swipe to the right anywhere on the screen goes back.
            swipe_right: ChapterSwipe::Off,
            group_order: vec![],
            custom_links: vec![],
            links_sources_automatically: true,
            checks_extension_updates: true,
            updates_extensions_automatically: false,
            pinned_sources: vec![],
            hidden_sources: vec![],
            searches_pinned_only: false,
            dns_provider: DnsProvider::System,
            source_languages: vec![],
            blurs_mature: false,
            hides_ratings: false,
            uses_app_lock: false,
            lock_delay: 0,
            hides_in_app_switcher: false,
            shows_touches: false,
            shows_frames: false,
            is_private: false,
            hides_mature_reading: false,
            backup_interval: BackupInterval::Week,
            max_backup_count: 5,
            downloads_on_mobile_data: false,
            downloads_only_while_charging: false,
            download_limit_gigabytes: 0,
            auto_download: AutoDownload::Off,
            download_ahead_count: 0,
            after_reading: AfterReading::Keep,
            keeps_bookmarked_downloads: true,
            notifies_new_chapters: false,
            notifies_only_caught_up: false,
            notifies_sequels: true,
            notification_names: NotificationNames::Always,
            notification_time: NotificationTime::Always,
            quiet_from_hour: 22,
            quiet_until_hour: 8,
            digest_hour: 18,
            check_interval_hours: 0,
            checks_only_when_due: false,
            shows_badge: false,
            log_options: vec![],
            log_options_until: 0,
            log_server: String::new(),
            sends_log: false,
            sends_log_until: 0,
            page_cache_limit_bytes: 500 << 20,
            trackers: HashMap::new(),
        }
    }
}

/// Who makes e-readers that run Android, and phones with such a screen among others.
const EINK_MAKERS: [&str; 7] = ["onyx", "boox", "boyue", "likebook", "bigme", "meebook", "pocketbook"];
const EINK_MODELS: [(&str, &[&str]); 1] = [("hisense", &["a5", "a7", "a9", "touch"])];

#[uniffi::export]
impl AppOptions {
    /// Whether to ask if this is the screen of an e-reader. It is asked once: any answer is kept.
    pub fn asks_about_eink(&self, maker: &str, model: &str) -> bool {
        let (maker, model) = (maker.to_lowercase(), model.to_lowercase());
        self.uses_eink.is_none() && (EINK_MAKERS.iter().any(|m| maker.contains(m) || model.contains(m))
            || EINK_MODELS.iter().any(|(m, models)| maker.contains(m) && model.split([' ', '-', '_']).any(|part| models.contains(&part))))
    }
}

impl AppOptions {
    pub(crate) fn is_eink(&self) -> bool {
        self.uses_eink == Some(true)
    }
    /// The language of titles for a country. `None` uses the tracker's choice.
    pub(crate) fn title_language(&self, country: Option<&str>) -> Option<TitleLanguage> {
        let chosen = match SeriesKind::from_country(country?)? {
            SeriesKind::Manga => self.titles_japanese,
            SeriesKind::Manhwa => self.titles_korean,
            SeriesKind::Manhua => self.titles_chinese,
            SeriesKind::Comic => return None,
        };
        Some(chosen).filter(|c| *c != TitleLanguage::Site)
    }
    pub(crate) fn for_tracker(&self, tracker: &str) -> TrackerOptions {
        self.trackers.get(tracker).cloned().unwrap_or_default()
    }
    /// Whether finishing a chapter updates the progress on the tracker.
    pub(crate) fn updates_tracker(&self, tracker: &str) -> bool {
        self.for_tracker(tracker).updates_tracker.unwrap_or(true)
    }
}

impl TrackerOptions {
    /// Whether reading a series adds it to the tracker's library.
    pub(crate) fn adds_when_reading(&self) -> UpdatePolicy {
        UpdatePolicy::from_setting(self.adds_when_reading)
    }
    /// Whether the status changes after the last chapter, when a paused series is continued, and when a completed one is reread.
    pub(crate) fn changes_status(&self) -> UpdatePolicy {
        UpdatePolicy::from_setting(self.changes_status)
    }
    /// Whether starting and finishing a series sets its dates, on trackers that have them.
    pub(crate) fn fills_dates(&self) -> bool {
        self.fills_dates.unwrap_or(true)
    }
    /// Whether series that are added on other trackers are added to this one too.
    pub(crate) fn links_new_series(&self) -> bool {
        self.links_new_series.unwrap_or(false)
    }
}

/// Deserializes stored settings. Missing settings and those with a value that this version doesn't know get their default.
pub(crate) fn deserialize_known<T: Default + serde::de::DeserializeOwned>(all: Map<String, Value>) -> T {
    serde_json::from_value(Value::Object(all.clone())).unwrap_or_else(|_| {
        let known = all.into_iter().filter(|(key, value)| serde_json::from_value::<T>(json!({ key: value })).is_ok()).collect();
        serde_json::from_value(Value::Object(known)).unwrap_or_default()
    })
}
pub(crate) fn to_json_map(options: &impl Serialize) -> Result<Map<String, Value>> {
    match serde_json::to_value(options).map_err(CoreError::internal)? {
        Value::Object(all) => Ok(all),
        _ => Err(CoreError::internal("options have names")),
    }
}

/// The old and new names of renamed settings.
const RENAMED_SETTINGS: [(&str, &str); 2] = [("showsUnread", "unreadMark"), ("removesReadDownloads", "afterReading")];

/// Returns `base` with `overrides` applied. Overrides with a name or value that this version doesn't know are ignored.
pub(crate) fn with_overrides<T: Clone + Serialize + serde::de::DeserializeOwned>(base: &T, overrides: Map<String, Value>) -> T {
    let Ok(mut all) = to_json_map(base) else { return base.clone() };
    for (key, value) in overrides {
        let key = RENAMED_SETTINGS.iter().find(|(old, _)| *old == key).map_or(key, |(_, new)| (*new).to_owned());
        if all.contains_key(&key) && serde_json::from_value::<T>(json!({ &key: value })).is_ok() {
            all.insert(key, value);
        }
    }
    serde_json::from_value(Value::Object(all)).unwrap_or_else(|_| base.clone())
}

/// The defaults, for when the core couldn't start.
#[uniffi::export]
pub fn default_app_options() -> AppOptions {
    AppOptions::default()
}

#[uniffi::export]
impl Vendetta {
    pub fn app_options(&self) -> Result<AppOptions> {
        let mut options: AppOptions = deserialize_known(self.app_settings()?);
        if !log::is_within_a_day(options.log_options_until) {
            (options.log_options, options.log_options_until) = (vec![], 0);
        }
        if !log::is_within_a_day(options.sends_log_until) {
            (options.sends_log, options.sends_log_until) = (false, 0);
        }
        Ok(options)
    }
    pub fn set_app_options(&self, options: AppOptions) -> Result<()> {
        let (known, defaults, new) = (self.app_settings()?, to_json_map(&AppOptions::default())?, to_json_map(&options)?);
        // Unchanged settings aren't stored, so that a new default reaches users who never changed them.
        let changed: Vec<_> = new.iter().filter(|(key, value)| known.get(*key).or(defaults.get(*key)) != Some(value))
            .map(|(key, value)| (if DEVICE_SETTINGS.contains(&key.as_str()) { DEVICE } else { GLOBAL_SCOPE }, key.as_str(), Some(value))).collect();
        self.store.update_settings(APP_PREFIX, &changed)?;
        for change in log::describe_settings::<AppOptions>(changed.iter().filter_map(|(_, key, value)| Some((new.get_key_value(*key)?.0, (*value)?)))) {
            self.platform.log_note(LogArea::Settings, format!("Changed {change}"));
        }
        log::set_recorded_options(&options.log_options, options.log_options_until);
        if changed.iter().any(|(_, key, _)| ["logServer", "sendsLog", "sendsLogUntil"].contains(key)) {
            log::set_target(&self.platform, &options, false);
        }
        self.apply_language(&options);
        // Some trackers answer in the language of the app, such as with other titles.
        if changed.iter().any(|(_, key, _)| *key == "language") {
            self.store.expire_cached_pages()?;
            lock(&self.library_fetched_at).clear();
            if self.demo { self.translate_demo()? }
        }
        Ok(())
    }
}

impl Vendetta {
    /// The stored settings, without those that still have their default.
    pub(crate) fn app_settings(&self) -> Result<Map<String, Value>> {
        let mut all = self.store.settings(GLOBAL_SCOPE, APP_PREFIX)?;
        all.extend(self.store.settings(DEVICE, APP_PREFIX)?);
        Ok(all)
    }
    /// Applies what the user chose for the log when a library is opened. What is over is deleted, so that it can't begin again if the clock was
    /// ahead and its time comes later.
    pub(crate) fn apply_log_options(&self, options: &AppOptions) -> Result<()> {
        let stored: AppOptions = deserialize_known(self.app_settings()?);
        let mut over = vec![];
        if stored.log_options_until != options.log_options_until {
            over.extend(["logs", "logsUntil"]);
        }
        if stored.sends_log_until != options.sends_log_until {
            over.extend(["sendsLog", "sendsLogUntil"]);
        }
        if !over.is_empty() {
            self.store.update_settings(APP_PREFIX, &over.into_iter().map(|key| (DEVICE, key, None)).collect::<Vec<_>>())?;
        }
        log::set_recorded_options(&options.log_options, options.log_options_until);
        // Opening the demo doesn't stop it.
        if !self.demo {
            log::set_target(&self.platform, options, true);
        }
        Ok(())
    }
    pub(crate) fn load_json<T: Default + serde::de::DeserializeOwned>(&self, key: &str) -> Result<T> {
        Ok(self.store.setting(key)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(crate) fn store_json(&self, key: &str, options: &impl Serialize) -> Result<()> {
        self.store.set_setting(key, Some(&serde_json::to_string(options).map_err(CoreError::internal)?))
    }
    /// Migrates the settings of versions before 0.2, which were stored as one text each. Does nothing the second time.
    pub(crate) fn migrate_settings(&self) -> Result<()> {
        if let Some(text) = self.store.setting(OLD_APP_KEY)? {
            self.set_app_options(deserialize_known(serde_json::from_str(&text).unwrap_or_default()))?;
            self.store.set_setting(OLD_APP_KEY, None)?;
        }
        if let Some(text) = self.store.setting(OLD_READER_KEY)? {
            self.import_old_reader_settings(&text)?;
            self.store.set_setting(OLD_READER_KEY, None)?;
        }
        self.migrate_reader_settings()
    }
    pub(crate) fn update_tracker_options(&self, tracker: &str, change: impl FnOnce(&mut TrackerOptions)) -> Result<()> {
        let mut options = self.app_options()?;
        change(options.trackers.entry(tracker.to_owned()).or_default());
        self.set_app_options(options)
    }
    pub(crate) fn apply_language(&self, options: &AppOptions) {
        texts::set_language(options.language.as_deref().unwrap_or(&self.locale));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_language_loads_pages_again() {
        let core = crate::tests::Fixture::new().open();
        core.store.cache_page("test", "page", "a").unwrap();
        let age = || core.store.cached_page("test", "page").unwrap().unwrap().1;
        let fetched = || core.library_fetched_at.lock().unwrap().len();
        core.library_fetched_at.lock().unwrap().insert("test".into(), 1);
        core.set_app_options(AppOptions { uses_app_lock: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!((age() < 60, fetched()), (true, 1));
        core.set_app_options(AppOptions { language: Some("uk".into()), ..core.app_options().unwrap() }).unwrap();
        assert_eq!((age() >= crate::store::PAGE_FRESH_SECONDS, fetched()), (true, 0));
    }

    #[test]
    fn one_unknown_value_doesnt_cost_the_others() {
        let deserialize = |text: &str| deserialize_known::<AppOptions>(serde_json::from_str(text).unwrap_or_default());
        let options = deserialize(r#"{"start":"moon","locks":true,"backupsKept":3}"#);
        assert_eq!(options, AppOptions { uses_app_lock: true, max_backup_count: 3, ..AppOptions::default() });
        assert_eq!(deserialize("not json"), AppOptions::default());
    }
}
