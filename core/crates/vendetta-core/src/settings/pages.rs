//! The settings on each page.

use std::collections::HashMap;

use crate::error::{CoreError, Result};
use crate::library::details::TrackingField;
use crate::library::library_prompts::UpdatePolicy;
use crate::log::LogOption;
use crate::settings::{day_or_night_theme_key, illustrations};
use crate::settings::tabs::{self, TabContent};
use crate::store::now;
use crate::t;
use crate::texts;
use crate::{AutoDownload, ChapterListOptions, Tracker, Vendetta};
use super::app::*;
use super::form::*;
use super::layers::READER_PREFIX;
use super::options::*;
use super::reader::*;

/// The prefix of a category's name in the options of `newSeries`, which also has other options.
const CATEGORY_PREFIX: &str = "in:";

/// The ids of the switches for a more detailed log. Those for one option end with its name.
const LOG_OPTION_PREFIX: &str = "logs:";
const LOG_EVERYTHING: &str = "logs:everything";
const LOG_NOTHING: &str = "logs:nothing";
/// Somebody who forgets about them shouldn't lose battery and storage forever.

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsPage {
    /// The settings of one tracker. Empty without a tracker.
    Tracker,
    General,
    Appearance,
    Library,
    Privacy,
    Downloads,
    Notifications,
    Backup,
    Debug,
    /// Only on Android, below Appearance.
    Eink,
}

/// The data that the app has to load again after a setting changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingChangeEffect {
    Nothing,
    /// The trackers and their themes.
    Trackers,
    /// Pages of the trackers.
    Pages,
    /// Trackers and pages.
    Everything,
    /// As `Everything`, and trackers with a library send the titles of it again.
    Language,
    /// The history and the statistics.
    History,
    /// The app has to restart the core, because the demo was turned on or off.
    Demo,
}

