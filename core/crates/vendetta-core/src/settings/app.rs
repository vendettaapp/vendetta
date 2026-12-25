//! Settings of the app itself.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{CoreError, Result};
use crate::model::FilterValue;
use crate::texts;
use crate::{LibrarySort, TrackingStatus, Vendetta};
use super::options::*;
use super::reader::*;

pub(crate) const APP: &str = "options";

/// What the reader chose for one tracker only. Whatever is missing is as `AppOptions` or the tracker has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackerOptions {
    pub updates_tracker: Option<bool>,
    pub adds_when_reading: Option<bool>,
    pub bar: Option<TabOrder>,
}

/// Which tabs a bar has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct TabOrder {
    /// The ids of the tabs, in order. New ones go where they usually are.
    pub order: Vec<String>,
    /// Which of them show, where that isn't as usual.
    pub shown: HashMap<String, bool>,
}

/// What the library shows under a name of the reader's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct LibraryFilterView {
    pub name: String,
    pub filters: HashMap<String, FilterValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct AppOptions {
    // General
    /// One of `texts/`, such as `uk`. Nothing goes by the device.
    pub language: Option<String>,
    pub start: StartTab,
    pub opens_links_inside: bool,
    pub vibrates: bool,
    /// Looks for a newer version of the app when it starts.
    pub checks_releases: bool,

    // Appearance
    /// `#rrggbb`. Nothing keeps the tracker's own.
    pub accent: Option<String>,
    pub black_background: bool,
    /// How many covers stand next to each other. 0 goes by the screen.
    pub columns: u32,
    /// The same while the phone lies on its side.
    pub columns_sideways: u32,
    pub corners: Corners,
    /// One of `styles()`. Nothing goes by the tracker.
    pub style: Option<String>,
    pub titles_below_covers: bool,
    pub marks_tracked: bool,
    pub dates: DateStyle,
    pub shows_genre_colors: bool,
    /// By tracker, and then by the genre's name.
    pub genre_colors: HashMap<String, HashMap<String, String>>,
    /// By tracker. Series with them don't show in lists, except for those in the library.
    pub hidden_genres: HashMap<String, Vec<String>>,
    /// Search leaves out what is in the library.
    pub hides_library: bool,

    // Library
    /// What it opens on. Nothing shows all.
    pub library_status: Option<TrackingStatus>,
    pub library_sort: LibrarySort,
    pub library_reversed: bool,
    /// Covers instead of rows.
    pub library_covers: bool,
    /// By tracker, and then by the filter.
    pub library_filters: HashMap<String, HashMap<String, FilterValue>>,
    #[serde(alias = "showsUnread", deserialize_with = "unread_mark")]
    pub unread_mark: UnreadMark,
    /// A line at the lower edge of covers.
    pub shows_progress: bool,
    pub library_grouping: LibraryGrouping,
    /// By tracker: filters that stand next to the categories under a name.
    pub library_views: HashMap<String, Vec<LibraryFilterView>>,
    pub refreshes_library: bool,
    /// One row for each series.
    pub groups_history: bool,

    // Chapters
    /// Empty for the device's.
    pub chapter_language: String,
    pub oldest_first: bool,
    pub shows_missing: bool,
    pub shows_groups: bool,
    /// They can give away what happens.
    pub chapter_titles: ChapterTitles,

    // Sources
    pub checks_extensions: bool,
    pub updates_extensions: bool,
    pub pinned_sources: Vec<String>,
    pub hidden_sources: Vec<String>,
    /// Codes of the languages to show sources in. Empty for English and the device's.
    pub source_languages: Vec<String>,

    /// Covers of mature series, except on their own pages.
    pub blurs_mature: bool,

    // Privacy
    pub locks: bool,
    /// Seconds away from the app before it locks.
    pub lock_delay: u32,
    pub covers_switcher: bool,
    /// Nothing that is read is remembered or told to a tracker.
    pub is_private: bool,
    /// The same, only for series that trackers call mature.
    pub hides_mature_reading: bool,

    // Backups
    pub backup_every: BackupEvery,
    /// How many the app's own folder has at most.
    pub backups_kept: u32,

    // Downloads
    /// Otherwise only on Wi-Fi.
    pub downloads_on_mobile: bool,
    /// How many chapters to fetch after the one being read.
    pub downloads_ahead: u32,
    #[serde(alias = "removesReadDownloads", deserialize_with = "after_reading")]
    pub after_reading: AfterReading,
    /// Whatever happens to the others.
    pub keeps_bookmarked: bool,

    // Notifications
    pub notifies_chapters: bool,
    /// Not about series that already had something left to read.
    pub notifies_caught_up: bool,
    pub names_notifications: bool,

    /// For kept pages, in bytes.
    pub page_limit: u64,

    /// What is only for one tracker.
    pub trackers: HashMap<String, TrackerOptions>,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            language: None,
            start: StartTab::First,
            opens_links_inside: true,
            vibrates: true,
            checks_releases: true,
            accent: None,
            black_background: false,
            columns: 0,
            columns_sideways: 0,
            corners: Corners::Tracker,
            style: None,
            titles_below_covers: true,
            marks_tracked: true,
            dates: DateStyle::Relative,
            shows_genre_colors: true,
            genre_colors: HashMap::new(),
            hidden_genres: HashMap::new(),
            hides_library: false,
            library_status: None,
            library_sort: LibrarySort::Updated,
            library_reversed: false,
            library_covers: false,
            library_filters: HashMap::new(),
            unread_mark: UnreadMark::Number,
            shows_progress: false,
            library_grouping: LibraryGrouping::Off,
            library_views: HashMap::new(),
            refreshes_library: true,
            groups_history: false,
            chapter_language: String::new(),
            oldest_first: false,
            shows_missing: true,
            shows_groups: true,
            chapter_titles: ChapterTitles::Shown,
            checks_extensions: true,
            updates_extensions: false,
            pinned_sources: vec![],
            hidden_sources: vec![],
            source_languages: vec![],
            blurs_mature: false,
            locks: false,
            lock_delay: 0,
            covers_switcher: false,
            is_private: false,
            hides_mature_reading: false,
            backup_every: BackupEvery::Week,
            backups_kept: 5,
            downloads_on_mobile: false,
            downloads_ahead: 0,
            after_reading: AfterReading::Keep,
            keeps_bookmarked: true,
            notifies_chapters: false,
            notifies_caught_up: false,
            names_notifications: true,
            page_limit: 500 << 20,
            trackers: HashMap::new(),
        }
    }
}

