//! Which settings stand on which page.

use std::collections::HashMap;

use crate::error::{CoreError, Result};
use crate::settings::pictures;
use crate::settings::tabs::{self, TabContent};
use crate::t;
use crate::texts;
use crate::{Tracker, TrackingStatus, Vendetta};
use super::app::*;
use super::form::*;
use super::options::*;
use super::reader::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsPage {
    /// What is only for one tracker. Without one, it is empty.
    Tracker,
    General,
    Appearance,
    Library,
    Privacy,
    Downloads,
    Notifications,
    Backup,
}

/// What else has to be asked for again after a setting changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingEffect {
    Nothing,
    /// The trackers, with their themes.
    Trackers,
    /// What trackers sent.
    Pages,
    /// Both of them.
    Everything,
    /// What was read.
    History,
    /// The app has to open the core again, as a demo or no longer as one.
    Demo,
}

#[uniffi::export]
impl Vendetta {
    /// `lock` is what the device asks for, such as Face ID.
    pub fn settings_form(&self, page: SettingsPage, tracker: Option<String>, lock: String) -> Result<Vec<FormSection>> {
        let o = self.app_options()?;
        let tracker = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref());
        Ok(match page {
            SettingsPage::Tracker => tracker.map_or(Ok(vec![]), |t| self.tracker_settings(&o, &t))?,
            SettingsPage::General => self.general(&o, tracker.as_ref())?,
            SettingsPage::Appearance => appearance(&o, tracker.as_ref()),
            SettingsPage::Library => library(&o),
            SettingsPage::Privacy => privacy(&o, &lock),
            SettingsPage::Downloads => vec![section("", if cfg!(target_os = "android") { t::settings::CHAPTERS_DOWNLOAD_IN_THE_BACKGROUND_ONE.get() } else { t::settings::CHAPTERS_DOWNLOAD_WHILE_THE_APP_IS.get() }, vec![
                switch("downloadsOnMobile", t::settings::USE_MOBILE_DATA.get(), o.downloads_on_mobile),
                pick("downloadsAhead", t::settings::WHILE_READING_GET_THE_NEXT.get(), o.downloads_ahead, [0, 1, 3, 5, 10].map(|n: u64| (n.to_string(), if n == 0 { t::settings::OFF.into() } else { t::settings::chapters_count(n) }))),
                choice!("afterReading", t::settings::ONCE_A_CHAPTER_IS_READ.get(), o.after_reading, AfterReading),
                switch("keepsBookmarked", t::settings::ALWAYS_KEEP_BOOKMARKED_ONES.get(), o.keeps_bookmarked).filter(|_| o.after_reading != AfterReading::Keep),
            ])],
            SettingsPage::Notifications => vec![section("", t::settings::FOR_SERIES_THAT_YOURE_READING_THE.get(), vec![
                switch("notifiesChapters", t::settings::NEW_CHAPTERS.get(), o.notifies_chapters),
                switch("notifiesCaughtUp", t::settings::ONLY_WHEN_IM_CAUGHT_UP.get(), o.notifies_caught_up).filter(|_| o.notifies_chapters),
                switch("namesNotifications", t::settings::NAME_THE_SERIES.get(), o.names_notifications).filter(|_| o.notifies_chapters),
            ])],
            SettingsPage::Backup => vec![section(t::settings::AUTOMATIC_BACKUPS.get(), t::settings::MADE_WHEN_YOU_OPEN_THE_APP.get(), vec![
                choice!("backupEvery", t::settings::MAKE_A_BACKUP.get(), o.backup_every, BackupEvery),
                pick("backupsKept", t::settings::KEEP.get(), o.backups_kept, [3, 5, 10, 20].map(|n: u32| (n.to_string(), t::settings::last_count(n.into())))).filter(|_| o.backup_every != BackupEvery::Never),
            ])],
        })
    }
    /// The app itself asks who it is before it changes `locks`.
    pub fn change_setting(&self, id: String, value: FormValue, tracker: Option<String>) -> Result<SettingEffect> {
        let effect = match id.as_str() {
            "theme" => SettingEffect::Trackers,
            "matureContent" => SettingEffect::Pages,
            // The built-in tracker is named in it, and some trackers answer in it.
            "language" => SettingEffect::Everything,
            "clearHistory" => SettingEffect::History,
            // Nothing here changes.
            "demo" => return Ok(SettingEffect::Demo),
            // One of the tracker's own changes what its pages have.
            own if own.starts_with(OWN) => SettingEffect::Pages,
            _ => SettingEffect::Nothing,
        };
        self.apply_setting(id, value, tracker)?;
        Ok(effect)
    }
    /// Back to the usual values, except for which sources are pinned or off.
    pub fn reset_settings(&self) -> Result<()> {
        let o = self.app_options()?;
        self.set_app_options(AppOptions { library_filters: o.library_filters, library_views: o.library_views, pinned_sources: o.pinned_sources, hidden_sources: o.hidden_sources, source_languages: o.source_languages, ..AppOptions::default() })?;
        self.store_options(READER, &Reading::default())
    }
}