#[uniffi::export]
impl Vendetta {
    /// `lock` is the name of the device's lock, such as Face ID.
    pub fn settings_form(&self, page: SettingsPage, tracker: Option<String>, lock: String) -> Result<Vec<FormSection>> {
        let o = self.app_options()?;
        let tracker = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref());
        let is_daily = o.notifies_new_chapters && o.notification_time == NotificationTime::Daily;
        let is_quiet = o.notifies_new_chapters && o.notification_time == NotificationTime::Quiet;
        Ok(match page {
            SettingsPage::Tracker => tracker.map_or(Ok(vec![]), |t| self.tracker_settings(&o, &t))?,
            SettingsPage::General => self.general(&o, tracker.as_ref())?,
            SettingsPage::Appearance => appearance(&o, tracker.as_ref()),
            SettingsPage::Library => library(&o, self.start_options(tracker.as_ref().map(|t| t.id.as_str()))?),
            SettingsPage::Eink => eink(&o),
            SettingsPage::Privacy => privacy(&o, &lock),
            SettingsPage::Downloads => vec![section("", if cfg!(target_os = "android") { t::settings::CHAPTERS_DOWNLOAD_IN_THE_BACKGROUND.get() } else { t::settings::CHAPTERS_DOWNLOAD_WHILE_THE_APP_IS.get() }, vec![
                switch("downloadsOnMobile", t::settings::USE_MOBILE_DATA.get(), o.downloads_on_mobile_data),
                switch("downloadsCharging", t::settings::ONLY_WHILE_CHARGING.get(), o.downloads_only_while_charging),
                picker("downloadsLimit", t::settings::SPACE_FOR_DOWNLOADS.get(), o.download_limit_gigabytes, [0, 1, 2, 5, 10, 20].map(|n: u32| (n.to_string(), if n == 0 { t::settings::NO_LIMIT.into() } else { format!("{n} GB") }))),
            ]), section("", if o.download_ahead_count > 0 || o.auto_download.chapter_limit().is_some() { t::settings::THOSE_IT_GOT_BY_ITSELF.get() } else { "" }, vec![
                picker("downloadsReady", t::chapters::ALWAYS_KEEP_READY.get(), stored_name(&o.auto_download), AutoDownload::ALL.iter().filter(|r| **r != AutoDownload::Default).map(|r| (stored_name(r), r.label()))),
                picker("downloadsAhead", t::settings::WHILE_READING_GET_THE_NEXT.get(), o.download_ahead_count, [0, 1, 3, 5, 10].map(|n: u64| (n.to_string(), if n == 0 { t::settings::OFF.into() } else { t::settings::chapters_count(n) }))),
                choice!("afterReading", t::settings::ONCE_A_CHAPTER_IS_READ.get(), o.after_reading, AfterReading),
                switch("keepsBookmarked", t::settings::ALWAYS_KEEP_BOOKMARKED_ONES.get(), o.keeps_bookmarked_downloads).filter(|_| o.after_reading != AfterReading::Keep),
            ])],
            SettingsPage::Notifications => [Some(section("", &[t::settings::FOR_SERIES_THAT_YOURE_READING_THE.get(), t::settings::NOTIFY_DAILY_TEXT.get()][..if is_daily { 2 } else { 1 }].join(" "), vec![
                switch("notifiesChapters", t::settings::NEW_CHAPTERS.get(), o.notifies_new_chapters),
                switch("notifiesCaughtUp", t::settings::ONLY_WHEN_IM_CAUGHT_UP.get(), o.notifies_only_caught_up).filter(|_| o.notifies_new_chapters),
                switch("notifiesSequels", t::settings::NEW_SEQUELS.get(), o.notifies_sequels).filter(|_| o.notifies_new_chapters),
                choice!("namesNotifications", t::settings::NAME_THE_SERIES.get(), o.notification_names, NotificationNames)
                    // With the app lock on, notifications never contain titles, see outside.rs.
                    .filter(|_| o.notifies_new_chapters && !o.uses_app_lock),
                choice!("notifiesWhen", t::settings::NOTIFY_WHEN.get(), o.notification_time, NotificationTime).filter(|_| o.notifies_new_chapters),
                hour("quietFrom", t::settings::QUIET_FROM.get(), o.quiet_from_hour).filter(|_| is_quiet),
                hour("quietUntil", t::settings::QUIET_UNTIL.get(), o.quiet_until_hour).filter(|_| is_quiet),
                hour("digestAt", t::settings::DIGEST_AT.get(), o.digest_hour).filter(|_| is_daily),
                row("silentSeries", t::activity::SILENT.get(), FormControl::Link { destination: SettingsLink::SilentSeries, detail: None }).filter(|_| o.notifies_new_chapters),
            ])), Some(section("", t::settings::CHECK_EVERY_TEXT.get(), vec![
                picker("checksEvery", t::settings::CHECK_EVERY.get(), o.check_interval_hours, [0, 1, 2, 4, 8, 12, 24].map(|n: u32| (n.to_string(), if n == 0 { t::settings::AUTOMATIC.into() } else { t::settings::every_hours_count(n.into()) }))),
                row("lastChecks", t::activity::LAST_CHECKS.get(), FormControl::Link { destination: SettingsLink::LastChecks, detail: None }),
            ])), Some(section("", t::settings::CHECKS_WHEN_DUE_TEXT.get(), vec![
                switch("checksOnlyWhenDue", t::settings::CHECKS_WHEN_DUE.get(), o.checks_only_when_due),
            ])), (!cfg!(target_os = "android")).then(|| section("", t::settings::HOW_MANY_SERIES_HAVE_NEW_CHAPTERS.get(), vec![
                switch("showsBadge", t::settings::NUMBER_ON_THE_APPS_ICON.get(), o.shows_badge),
            ]))].into_iter().flatten().collect(),
            SettingsPage::Debug => self.debug(&o),
            SettingsPage::Backup => vec![section(t::settings::AUTOMATIC_BACKUPS.get(), t::settings::MADE_WHEN_YOU_OPEN_THE_APP.get(), vec![
                choice!("backupEvery", t::settings::MAKE_A_BACKUP.get(), o.backup_interval, BackupInterval),
                picker("backupsKept", t::settings::KEEP.get(), o.max_backup_count, [3, 5, 10, 20].map(|n: u32| (n.to_string(), t::settings::last_count(n.into())))).filter(|_| o.backup_interval != BackupInterval::Never),
            ])],
        })
    }
    /// What the change needs first is in `setting_requirement`.
    pub fn change_setting(&self, id: String, value: FormValue, tracker: Option<String>) -> Result<SettingChangeEffect> {
        let effect = match id.as_str() {
            "theme" | "lightTheme" | "darkTheme" => SettingChangeEffect::Trackers,
            "matureContent" | "libraryInLists" => SettingChangeEffect::Pages,
            // Ratings and titles are in the library too.
            "language" => SettingChangeEffect::Language,
            "hidesRatings" | "titlesJapanese" | "titlesKorean" | "titlesChinese" => SettingChangeEffect::Everything,
            "clearHistory" | "dayEnds" => SettingChangeEffect::History,
            // These settings need no reload.
            "demo" => return Ok(SettingChangeEffect::Demo),
            // A setting that the tracker defines can change its pages.
            own if own.starts_with(TRACKER_SETTING_PREFIX) => SettingChangeEffect::Pages,
            _ => SettingChangeEffect::Nothing,
        };
        self.apply_setting(id, value, tracker)?;
        Ok(effect)
    }
    /// Restores the defaults, except for content that the user created or arranged.
    pub fn reset_settings(&self) -> Result<()> {
        let o = self.app_options()?;
        self.set_app_options(AppOptions { library_filters: o.library_filters, saved_library_filters: o.saved_library_filters, library_orders: o.library_orders, hidden_shelves: o.hidden_shelves, group_order: o.group_order, custom_links: o.custom_links, pinned_sources: o.pinned_sources, hidden_sources: o.hidden_sources, source_languages: o.source_languages, ..AppOptions::default() })?;
        self.store.clear_settings("*", READER_PREFIX)
    }
}

/// What the app has to ask for before it changes a setting.
#[derive(Debug, PartialEq, uniffi::Enum)]
pub enum SettingRequirement {
    Nothing,
    /// The permission to show notifications.
    Notifications,
    /// The user has to unlock the device's own lock. With `needs_lock`, the setting has no use on a device that has none.
    Authentication { reason: String, needs_lock: bool },
}

#[uniffi::export]
pub fn setting_requirement(id: &str, value: &FormValue) -> SettingRequirement {
    let is_turned_on = *value == FormValue::Toggle { is_on: true };
    match id {
        "notifiesChapters" | "showsBadge" if is_turned_on => SettingRequirement::Notifications,
        // Turning it off is what another user would try.
        "locks" => SettingRequirement::Authentication {
            reason: if is_turned_on { t::settings::TURN_ON_THE_LOCK } else { t::settings::TURN_OFF_THE_LOCK }.into(),
            needs_lock: is_turned_on,
        },
        _ => SettingRequirement::Nothing,
    }
}