impl AppOptions {
    pub(crate) fn of(&self, tracker: &str) -> TrackerOptions {
        self.trackers.get(tracker).cloned().unwrap_or_default()
    }
    /// Finishing a chapter saves the progress there.
    pub(crate) fn updates(&self, tracker: &str) -> bool {
        self.of(tracker).updates_tracker.unwrap_or(true)
    }
    /// Series that aren't in the library there are added by reading them.
    pub(crate) fn adds(&self, tracker: &str) -> bool {
        self.updates(tracker) && self.of(tracker).adds_when_reading.unwrap_or(false)
    }
}

/// Settings that didn't exist yet when these were stored get their usual value, and so does one with a value that this version
/// doesn't know. The others stay.
fn readable<T: Default + serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).unwrap_or_else(|_| {
        let Ok(Value::Object(mut all)) = serde_json::from_str(text) else { return T::default() };
        all.retain(|key, value| serde_json::from_value::<T>(json!({ key: value })).is_ok());
        serde_json::from_value(Value::Object(all)).unwrap_or_default()
    })
}

/// Before anything was set, or when the core couldn't start.
#[uniffi::export]
pub fn usual_app_options() -> AppOptions {
    AppOptions::default()
}

#[uniffi::export]
impl Vendetta {
    pub fn app_options(&self) -> Result<AppOptions> {
        self.stored_options(APP)
    }
    pub fn set_app_options(&self, options: AppOptions) -> Result<()> {
        self.store_options(APP, &options)?;
        self.speak(&options);
        Ok(())
    }
    /// Filters under a name, as a shelf of its own that has them from then on. One with the same name is replaced.
    pub fn keep_library_view(&self, tracker: String, name: String, filters: HashMap<String, FilterValue>) -> Result<()> {
        let mut options = self.app_options()?;
        options.library_filters.remove(&tracker);
        let views = options.library_views.entry(tracker).or_default();
        let view = LibraryFilterView { name, filters };
        match views.iter().position(|v| v.name == view.name) {
            Some(place) => views[place] = view,
            None => views.push(view),
        }
        self.set_app_options(options)
    }
}

impl Vendetta {
    pub(crate) fn stored_options<T: Default + serde::de::DeserializeOwned>(&self, key: &str) -> Result<T> {
        Ok(self.store.setting(key)?.map(|text| readable(&text)).unwrap_or_default())
    }
    pub(crate) fn store_options(&self, key: &str, options: &impl Serialize) -> Result<()> {
        self.store.set_setting(key, Some(&serde_json::to_string(options).map_err(CoreError::internal)?))
    }
    pub(crate) fn change_tracker_options(&self, tracker: &str, change: impl FnOnce(&mut TrackerOptions)) -> Result<()> {
        let mut options = self.app_options()?;
        change(options.trackers.entry(tracker.to_owned()).or_default());
        self.set_app_options(options)
    }
    pub(crate) fn speak(&self, options: &AppOptions) {
        texts::speak(options.language.as_deref().unwrap_or(&self.locale));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_unknown_value_doesnt_cost_the_others() {
        let options: AppOptions = readable(r#"{"start":"moon","locks":true,"backupsKept":3}"#);
        assert_eq!(options, AppOptions { locks: true, backups_kept: 3, ..AppOptions::default() });
        assert_eq!(readable::<AppOptions>("not json"), AppOptions::default());
    }
}
