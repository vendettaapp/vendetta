//! The user's options for a single series, except those for reading, and the list of ignored series.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::last_activity::ImportedProgress;
use crate::library::undo::Undo;
use crate::model::SeriesItem;
use crate::series::chapter_numbers::{CorrectedNumber, IgnoredGap};
use crate::settings::options::choices;
use crate::t;
use crate::store::begin_action;
use crate::{ChapterListOptions, Result, Vendetta};

choices! {
    /// How many unread chapters of a series are always kept on the device.
    AutoDownload { #[default] #[serde(rename = "usual")] Default = t::keep_ready::USUAL, Off = t::keep_ready::OFF, Next3 = t::keep_ready::NEXT3, Next5 = t::keep_ready::NEXT5, Next10 = t::keep_ready::NEXT10, All = t::keep_ready::ALL }
}
impl AutoDownload {
    pub(crate) fn chapter_limit(self) -> Option<usize> {
        match self {
            Self::Default | Self::Off => None,
            Self::Next3 => Some(3),
            Self::Next5 => Some(5),
            Self::Next10 => Some(10),
            Self::All => Some(usize::MAX),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct SeriesOptions {
    /// Reading the series isn't recorded in the history or on the tracker.
    pub is_private: bool,
    /// The series causes no notifications.
    #[serde(rename = "isQuiet")]
    pub is_muted: bool,
    #[serde(rename = "ready")]
    pub auto_download: AutoDownload,
    /// The user's note. It isn't sent to the tracker.
    #[uniffi(default = "")]
    pub note: String,
    /// The series is at the top of the library.
    #[uniffi(default = false)]
    pub is_pinned: bool,
    /// The user's title for the series, or empty for the tracker's title.
    #[uniffi(default = "")]
    pub title: String,
    /// How many chapters the user knows to be missing at the source. Only a larger number causes a notice.
    #[uniffi(default = 0)]
    #[serde(rename = "knownGap")]
    pub acknowledged_missing_count: u32,
    /// The user declined to add the series to the library.
    #[uniffi(default = false)]
    #[serde(rename = "staysOut")]
    pub is_library_declined: bool,
    /// The chapter that the user started with, or 0. Earlier chapters don't count as unread.
    #[uniffi(default = 0)]
    pub first_chapter: u32,
    /// The difference between the tracker's chapter numbers and the source's.
    #[uniffi(default = 0)]
    #[serde(rename = "ahead")]
    pub chapter_offset: i32,
    /// Notifications wait until so many chapters are new. 0 is each one.
    #[uniffi(default = 0)]
    #[serde(rename = "notifiesAfter")]
    pub notify_after_count: u32,
    /// Notifications come for each new chapter, even if a category of the series turns them off.
    #[uniffi(default = false)]
    pub notifies_each: bool,
    /// Other trackers with several possible matches, so that the user has to choose one.
    #[uniffi(default = [])]
    #[serde(rename = "unsureOn")]
    pub ambiguous_trackers: Vec<String>,
    /// Other trackers that don't have the series or that the user excluded.
    #[uniffi(default = [])]
    #[serde(rename = "staysOff")]
    pub excluded_trackers: Vec<String>,
    /// Linked trackers from whose library the user removed the series. A change on another tracker doesn't add it there again.
    #[uniffi(default = [])]
    pub removed_from: Vec<String>,
    /// When the user removed it from the row Continue Reading, in seconds since 1970. Reading it again brings it back.
    #[uniffi(default = 0)]
    pub set_aside_at: i64,
    /// How the chapters are listed, if the user chose something else than for the other series.
    #[uniffi(default = None)]
    pub chapter_list: Option<ChapterListOptions>,
    #[uniffi(default = [])]
    pub corrected_numbers: Vec<CorrectedNumber>,
    #[uniffi(default = [])]
    pub ignored_gaps: Vec<IgnoredGap>,
    /// The language of its chapters. If it is empty, the setting for all series applies.
    #[uniffi(default = "")]
    pub chapter_language: String,
    #[uniffi(default = None)]
    pub imported_progress: Option<ImportedProgress>,
}

impl SeriesOptions {
    /// The options of a series that is made of two. Where only one value is possible, that of `self` counts unless it is the default. The pattern
    /// names all fields, so that the compiler reports a new one that isn't merged.
    pub(crate) fn merged_with(self, other: Self) -> Self {
        fn first<T: Default + PartialEq>(own: T, other: T) -> T {
            if own == T::default() { other } else { own }
        }
        fn all<T, K: PartialEq>(mut own: Vec<T>, other: Vec<T>, key: impl Fn(&T) -> K) -> Vec<T> {
            let added: Vec<_> = other.into_iter().filter(|o| own.iter().all(|t| key(t) != key(o))).collect();
            own.extend(added);
            own
        }
        let Self {
            is_private, is_muted, auto_download, note, is_pinned, title, acknowledged_missing_count, is_library_declined, first_chapter, chapter_offset, notify_after_count, notifies_each,
            ambiguous_trackers, excluded_trackers, removed_from, set_aside_at, chapter_list, corrected_numbers, ignored_gaps, chapter_language, imported_progress,
        } = other;
        let excluded_trackers = all(self.excluded_trackers, excluded_trackers, String::clone);
        let mut ambiguous_trackers = all(self.ambiguous_trackers, ambiguous_trackers, String::clone);
        ambiguous_trackers.retain(|t| !excluded_trackers.contains(t));
        Self {
            is_private: first(self.is_private, is_private),
            is_muted: first(self.is_muted, is_muted),
            auto_download: first(self.auto_download, auto_download),
            note: first(self.note, note),
            is_pinned: first(self.is_pinned, is_pinned),
            title: first(self.title, title),
            acknowledged_missing_count: first(self.acknowledged_missing_count, acknowledged_missing_count),
            is_library_declined: first(self.is_library_declined, is_library_declined),
            first_chapter: first(self.first_chapter, first_chapter),
            chapter_offset: first(self.chapter_offset, chapter_offset),
            notify_after_count: first(self.notify_after_count, notify_after_count),
            notifies_each: first(self.notifies_each, notifies_each),
            ambiguous_trackers,
            excluded_trackers,
            removed_from: all(self.removed_from, removed_from, String::clone),
            set_aside_at: first(self.set_aside_at, set_aside_at),
            // How a list is sorted and filtered is one choice.
            chapter_list: first(self.chapter_list, chapter_list),
            corrected_numbers: all(self.corrected_numbers, corrected_numbers, |n| n.chapter.clone()),
            ignored_gaps: all(self.ignored_gaps, ignored_gaps, |g| (g.older.clone(), g.newer.clone())),
            chapter_language: first(self.chapter_language, chapter_language),
            imported_progress: first(self.imported_progress, imported_progress),
        }
    }
}

/// When to tell about a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum NotificationRule {
    /// As its categories say. Without any that turn notifications off, this is the same as `Each`.
    Default,
    Each,
    /// Once so many chapters are new.
    After { count: u32 },
    Never,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotificationChoice {
    pub label: String,
    pub rule: NotificationRule,
}

#[uniffi::export]
impl SeriesOptions {
    pub fn notification_rule(&self) -> NotificationRule {
        match self.notify_after_count {
            _ if self.is_muted => NotificationRule::Never,
            0 if self.notifies_each => NotificationRule::Each,
            0 => NotificationRule::Default,
            count => NotificationRule::After { count },
        }
    }
    pub fn with_notification_rule(&self, rule: NotificationRule) -> SeriesOptions {
        let notify_after_count = if let NotificationRule::After { count } = rule { count } else { 0 };
        SeriesOptions { is_muted: rule == NotificationRule::Never, notifies_each: rule == NotificationRule::Each, notify_after_count, ..self.clone() }
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn series_options(&self, tracker: String, series: String) -> Result<SeriesOptions> {
        let (tracker, series) = self.resolve_series(tracker, series);
        self.store.series_options(&tracker, &series)
    }
    /// The choices for the notifications of a series, one of which is its current rule. The default is only a choice of its own if a category
    /// of the series turns notifications off.
    pub fn notification_choices(&self, tracker: String, series: String) -> Result<Vec<NotificationChoice>> {
        let series = self.resolve_series(tracker, series);
        let is_muted_by_category = self.category_options_by_series()?.get(&series).is_some_and(|c| c.blocks_chapter_notifications());
        let has_own_rule = self.store.series_options(&series.0, &series.1)?.notifies_each;
        let choice = |label: &str, rule| NotificationChoice { label: label.to_owned(), rule };
        let after = |count: u32| choice(&t::series::notify_after_count(count.into()), NotificationRule::After { count });
        let mut choices = vec![
            choice(t::series::NOTIFY_EACH.get(), if is_muted_by_category || has_own_rule { NotificationRule::Each } else { NotificationRule::Default }),
            after(3), after(5), after(10), choice(t::series::NOTIFY_NEVER.get(), NotificationRule::Never),
        ];
        if is_muted_by_category {
            choices.insert(0, choice(t::keep_ready::USUAL.get(), NotificationRule::Default));
        }
        Ok(choices)
    }
    pub fn set_series_options(&self, tracker: String, series: String, options: SeriesOptions) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let _action = begin_action()?;
        self.update_series_options(&tracker, &series, |current| {
            // The other options aren't part of this screen and may have changed while it was open.
            let SeriesOptions { is_private, is_muted, auto_download, notify_after_count, notifies_each, .. } = options;
            let acknowledged_missing_count = options.acknowledged_missing_count.max(current.acknowledged_missing_count);
            SeriesOptions {
                is_private, is_muted, auto_download, notify_after_count, notifies_each, acknowledged_missing_count,
                note: options.note.trim().to_owned(), title: options.title.trim().to_owned(), ..current
            }
        })
    }
    /// Shows its chapters in this language, whatever is set for all series. Empty to follow the setting again.
    pub fn set_series_chapter_language(&self, tracker: String, series: String, language: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let _action = begin_action()?;
        self.update_series_options(&tracker, &series, |current| SeriesOptions { chapter_language: language, ..current })
    }
    /// Whether reading the series is private, either by its own option or by a general setting.
    pub fn is_reading_private(&self, tracker: String, series: String, is_mature: bool) -> Result<bool> {
        let options = self.app_options()?;
        Ok(options.is_private || options.hides_mature_reading && is_mature || self.series_options(tracker, series)?.is_private)
    }

    /// The series that the user isn't interested in, last added first. They are hidden from lists and search results but not from the
    /// library.
    pub fn ignored_series(&self, tracker: String) -> Result<Vec<SeriesItem>> {
        if tracker != BUILT_IN {
            return self.with_display_details(&tracker, self.store.ignored_series(&tracker)?);
        }
        let mut ignored = vec![];
        for tracker in self.library_tracker_ids()? {
            ignored.extend(self.with_display_details(&tracker, self.store.ignored_series(&tracker)?)?.into_iter().map(|item| listed_item(&tracker, item)));
        }
        Ok(ignored)
    }
    pub fn set_series_ignored(&self, tracker: String, item: SeriesItem, unwanted: bool) -> Result<Arc<Undo>> {
        let (tracker, item) = self.resolve_item(tracker, item);
        let action = begin_action()?;
        if unwanted { self.store.add_ignored_series(&tracker, &self.with_original_details(&tracker, item)?) } else { self.store.remove_ignored_series(&tracker, &item.id) }?;
        Ok(Undo::for_action(&action, if unwanted { t::undo::SERIES_HIDDEN } else { t::undo::SERIES_SHOWN }.get()))
    }
}

impl Vendetta {
    pub(crate) fn ignored_ids(&self, tracker: &str) -> Result<HashSet<String>> {
        Ok(self.ignored_series(tracker.to_owned())?.into_iter().map(|item| item.id).collect())
    }
    /// The user's notes, both from this app and from trackers, by the id that a series has in the library of `requested_tracker`.
    pub(crate) fn user_notes(&self, requested_tracker: &str) -> Result<HashMap<String, String>> {
        let trackers = if requested_tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![requested_tracker.to_owned()] };
        let mut notes: HashMap<String, String> = HashMap::new();
        for tracker in trackers {
            let local_notes = self.store.all_series_options(&tracker)?.into_iter().map(|(series, options)| (series, options.note)).filter(|(_, note)| !note.is_empty());
            for (series, note) in local_notes.chain(self.store.tracker_notes(&tracker)?) {
                let Some(id) = self.listed_series_id(requested_tracker.to_owned(), tracker.clone(), series) else { continue };
                let text = notes.entry(id).or_default();
                text.push('\n');
                text.push_str(&note);
            }
        }
        Ok(notes)
    }
    /// The series with notifications for several chapters at once, with that number of chapters.
    pub(crate) fn notification_chapter_counts(&self, tracker: &str) -> Result<HashMap<String, u32>> {
        Ok(self.store.all_series_options(tracker)?.into_iter().filter(|(_, o)| o.notify_after_count > 0).map(|(series, o)| (series, o.notify_after_count)).collect())
    }
}

impl Vendetta {
    pub(crate) fn update_series_options(&self, tracker: &str, series: &str, change: impl FnOnce(SeriesOptions) -> SeriesOptions) -> Result<()> {
        let current = self.store.series_options(tracker, series)?;
        self.store.save_series_options(tracker, series, &change(current))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn a_series_can_be_private() {
        let (fixture, tracker, s) = (Fixture::new(), || "test".to_owned(), |s: &str| s.to_owned());
        let core = fixture.open();
        core.set_series_options(tracker(), s("a"), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        let is_private = |series: &str, is_mature| core.is_reading_private(tracker(), s(series), is_mature).unwrap();
        assert_eq!([is_private("a", false), is_private("b", true)], [true, false]);
        core.set_app_options(crate::AppOptions { hides_mature_reading: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!([is_private("b", false), is_private("b", true)], [false, true]);
        core.set_series_options(tracker(), s("a"), SeriesOptions { note: " For later\n".into(), ..Default::default() }).unwrap();
        assert_eq!(core.series_options(tracker(), s("a")).unwrap().note, "For later");
        core.set_series_options(tracker(), s("a"), SeriesOptions { note: " ".into(), ..Default::default() }).unwrap();
        assert!(!is_private("a", false) && core.store.all_series_options("test").unwrap().is_empty());
    }

    #[test]
    fn single_series_have_their_own_language() {
        let (core, t, s) = (Fixture::new().open(), || "test".to_owned(), |s: &str| s.to_owned());
        let shown = |series: &str, languages: &[&str]| core.chapter_language(t(), s(series), languages.iter().map(|l| s(l)).collect()).unwrap();
        core.set_series_chapter_language(t(), s("a"), s("pl")).unwrap();
        assert_eq!((shown("a", &["en", "pl"]), shown("b", &["en", "pl"])), (s("pl"), s("en")));
        assert_eq!(shown("a", &["en", "fr"]), "en", "this language isn't there anymore");
        // The options on the page of a series don't change it.
        core.set_series_options(t(), s("a"), SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
        assert_eq!(shown("a", &["en", "pl"]), "pl");
        core.set_series_chapter_language(t(), s("a"), String::new()).unwrap();
        core.set_app_options(crate::AppOptions { chapter_language: s("fr"), ..core.app_options().unwrap() }).unwrap();
        assert_eq!((shown("a", &["en", "pl", "fr"]), shown("b", &["en", "pl", "fr"])), (s("fr"), s("fr")));
    }

    #[test]
    fn an_item_created_from_a_page_has_all_its_data() {
        let info_json = serde_json::json!({
            "id": "1", "title": "Moon", "cover": "https://site.example/1.jpg", "genres": ["Drama"], "mature": true, "country": "JP",
            "titles": { "english": "Moon", "romanized": "Tsuki", "original": "月" },
        });
        let info: crate::model::SeriesInfo = serde_json::from_value(info_json.clone()).unwrap();
        let item = serde_json::to_value(info.item(None)).unwrap();
        for (key, value) in info_json.as_object().unwrap() {
            assert_eq!(&item[key], value, "{key}");
        }
    }
}