impl Vendetta {
    pub(crate) fn apply_setting(&self, id: String, value: FormValue, tracker: Option<String>) -> Result<()> {
        match (id.as_str(), value) {
            (id, FormValue::Toggle { is_on }) if id.starts_with(LOG_OPTION_PREFIX) => self.set_log_option(id, is_on && id != LOG_NOTHING),
            ("matureContent", FormValue::Toggle { is_on: on }) => self.set_mature_content(on),
            ("theme", FormValue::Text { text }) => match tracker {
                Some(tracker) => self.set_theme(tracker, Some(text).filter(|t| !t.is_empty())),
                None => Ok(()),
            },
            (id @ ("lightTheme" | "darkTheme"), FormValue::Text { text }) => match tracker {
                Some(tracker) => self.store.set_setting(&day_or_night_theme_key(&tracker, id == "darkTheme"), Some(text.as_str())),
                None => Ok(()),
            },
            (id, value) if id.starts_with(TRACKER_SETTING_PREFIX) => match tracker {
                Some(tracker) => self.save_tracker_setting(&tracker, &id[TRACKER_SETTING_PREFIX.len()..], value.into_json()),
                None => Ok(()),
            },
            ("updatesTracker", FormValue::Toggle { is_on: on }) => match tracker {
                Some(tracker) => self.update_tracker_options(&tracker, |o| o.updates_tracker = Some(on)),
                None => Ok(()),
            },
            (id @ ("addsWhenReading" | "changesStatus"), FormValue::Text { text }) => match tracker {
                Some(tracker) => {
                    let choice = UpdatePolicy::ALL.iter().find(|f| stored_name(*f) == text).copied().unwrap_or_default().to_setting();
                    self.update_tracker_options(&tracker, |o| if id == "changesStatus" { o.changes_status = choice } else { o.adds_when_reading = choice })
                }
                None => Ok(()),
            },
            ("fillsDates", FormValue::Toggle { is_on: on }) => match tracker {
                Some(tracker) => self.update_tracker_options(&tracker, |o| o.fills_dates = Some(on)),
                None => Ok(()),
            },
            ("newSeries", FormValue::Text { text }) => match tracker {
                Some(tracker) => self.update_tracker_options(&tracker, |o| o.new_series = match text.strip_prefix(CATEGORY_PREFIX) {
                    Some(name) => Some(NewSeriesPlacement::Category { name: name.to_owned() }),
                    None => Some(NewSeriesPlacement::Ask).filter(|_| !text.is_empty()),
                }),
                None => Ok(()),
            },
            ("linksNew", FormValue::Toggle { is_on: on }) => match tracker {
                Some(tracker) => self.update_tracker_options(&tracker, |o| o.links_new_series = Some(on)),
                None => Ok(()),
            },
            ("clearHistory", _) => match tracker {
                Some(tracker) => self.clear_history(tracker, None, vec![]).map(drop),
                None => Ok(()),
            },
            // Starts with the accent color of the current theme.
            ("ownAccent", FormValue::Toggle { is_on: on }) => {
                let theme = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref()).map(|t| (t.theme_override.unwrap_or(t.theme.dark), t.theme.variants));
                let primary = theme.and_then(|(id, variants)| variants.into_iter().find(|v| v.id == id)?.colors.get("primary").cloned());
                let accent = on.then(|| primary.unwrap_or_else(|| "#3b82f6".to_owned()));
                self.set_app_options(AppOptions { accent, ..self.app_options()? })
            }
            // The values of options are always text.
            (id @ ("columns" | "columnsSideways" | "dayEnds" | "breakDays" | "lockDelay" | "backupsKept" | "downloadsAhead" | "downloadsLimit" | "textSize" | "fullRefresh" | "quietFrom" | "quietUntil" | "digestAt" | "checksEvery"), FormValue::Text { text }) => {
                let number = text.parse().map_err(CoreError::internal)?;
                self.set_app_options(with_changed_setting(&self.app_options()?, id, FormValue::Number { number })?)
            }
            ("oldestFirst", FormValue::Text { text }) => {
                let options = self.app_options()?;
                self.set_app_options(AppOptions { chapter_list: ChapterListOptions { is_oldest_first: text == "true", ..options.chapter_list.clone() }, ..options })
            }
            ("language", FormValue::Text { text }) => self.set_app_options(AppOptions { language: Some(text).filter(|t| texts::is_supported(t)), ..self.app_options()? }),
            ("style", FormValue::Text { text }) => self.set_app_options(AppOptions { style: Some(text).filter(|t| !t.is_empty()), ..self.app_options()? }),
            ("libraryStatus", FormValue::Text { text }) if text.is_empty() => self.set_app_options(AppOptions { library_start: None, ..self.app_options()? }),
            ("downloadsReady", value) => {
                self.set_app_options(with_changed_setting(&self.app_options()?, "downloadsReady", value)?)?;
                self.queue_auto_downloads(crate::all_sources::BUILT_IN.into())
            }
            (id, value) => self.set_app_options(with_changed_setting(&self.app_options()?, id, value)?),
        }
    }
}