impl Vendetta {
    pub(crate) fn apply_setting(&self, id: String, value: FormValue, tracker: Option<String>) -> Result<()> {
        match (id.as_str(), value) {
            ("matureContent", FormValue::On { on }) => self.set_mature_content(on),
            ("theme", FormValue::Text { text }) => match tracker {
                Some(tracker) => self.set_theme(tracker, Some(text).filter(|t| !t.is_empty())),
                None => Ok(()),
            },
            (id, value) if id.starts_with(OWN) => match tracker {
                Some(tracker) => self.choose_setting(&tracker, &id[OWN.len()..], value.json()),
                None => Ok(()),
            },
            ("updatesTracker", FormValue::On { on }) => match tracker {
                Some(tracker) => self.change_tracker_options(&tracker, |o| o.updates_tracker = Some(on)),
                None => Ok(()),
            },
            ("addsWhenReading", FormValue::On { on }) => match tracker {
                Some(tracker) => self.change_tracker_options(&tracker, |o| o.adds_when_reading = Some(on)),
                None => Ok(()),
            },
            ("clearHistory", _) => match tracker {
                Some(tracker) => self.forget_history(tracker, None, None).map(drop),
                None => Ok(()),
            },
            // Starts with what it was.
            ("ownAccent", FormValue::On { on }) => {
                let theme = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref()).map(|t| (t.theme_override.unwrap_or(t.theme.dark), t.theme.variants));
                let primary = theme.and_then(|(id, variants)| variants.into_iter().find(|v| v.id == id)?.colors.get("primary").cloned());
                let accent = on.then(|| primary.unwrap_or_else(|| "#3b82f6".to_owned()));
                self.set_app_options(AppOptions { accent, ..self.app_options()? })
            }
            // Choices come back as text.
            (id @ ("columns" | "columnsSideways" | "lockDelay" | "backupsKept" | "downloadsAhead"), FormValue::Text { text }) => {
                let number = text.parse().map_err(CoreError::internal)?;
                self.set_app_options(changed(&self.app_options()?, id, FormValue::Number { number })?)
            }
            ("oldestFirst", FormValue::Text { text }) => self.set_app_options(AppOptions { oldest_first: text == "true", ..self.app_options()? }),
            ("language", FormValue::Text { text }) => self.set_app_options(AppOptions { language: Some(text).filter(|t| texts::is_known(t)), ..self.app_options()? }),
            ("style", FormValue::Text { text }) => self.set_app_options(AppOptions { style: Some(text).filter(|t| !t.is_empty()), ..self.app_options()? }),
            ("libraryStatus", FormValue::Text { text }) if text.is_empty() => self.set_app_options(AppOptions { library_status: None, ..self.app_options()? }),
            (id, value) => self.set_app_options(changed(&self.app_options()?, id, value)?),
        }
    }
}