pub(crate) fn appearance(o: &AppOptions, tracker: Option<&Tracker>) -> Vec<FormSection> {
    // The screens of e-readers have colors and shapes of their own.
    let mut form = if o.is_eink() { vec![] } else { colors_and_shapes(o, tracker) };
    let columns = |most: u32| std::iter::once(("0".to_owned(), t::settings::AUTOMATIC.get().to_owned())).chain((2..=most).map(|n| (n.to_string(), n.to_string())));
    form.push(section(t::settings::COVERS.get(), t::settings::COLUMNS_ARE_HOW_MANY_COVERS_STAND.get(), vec![
        with_illustrations(picker("columns", t::settings::COLUMNS.get(), o.columns, columns(6)), |n| Some(illustrations::columns(n.parse().ok()?))),
        picker("columnsSideways", t::settings::COLUMNS_SIDEWAYS.get(), o.landscape_columns, columns(12)),
        switch("titlesBelowCovers", t::settings::TITLES_IN_GRIDS.get(), o.titles_below_covers),
        switch("marksTracked", t::settings::MARK_SERIES_IN_YOUR_LIBRARY.get(), o.marks_tracked),
    ]));
    form.push(section(t::settings::TITLES.get(), t::settings::TITLES_TEXT.get(), vec![
        choice!("titlesJapanese", t::settings::TITLES_JAPANESE.get(), o.titles_japanese, TitleLanguage),
        choice!("titlesKorean", t::settings::TITLES_KOREAN.get(), o.titles_korean, TitleLanguage),
        choice!("titlesChinese", t::settings::TITLES_CHINESE.get(), o.titles_chinese, TitleLanguage),
    ]));
    form.push(section("", "", vec![
        choice!("dates", t::settings::RELEASE_DATES.get(), o.dates, DateStyle),
        row("appIcon", t::settings::APP_ICON.get(), FormControl::Link { destination: SettingsLink::AppIcon, detail: None }),
        row("eink", t::settings::EINK.get(), FormControl::Link { destination: SettingsLink::Eink, detail: Some(if o.is_eink() { t::settings::ON } else { t::settings::OFF }.get().to_owned()) })
            .filter(|_| cfg!(any(target_os = "android", test))),
    ]));
    form
}

fn colors_and_shapes(o: &AppOptions, tracker: Option<&Tracker>) -> Vec<FormSection> {
    let colors = section(t::settings::COLORS.get(), "", vec![
        // An Android phone makes them from its wallpaper, from Android 12 on.
        switch("phoneColors", t::settings::COLORS_OF_THE_PHONE.get(), o.uses_dynamic_colors).filter(|_| cfg!(any(target_os = "android", test))),
        switch("blackBackground", t::settings::PURE_BLACK_IN_DARK_THEMES.get(), o.black_background),
        switch("ownAccent", t::settings::OWN_ACCENT_COLOR.get(), o.accent.is_some()),
        o.accent.clone().and_then(|value| row("accent", t::settings::ACCENT.get(), FormControl::Color { value })),
        row("themes", t::settings::YOUR_THEMES.get(), FormControl::Link { destination: SettingsLink::Themes, detail: None }).filter(|_| tracker.is_some()),
    ]);
    let usual = crate::resolve_style(vec![tracker.and_then(|t| t.theme.style.clone())]);
    let styles = std::iter::once((String::new(), t::settings::automatic_with(&usual.name))).chain(crate::styles().into_iter().map(|s| (s.id, s.name)));
    let shapes = section(t::settings::SHAPES.get(), t::settings::HOW_BUTTONS_CARDS_AND_HEADINGS_ARE.get(), vec![
        with_illustrations(picker("style", t::settings::STYLE.get(), o.style.clone().unwrap_or_default(), styles), |id| {
            Some(illustrations::style(&if id.is_empty() { usual.clone() } else { crate::resolve_style(vec![Some(id.to_owned())]) }))
        }),
        illustrated::<CornerStyle>(choice!("corners", t::settings::CORNERS.get(), o.corners, CornerStyle)),
    ]);
    vec![colors, shapes]
}

/// On one page, so that the page below them shows what they do.
fn eink(o: &AppOptions) -> Vec<FormSection> {
    let sizes = [1.0, 1.15, 1.3, 1.5].map(|n: f64| (n.to_string(), format!("{:.0}%", n * 100.0)));
    let turns = [0, 1, 3, 5, 10].map(|n: u32| (n.to_string(), if n == 0 { t::settings::OFF.get().to_owned() } else { t::settings::every_pages_count(n.into()) }));
    let mut form = vec![section("", t::settings::EINK_TEXT.get(), vec![switch("eink", t::settings::EINK_LOOK.get(), o.is_eink())])];
    if o.is_eink() {
        form.push(section("", "", vec![
            picker("textSize", t::settings::TEXT_SIZE.get(), o.text_size, sizes),
            switch("boldText", t::settings::BOLD_TEXT.get(), o.bold_text),
        ]));
        form.push(section("", t::settings::FULL_REFRESH_TEXT.get(), vec![
            picker("fullRefresh", t::settings::FULL_REFRESH.get(), o.full_refresh_pages, turns),
        ]));
        form.push(section("", "", vec![
            percent("pageContrast", t::settings::PAGE_CONTRAST.get(), o.page_contrast, (0.8, 2.0)),
        ]));
    }
    form
}

pub(crate) fn privacy(o: &AppOptions, lock: &str) -> Vec<FormSection> {
    let delays = [(0, t::settings::RIGHT_AWAY.into()), (60, t::settings::minutes(1)), (300, t::settings::minutes(5)), (900, t::settings::minutes(15)), (3600, t::settings::hours(1))];
    vec![
        section("", t::settings::WHILE_LOCKED_NOTHING_OUTSIDE.get(), vec![
            switch("locks", &t::settings::lock_with(lock), o.uses_app_lock),
            picker("lockDelay", t::settings::LOCK_AFTER.get(), o.lock_delay, delays.map(|(s, l)| (s.to_string(), l.to_owned()))).filter(|_| o.uses_app_lock),
            switch("coversSwitcher", t::settings::HIDE_IN_THE_APP_SWITCHER.get(), o.hides_in_app_switcher),
        ]),
        section("", t::settings::WHAT_YOU_READ_THEN_LEAVES_NO.get(), vec![
            switch("isPrivate", t::settings::PRIVATE_READING.get(), o.is_private),
            switch("hidesMatureReading", t::settings::ALWAYS_FOR_MATURE_SERIES.get(), o.hides_mature_reading).filter(|_| !o.is_private),
        ]),
    ]
}

/// `starts` are the shelves that the library can open with.
pub(crate) fn library(o: &AppOptions, starts: Vec<(String, String)>) -> Vec<FormSection> {
    // Another tracker may have this shelf. Here, the library opens with all series then.
    let start = o.library_start.clone().filter(|start| starts.iter().any(|(value, _)| value == start)).unwrap_or_default();
    let orders = [("false", t::settings::NEWEST_FIRST.get()), ("true", t::settings::OLDEST_FIRST.get())].map(|(v, l)| (v.to_owned(), l.to_owned()));
    let links = o.custom_links.len();
    vec![
        section(t::settings::LIBRARY.get(), "", vec![
            picker("libraryStatus", t::settings::LIBRARY_OPENS_ON.get(), start, starts),
            switch("continuesInLibrary", t::settings::CONTINUE_READING.get(), o.shows_continue_reading),
            row("changes", t::settings::RECENT_CHANGES.get(), FormControl::Link { destination: SettingsLink::RecentChanges, detail: None }),
            row("activity", t::activity::TITLE.get(), FormControl::Link { destination: SettingsLink::Activity, detail: None }),
            choice!("libraryTap", t::settings::TAPPING_A_SERIES.get(), o.library_tap, LibraryTap),
            choice!("libraryInLists", t::settings::LIBRARY_IN_LISTS.get(), o.library_in_lists, LibraryInLists),
            choice!("unreadMark", t::settings::UNREAD_CHAPTERS_ON_COVERS.get(), o.unread_mark, UnreadMark),
            switch("showsProgress", t::settings::PROGRESS_ON_COVERS.get(), o.shows_progress),
            switch("refreshesLibrary", t::settings::REFRESH_WHEN_OPENING_THE_APP.get(), o.refreshes_library),
        ]),
        section(t::settings::CHAPTERS.get(), "", vec![
            picker("oldestFirst", t::settings::ORDER.get(), o.chapter_list.is_oldest_first, orders),
            switch("showsMissing", t::settings::MARK_MISSING_CHAPTERS.get(), o.shows_missing_chapters),
            choice!("chapterTitles", t::settings::CHAPTER_TITLES.get(), o.chapter_titles, ChapterTitles),
            switch("showsGroups", t::settings::SHOW_GROUPS.get(), o.shows_groups),
            choice!("swipeLeft", t::settings::SWIPE_LEFT.get(), o.swipe_left, ChapterSwipe),
            choice!("swipeRight", t::settings::SWIPE_RIGHT.get(), o.swipe_right, ChapterSwipe),
        ]),
        section("", "", vec![
            picker("breakDays", t::settings::OFFER_THE_CHAPTER_BEFORE.get(), o.recap_after_days, [0, 30, 60, 90].map(|n: u64| (n.to_string(), if n == 0 { t::settings::OFF.into() } else { t::settings::days_count(n) }))),
        ]),
        section(t::history::HISTORY.get(), t::settings::WHEN_A_DAY_ENDS_TEXT.get(), vec![
            picker("dayEnds", t::settings::WHEN_A_DAY_ENDS.get(), o.day_end_hour, (0..=6).map(|h| (h.to_string(), format!("{h}:00")))),
        ]),
        section("", t::settings::OWN_LINKS_TEXT.get(), vec![
            row("ownLinks", t::settings::OWN_LINKS.get(), FormControl::Link { destination: SettingsLink::CustomLinks, detail: Some(links.to_string()).filter(|_| links > 0) }),
        ]),
    ]
}

impl Vendetta {
    pub(crate) fn general(&self, o: &AppOptions, tracker: Option<&Tracker>) -> Result<Vec<FormSection>> {
        let bar = tracker.map(|t| tabs::bar(o, t));
        let shown = |t: StartTab| match (&bar, t) {
            (Some(bar), StartTab::Library) => bar.iter().any(|b| b.is_visible && b.content == TabContent::Library),
            (Some(bar), StartTab::Search) => bar.iter().any(|b| b.is_visible && b.content == TabContent::Search),
            _ => true,
        };
        let start = if shown(o.start_tab) { o.start_tab } else { StartTab::First };
        let first = bar.as_ref().and_then(|b| b.iter().find(|b| b.is_visible)).map_or(StartTab::First.label(), |t| t.title.clone());
        let tabs = StartTab::ALL.iter().filter(|t| shown(**t)).map(|t| (stored_name(t), if *t == StartTab::First { first.clone() } else { t.label() }));
        let shows_mature = self.allows_mature_content()?;
        let language = o.language.clone().filter(|l| texts::is_supported(l)).unwrap_or_default();
        let languages = [(String::new(), t::settings::LANGUAGE_AUTOMATIC.into())].into_iter().chain(texts::languages().into_iter().map(|(id, name)| (id.to_owned(), name.to_owned())));
        Ok(vec![
            section("", "", vec![picker("language", t::settings::LANGUAGE.get(), language, languages)]),
            section("", t::settings::LINKS_THAT_OPEN_OUTSIDE_GO_TO.get(), vec![
                picker("start", t::settings::OPEN_ON.get(), stored_name(&start), tabs),
                switch("opensLinksInside", t::settings::OPEN_LINKS_INSIDE_THE_APP.get(), o.opens_links_in_app),
                switch("vibrates", t::settings::VIBRATIONS.get(), o.vibrates),
            ]),
            section(t::settings::CONTENT.get(), "", vec![
                switch("matureContent", t::settings::SHOW_MATURE_CONTENT.get(), shows_mature).map(|row| FormRow { note: Some(t::settings::INCLUDES_SERIES_THAT_TRACKERS_RATE_AS.get().into()), ..row }),
                // The pages of these series always show the cover.
                switch("blursMature", t::settings::BLUR_MATURE_COVERS.get(), o.blurs_mature).filter(|_| shows_mature),
                switch("hidesRatings", t::settings::HIDE_RATINGS.get(), o.hides_ratings),
            ]),
        ])
    }