pub(crate) fn appearance(o: &AppOptions, tracker: Option<&Tracker>) -> Vec<FormSection> {
    let mut form = vec![section(t::settings::COLOURS.get(), "", vec![
        switch("blackBackground", t::settings::PURE_BLACK_IN_DARK_THEMES.get(), o.black_background),
        switch("ownAccent", t::settings::OWN_ACCENT_COLOUR.get(), o.accent.is_some()),
        o.accent.clone().and_then(|value| row("accent", t::settings::ACCENT.get(), FormControl::Color { value })),
        row("themes", t::settings::YOUR_THEMES.get(), FormControl::Link { destination: SettingsLink::Themes, detail: None }).filter(|_| tracker.is_some()),
    ])];
    let usual = crate::style_named(vec![tracker.and_then(|t| t.theme.style.clone())]);
    let styles = std::iter::once((String::new(), t::settings::automatic_with(&usual.name))).chain(crate::styles().into_iter().map(|s| (s.id, s.name)));
    form.push(section(t::settings::SHAPES.get(), t::settings::HOW_BUTTONS_CARDS_AND_HEADINGS_ARE.get(), vec![
        draw(pick("style", t::settings::STYLE.get(), o.style.clone().unwrap_or_default(), styles), |id| {
            Some(pictures::style(&if id.is_empty() { usual.clone() } else { crate::style_named(vec![Some(id.to_owned())]) }))
        }),
        drawn::<Corners>(choice!("corners", t::settings::CORNERS.get(), o.corners, Corners)),
    ]));
    let columns = |most: u32| std::iter::once(("0".to_owned(), t::settings::AUTOMATIC.get().to_owned())).chain((2..=most).map(|n| (n.to_string(), n.to_string())));
    form.push(section(t::settings::COVERS.get(), t::settings::COLUMNS_ARE_HOW_MANY_COVERS_STAND.get(), vec![
        draw(pick("columns", t::settings::COLUMNS.get(), o.columns, columns(6)), |n| Some(pictures::columns(n.parse().ok()?))),
        pick("columnsSideways", t::settings::COLUMNS_SIDEWAYS.get(), o.columns_sideways, columns(12)),
        switch("titlesBelowCovers", t::settings::TITLES_IN_GRIDS.get(), o.titles_below_covers),
        switch("marksTracked", t::settings::MARK_SERIES_IN_YOUR_LIBRARY.get(), o.marks_tracked),
    ]));
    form.push(section("", "", vec![
        choice!("dates", t::settings::RELEASE_DATES.get(), o.dates, DateStyle),
        row("appIcon", t::settings::APP_ICON.get(), FormControl::Link { destination: SettingsLink::AppIcon, detail: None }),
    ]));
    form
}

pub(crate) fn privacy(o: &AppOptions, lock: &str) -> Vec<FormSection> {
    let delays = [(0, t::settings::RIGHT_AWAY.into()), (60, t::settings::minutes(1)), (300, t::settings::minutes(5)), (900, t::settings::minutes(15)), (3600, t::settings::hours(1))];
    vec![
        section("", "", vec![
            switch("locks", &t::settings::lock_with(lock), o.locks),
            pick("lockDelay", t::settings::LOCK_AFTER.get(), o.lock_delay, delays.map(|(s, l)| (s.to_string(), l.to_owned()))).filter(|_| o.locks),
            switch("coversSwitcher", t::settings::HIDE_IN_THE_APP_SWITCHER.get(), o.covers_switcher),
        ]),
        section("", t::settings::WHAT_YOU_READ_THEN_LEAVES_NO.get(), vec![
            switch("isPrivate", t::settings::PRIVATE_READING.get(), o.is_private),
            switch("hidesMatureReading", t::settings::ALWAYS_FOR_MATURE_SERIES.get(), o.hides_mature_reading).filter(|_| !o.is_private),
        ]),
    ]
}

pub(crate) fn library(o: &AppOptions) -> Vec<FormSection> {
    let statuses = std::iter::once((String::new(), t::settings::ALL.get().to_owned())).chain(TrackingStatus::ALL.iter().map(|s| (stored(s), s.label())));
    let orders = [("false", t::settings::NEWEST_FIRST.get()), ("true", t::settings::OLDEST_FIRST.get())].map(|(v, l)| (v.to_owned(), l.to_owned()));
    vec![
        section(t::settings::LIBRARY.get(), "", vec![
            pick("libraryStatus", t::settings::LIBRARY_OPENS_ON.get(), o.library_status.map(|s| stored(&s)).unwrap_or_default(), statuses),
            choice!("unreadMark", t::settings::UNREAD_CHAPTERS_ON_COVERS.get(), o.unread_mark, UnreadMark),
            switch("showsProgress", t::settings::PROGRESS_ON_COVERS.get(), o.shows_progress),
            switch("refreshesLibrary", t::settings::REFRESH_WHEN_OPENING_THE_APP.get(), o.refreshes_library),
        ]),
        section(t::settings::CHAPTERS.get(), "", vec![
            pick("oldestFirst", t::settings::ORDER.get(), o.oldest_first, orders),
            switch("showsMissing", t::settings::MARK_MISSING_CHAPTERS.get(), o.shows_missing),
            choice!("chapterTitles", t::settings::CHAPTER_TITLES.get(), o.chapter_titles, ChapterTitles),
            switch("showsGroups", t::settings::SHOW_GROUPS.get(), o.shows_groups),
        ]),
    ]
}