    /// Everything for finding problems, and for showing the app to others.
    fn debug(&self, o: &AppOptions) -> Vec<FormSection> {
        let question = || Some(FormQuestion { title: t::log::PRIVATE_QUESTION.into(), message: if o.sends_log { t::log::PRIVATE_QUESTION_TEXT_SENDING } else { t::log::PRIVATE_QUESTION_TEXT }.into(), button: t::log::TURN_ON.into() });
        let mut options = vec![
            row(LOG_EVERYTHING, t::log::LOG_EVERYTHING.get(), FormControl::Switch { is_on: LogOption::ALL.iter().all(|option| o.log_options.contains(option)), question: question() }),
        ];
        options.extend(LogOption::ALL.iter().map(|option| {
            let control = FormControl::Switch { is_on: o.log_options.contains(option), question: question().filter(|_| option.is_private()) };
            row(&format!("{LOG_OPTION_PREFIX}{}", stored_name(option)), &option.label(), control).map(|r| FormRow { note: Some(option.note().to_owned()), ..r })
        }));
        options.push(row(LOG_NOTHING, t::log::TURN_ALL_OFF.get(), FormControl::Action { is_destructive: false, question: None }).filter(|_| !o.log_options.is_empty()));
        vec![
            section("", t::settings::WHAT_THE_APP_DID_SINCE.get(), vec![row("log", t::settings::LOG.get(), FormControl::Link { destination: SettingsLink::Log, detail: None })]),
            section("", t::log::SEND_TO_COMPUTER_TEXT.get(), vec![row("sendsLog", t::log::SEND_TO_COMPUTER.get(), FormControl::Link {
                destination: SettingsLink::LogServer,
                detail: Some(if o.sends_log { t::settings::ON } else { t::settings::OFF }.into()),
            })]),
            section(t::log::DETAILED_LOGGING.get(), t::log::DETAILED_LOGGING_TEXT.get(), options),
            section(t::demo::DEMO.get(), if self.demo { t::demo::LEAVE_TEXT.get() } else { t::demo::START_TEXT.get() }, vec![
                row("demo", if self.demo { t::demo::LEAVE.get() } else { t::demo::START.get() }, FormControl::Action { is_destructive: false, question: None }),
            ]),
            section("", t::demo::TOUCHES_TEXT.get(), vec![switch("showsTouches", t::demo::SHOW_TOUCHES.get(), o.shows_touches)]),
            section("", t::demo::FRAMES_TEXT.get(), vec![switch("showsFrames", t::demo::SHOW_FRAMES.get(), o.shows_frames)]),
        ]
    }

    /// Turns options for a more detailed log on or off. The time until they turn themselves off begins again with each that is turned on.
    fn set_log_option(&self, id: &str, is_on: bool) -> Result<()> {
        let mut o = self.app_options()?;
        match LogOption::ALL.iter().find(|option| id.strip_prefix(LOG_OPTION_PREFIX) == Some(&stored_name(*option))) {
            Some(option) => {
                o.log_options.retain(|other| other != option);
                o.log_options.extend(Some(*option).filter(|_| is_on));
            }
            None => o.log_options = if is_on && id == LOG_EVERYTHING { LogOption::ALL.to_vec() } else { vec![] },
        }
        if is_on {
            o.log_options_until = now() + crate::log::LOG_OPTIONS_SECONDS;
        }
        if o.log_options.is_empty() {
            o.log_options_until = 0;
        }
        self.set_app_options(o)
    }

    /// All settings that apply to a single tracker.
    fn tracker_settings(&self, o: &AppOptions, t: &Tracker) -> Result<Vec<FormSection>> {
        let link = |id: &str, label: crate::texts::Text, destination: SettingsLink, detail: Option<String>| row(id, label.get(), FormControl::Link { destination, detail });
        let themes = std::iter::once((String::new(), t::settings::AUTOMATIC.get().to_owned())).chain(t.theme.variants.iter().map(|v| (v.id.clone(), v.name.clone())));
        // The themes for light and dark mode. Hidden while one theme is selected for both.
        let hours = |id: &str, label: crate::texts::Text, dark: bool| {
            let fitting: Vec<_> = t.theme.variants.iter().filter(|v| v.dark == dark).map(|v| (v.id.clone(), v.name.clone())).collect();
            let is_asked = t.theme_override.is_none() && fitting.len() > 1 && !o.is_eink();
            picker(id, label.get(), if dark { &t.theme.dark } else { &t.theme.light }.clone(), fitting).filter(|_| is_asked)
        };
        let colors = o.genre_colors.get(&t.id).map_or(0, HashMap::len);
        let unwanted = self.ignored_series(t.id.clone())?.len();
        let categories = self.categories(t.id.clone())?;
        let new_series = match self.new_series_placement(&t.id)? {
            Some(NewSeriesPlacement::Ask) => "ask".to_owned(),
            // The category may have been deleted since.
            Some(NewSeriesPlacement::Category { name }) if categories.iter().any(|c| c.name == name) => format!("{CATEGORY_PREFIX}{name}"),
            _ => String::new(),
        };
        let places = [(String::new(), t::settings::NO_CATEGORY.get().to_owned()), ("ask".to_owned(), t::settings::ASK_EACH_TIME.get().to_owned())].into_iter()
            .chain(categories.iter().map(|c| (format!("{CATEGORY_PREFIX}{}", c.name), c.name.clone())));
        let updates = o.updates_tracker(&t.id);
        let keeps_dates = t.tracking.as_ref().is_some_and(|t| t.keeps.contains(&TrackingField::StartedAt) || t.keeps.contains(&TrackingField::FinishedAt));
        let question = Some(FormQuestion {
            title: t::settings::CLEAR_ALL_HISTORY.get().to_owned(),
            message: t::settings::clear_history_text(t.display_name()),
            button: t::settings::CLEAR_HISTORY.get().to_owned(),
        });
        let mut form = vec![
            section(t::settings_screen::APPEARANCE.get(), "", vec![
                with_illustrations(picker("theme", t::settings::THEME.get(), t.theme_override.clone().unwrap_or_default(), themes), |id| {
                    let shown = if id.is_empty() { &t.theme.dark } else { id };
                    Some(illustrations::theme(t.theme.variants.iter().find(|v| v.id == shown)))
                }).filter(|_| t.theme.variants.len() > 1 && !o.is_eink()),
                hours("lightTheme", t::settings::WHILE_ITS_LIGHT, false),
                hours("darkTheme", t::settings::WHILE_ITS_DARK, true),
                link("genreColors", t::settings::GENRE_MARKERS, SettingsLink::GenreColors, Some(colors.to_string()).filter(|_| colors > 0)).filter(|_| !o.is_eink()),
                link("tabs", t::settings::TAB_BAR, SettingsLink::Tabs, None),
                link("pages", t::settings::PAGES, SettingsLink::Pages, None),
            ]),
            section(t::settings::AFTER_FINISHING_A_CHAPTER.get(), &t::settings::saves_progress(t.display_name()), vec![
                switch("updatesTracker", &t::settings::update_tracker(t.display_name()), updates),
                choice!("addsWhenReading", t::settings::ADD_SERIES_YOU_READ.get(), o.for_tracker(&t.id).adds_when_reading(), UpdatePolicy).map(|r| FormRow { is_enabled: updates, ..r }),
                choice!("changesStatus", t::settings::CHANGE_STATUS.get(), o.for_tracker(&t.id).changes_status(), UpdatePolicy).map(|r| FormRow { is_enabled: updates, ..r }),
                switch("fillsDates", t::settings::FILL_IN_DATES.get(), o.for_tracker(&t.id).fills_dates()).filter(|_| keeps_dates),
            ].into_iter().filter(|_| t.tracking.is_some()).collect()),
            section(t::settings_screen::LIBRARY.get(), "", vec![
                link("categories", t::categories::CATEGORIES_AND_SHELVES, SettingsLink::Categories, Some(categories.len().to_string())).filter(|_| t.tracking.is_some()),
                picker("newSeries", t::settings::NEW_SERIES_GO_TO.get(), new_series, places).filter(|_| t.tracking.is_some() && !categories.is_empty()),
                link("groups", t::settings::PREFERRED_AND_HIDDEN_GROUPS, SettingsLink::Groups, None),
                link("unwanted", t::settings::HIDDEN_SERIES, SettingsLink::IgnoredSeries, Some(unwanted.to_string()).filter(|_| unwanted > 0)),
            ]),
            section("", t::settings::LINKS_NEW_TEXT.get(), vec![
                switch("linksNew", t::settings::LINKS_NEW.get(), o.for_tracker(&t.id).links_new_series()).filter(|_| !t.is_built_in && t.tracking.is_some()),
            ]),
        ];
        // The settings that the tracker defines.
        if !t.is_built_in {
            let manifest = self.manifest(&t.id)?;
            let values = self.tracker_setting_values(&manifest)?;
            form.extend(manifest.settings.iter().map(|group| section(&group.title, &group.footer, group.rows.iter().map(|r| {
                let (id, value) = (format!("{TRACKER_SETTING_PREFIX}{}", r.id), &values[&r.id]);
                match value.as_bool() {
                    Some(on) => switch(&id, &r.title, on),
                    None => picker(&id, &r.title, value.as_str().unwrap_or_default(), r.options.iter().map(|o| (o.id.clone(), o.title.clone()))),
                }
            }).collect())));
        }
        form.push(section("", "", vec![row("clearHistory", t::settings::CLEAR_READING_HISTORY.get(), FormControl::Action { is_destructive: true, question })]));
        form.retain(|s| !s.rows.is_empty());
        Ok(form)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use super::*;
    use crate::tests::Fixture;

    fn rows(form: &[FormSection]) -> Vec<FormRow> {
        form.iter().flat_map(|s| s.rows.clone()).collect()
    }

    #[test]
    fn some_settings_ask_for_something_first() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let requirement = |page, id: &str, is_on| {
            assert!(rows(&core.settings_form(page, None, String::new()).unwrap()).iter().any(|r| r.id == id));
            setting_requirement(id, &FormValue::Toggle { is_on })
        };
        assert_eq!(requirement(SettingsPage::Notifications, "notifiesChapters", true), SettingRequirement::Notifications);
        assert_eq!(requirement(SettingsPage::Notifications, "showsBadge", true), SettingRequirement::Notifications);
        assert_eq!(requirement(SettingsPage::Notifications, "notifiesChapters", false), SettingRequirement::Nothing);
        for is_on in [true, false] {
            assert!(matches!(requirement(SettingsPage::Privacy, "locks", is_on), SettingRequirement::Authentication { needs_lock, .. } if needs_lock == is_on), "it can always be turned off");
        }
    }