impl Vendetta {
    pub(crate) fn general(&self, o: &AppOptions, tracker: Option<&Tracker>) -> Result<Vec<FormSection>> {
        let bar = tracker.map(|t| tabs::bar(o, t));
        let shown = |t: StartTab| match (&bar, t) {
            (Some(bar), StartTab::Library) => bar.iter().any(|b| b.is_shown && b.content == TabContent::Library),
            (Some(bar), StartTab::Search) => bar.iter().any(|b| b.is_shown && b.content == TabContent::Search),
            _ => true,
        };
        let start = if shown(o.start) { o.start } else { StartTab::First };
        let first = bar.as_ref().and_then(|b| b.iter().find(|b| b.is_shown)).map_or(StartTab::First.label(), |t| t.title.clone());
        let tabs = StartTab::ALL.iter().filter(|t| shown(**t)).map(|t| (stored(t), if *t == StartTab::First { first.clone() } else { t.label() }));
        let shows_mature = self.mature_content()?;
        let language = o.language.clone().filter(|l| texts::is_known(l)).unwrap_or_default();
        let languages = [(String::new(), t::settings::LANGUAGE_AUTOMATIC.into())].into_iter().chain(texts::languages().into_iter().map(|(id, name)| (id.to_owned(), name.to_owned())));
        Ok(vec![
            section("", "", vec![pick("language", t::settings::LANGUAGE.get(), language, languages)]),
            section("", t::settings::LINKS_THAT_OPEN_OUTSIDE_GO_TO.get(), vec![
                pick("start", t::settings::OPEN_ON.get(), stored(&start), tabs),
                switch("opensLinksInside", t::settings::OPEN_LINKS_INSIDE_THE_APP.get(), o.opens_links_inside),
                switch("vibrates", t::settings::VIBRATIONS.get(), o.vibrates),
            ]),
            section(t::settings::CONTENT.get(), t::settings::INCLUDES_SERIES_THAT_TRACKERS_RATE_AS.get(), vec![
                switch("matureContent", t::settings::SHOW_MATURE_CONTENT.get(), shows_mature),
                // Their own pages always show them.
                switch("blursMature", t::settings::BLUR_MATURE_COVERS.get(), o.blurs_mature).filter(|_| shows_mature),
            ]),
            section(t::demo::DEMO.get(), if self.demo { t::demo::LEAVE_TEXT.get() } else { t::demo::START_TEXT.get() }, vec![
                row("demo", if self.demo { t::demo::LEAVE.get() } else { t::demo::START.get() }, FormControl::Action { destructive: false, question: None }),
            ]),
        ])
    }