    /// Every setting can be changed by its id, and the form shows the new value.
    #[test]
    fn forms_and_options_agree() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let try_all = |form: &dyn Fn() -> Vec<FormSection>, change: &dyn Fn(String, FormValue)| {
            for row in rows(&form()) {
                let new = match &row.control {
                    FormControl::Switch { is_on: on, .. } => FormValue::Toggle { is_on: !on },
                    FormControl::Choice { value, options } => FormValue::Text { text: options.iter().find(|o| &o.value != value).unwrap().value.clone() },
                    FormControl::Slider { min, step, .. } => FormValue::Number { number: min + step },
                    FormControl::Stepper { min, .. } => FormValue::Number { number: f64::from(*min) },
                    FormControl::Color { .. } | FormControl::Action { .. } | FormControl::Link { .. } | FormControl::Page { .. } => continue,
                };
                // An earlier change may have hidden this row.
                if !rows(&form()).iter().any(|r| r.id == row.id) {
                    continue;
                }
                change(row.id.clone(), new);
                let now = rows(&form()).into_iter().find(|r| r.id == row.id).unwrap_or_else(|| panic!("{} is gone", row.id));
                assert_ne!(now.control, row.control, "{}", row.id);
            }
        };
        let tracker = || Some(crate::all_sources::BUILT_IN.to_owned());
        try_all(&|| core.settings_form(SettingsPage::Tracker, tracker(), String::new()).unwrap(), &|id, value| core.apply_setting(id, value, tracker()).unwrap());
        let options = core.app_options().unwrap();
        assert!(!options.updates_tracker(&tracker().unwrap()) && options.updates_tracker("another"));
        for page in [SettingsPage::General, SettingsPage::Appearance, SettingsPage::Library, SettingsPage::Privacy, SettingsPage::Downloads, SettingsPage::Notifications, SettingsPage::Backup, SettingsPage::Debug] {
            try_all(&|| core.settings_form(page, None, "a passcode".to_owned()).unwrap(), &|id, value| core.apply_setting(id, value, None).unwrap());
        }
        for scope in [crate::ReaderScope::All, crate::ReaderScope::Series { tracker: "test".to_owned(), id: "a".to_owned() }] {
            core.change_reader(crate::ReaderScope::All, "reset".to_owned(), FormValue::Toggle { is_on: true }).unwrap();
            for part in crate::ReaderSettingsPage::ALL {
                try_all(&|| core.reader_form(scope.clone(), ReaderMode::LongStrip, *part, None).unwrap(), &|id, value| core.change_reader(scope.clone(), id, value).unwrap());
            }
        }
        core.change_reader(crate::ReaderScope::All, "reset".to_owned(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(core.reader_options(crate::ReaderScope::All).unwrap(), ReaderOptions::default());
        core.reset_settings().unwrap();
        assert_eq!(core.app_options().unwrap(), AppOptions::default());
    }

    #[test]
    fn eink_screens_have_settings_of_their_own() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let ids = |page| rows(&core.settings_form(page, None, String::new()).unwrap()).iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let change = |id: &str, value| core.change_setting(id.to_owned(), value, None).unwrap();
        assert_eq!(ids(SettingsPage::Eink), ["eink"]);
        assert!(core.app_options().unwrap().asks_about_eink("ONYX", "Page"), "nobody was asked");
        change("eink", FormValue::Toggle { is_on: true });
        assert_eq!(ids(SettingsPage::Eink), ["eink", "textSize", "boldText", "fullRefresh", "pageContrast"]);
        assert!(!ids(SettingsPage::Appearance).iter().any(|id| id == "style" || id == "blackBackground"), "what does nothing then");
        for (id, value) in [("textSize", "1.3"), ("fullRefresh", "5")] {
            change(id, FormValue::Text { text: value.to_owned() });
        }
        change("boldText", FormValue::Toggle { is_on: true });
        change("pageContrast", FormValue::Number { number: 1.5 });
        change("eink", FormValue::Toggle { is_on: false });
        let o = core.app_options().unwrap();
        assert_eq!((o.text_size, o.full_refresh_pages, o.bold_text, o.page_contrast), (1.3, 5, true, 1.5));
        assert!(!o.asks_about_eink("ONYX", "Page"), "it was turned off");
        let new = AppOptions::default();
        assert!(new.asks_about_eink("HISENSE", "Hisense A9") && new.asks_about_eink("BOYUE", "Likebook P10"));
        assert!(!new.asks_about_eink("HISENSE", "Hisense H60") && !new.asks_about_eink("samsung", "SM-A515F"));
    }

    #[test]
    fn older_options_get_usual_values() {
        let old: AppOptions = serde_json::from_str(r#"{"start":"library","unknown":1}"#).unwrap();
        assert_eq!(old, AppOptions { start_tab: StartTab::Library, ..AppOptions::default() });
        let old: AppOptions = serde_json::from_str(r#"{"showsUnread":false,"removesReadDownloads":true}"#).unwrap();
        assert_eq!((old.unread_mark, old.after_reading), (UnreadMark::Off, AfterReading::Remove));
        let again: AppOptions = serde_json::from_value(json!(old)).unwrap();
        assert_eq!(again, old);
    }
}