    /// Everything that is only for one tracker, so that nobody has to guess it elsewhere.
    fn tracker_settings(&self, o: &AppOptions, t: &Tracker) -> Result<Vec<FormSection>> {
        let link = |id: &str, label: crate::texts::Text, destination: SettingsLink, detail: Option<String>| row(id, label.get(), FormControl::Link { destination, detail });
        let themes = std::iter::once((String::new(), t::settings::AUTOMATIC.get().to_owned())).chain(t.theme.variants.iter().map(|v| (v.id.clone(), v.name.clone())));
        let colors = o.genre_colors.get(&t.id).map_or(0, HashMap::len);
        let unwanted = self.unwanted_series(t.id.clone())?.len();
        let categories = self.categories(t.id.clone())?.len().to_string();
        let updates = o.updates(&t.id);
        let question = Some(FormQuestion {
            title: t::settings::CLEAR_ALL_HISTORY.get().to_owned(),
            message: t::settings::clear_history_text(t.site()),
            button: t::settings::CLEAR_HISTORY.get().to_owned(),
        });
        let mut form = vec![
            section(t::settings_screen::APPEARANCE.get(), "", vec![
                draw(pick("theme", t::settings::THEME.get(), t.theme_override.clone().unwrap_or_default(), themes), |id| {
                    let shown = if id.is_empty() { &t.theme.dark } else { id };
                    Some(pictures::theme(t.theme.variants.iter().find(|v| v.id == shown)))
                }).filter(|_| t.theme.variants.len() > 1),
                link("genreColors", t::settings::GENRES, SettingsLink::GenreColors, Some(colors.to_string()).filter(|_| colors > 0)),
                link("tabs", t::settings::TAB_BAR, SettingsLink::Tabs, None),
                link("pages", t::settings::PAGES, SettingsLink::Pages, None),
            ]),
            section(t::settings::AFTER_FINISHING_A_CHAPTER.get(), &t::settings::saves_progress(t.site()), vec![
                switch("updatesTracker", &t::settings::update_tracker(t.site()), updates),
                switch("addsWhenReading", t::settings::ADD_SERIES_YOU_READ.get(), o.of(&t.id).adds_when_reading.unwrap_or(false)).map(|r| FormRow { enabled: updates, ..r }),
            ].into_iter().filter(|_| t.tracking.is_some()).collect()),
            section(t::settings_screen::LIBRARY.get(), if unwanted > 0 { t::settings::HIDDEN_WITH_HIDE_THIS_SERIES_IN.get() } else { "" }, vec![
                link("categories", t::settings::CATEGORIES, SettingsLink::Categories, Some(categories)).filter(|_| t.tracking.is_some()),
                link("groups", t::settings::PREFERRED_AND_HIDDEN_GROUPS, SettingsLink::Groups, None),
                link("unwanted", t::settings::HIDDEN_SERIES, SettingsLink::Unwanted, Some(unwanted.to_string())).filter(|_| unwanted > 0),
            ]),
        ];
        // What the tracker itself lets one choose.
        if !t.is_built_in {
            let manifest = self.manifest(&t.id)?;
            let values = self.own_settings(&manifest)?;
            form.extend(manifest.settings.iter().map(|group| section(&group.title, &group.footer, group.rows.iter().map(|r| {
                let (id, value) = (format!("{OWN}{}", r.id), &values[&r.id]);
                match value.as_bool() {
                    Some(on) => switch(&id, &r.title, on),
                    None => pick(&id, &r.title, value.as_str().unwrap_or_default(), r.options.iter().map(|o| (o.id.clone(), o.title.clone()))),
                }
            }).collect())));
        }
        form.push(section("", "", vec![row("clearHistory", t::settings::CLEAR_READING_HISTORY.get(), FormControl::Action { destructive: true, question })]));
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

    /// Every row can be changed under the name it has, and shows the change.
    #[test]
    fn forms_and_options_agree() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let try_all = |form: &dyn Fn() -> Vec<FormSection>, change: &dyn Fn(String, FormValue)| {
            for row in rows(&form()) {
                let new = match &row.control {
                    FormControl::Switch { on } => FormValue::On { on: !on },
                    FormControl::Choice { value, options } => FormValue::Text { text: options.iter().find(|o| &o.value != value).unwrap().value.clone() },
                    FormControl::Slider { min, step, .. } => FormValue::Number { number: min + step },
                    FormControl::Stepper { min, .. } => FormValue::Number { number: f64::from(*min) },
                    FormControl::Color { .. } | FormControl::Action { .. } | FormControl::Link { .. } => continue,
                };
                // An earlier change may have taken it away.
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
        assert!(!options.updates(&tracker().unwrap()) && options.updates("another"));
        for page in [SettingsPage::General, SettingsPage::Appearance, SettingsPage::Library, SettingsPage::Privacy, SettingsPage::Downloads, SettingsPage::Notifications, SettingsPage::Backup] {
            try_all(&|| core.settings_form(page, None, "a passcode".to_owned()).unwrap(), &|id, value| core.apply_setting(id, value, None).unwrap());
        }
        for series in [None, Some("a".to_owned())] {
            core.change_reader(None, "reset".to_owned(), FormValue::On { on: true }).unwrap();
            try_all(&|| core.reader_form(series.clone(), ReaderMode::Strip).unwrap(), &|id, value| core.change_reader(series.clone(), id, value).unwrap());
        }
        core.change_reader(None, "reset".to_owned(), FormValue::On { on: true }).unwrap();
        assert_eq!(core.reader_options(None).unwrap(), ReaderOptions::default());
        core.reset_settings().unwrap();
        assert_eq!(core.app_options().unwrap(), AppOptions::default());
    }

    #[test]
    fn older_options_get_usual_values() {
        let old: AppOptions = serde_json::from_str(r#"{"start":"library","unknown":1}"#).unwrap();
        assert_eq!(old, AppOptions { start: StartTab::Library, ..AppOptions::default() });
        let old: AppOptions = serde_json::from_str(r#"{"showsUnread":false,"removesReadDownloads":true}"#).unwrap();
        assert_eq!((old.unread_mark, old.after_reading), (UnreadMark::Off, AfterReading::Remove));
        let again: AppOptions = serde_json::from_value(json!(old)).unwrap();
        assert_eq!(again, old);
    }
}
