//! The list of settings screens, and the search in them.

use serde::{Deserialize, Serialize};

use crate::backup::account_import::IMPORTERS;
use crate::library::text_search::normalize_text;
use crate::settings::options::choices;
use crate::t;
use crate::texts::with_language;
use crate::{FormControl, FormRow, FormSection, ReaderMode, ReaderSettingsPage, ReaderScope, Result, SettingsPage, Vendetta};

choices! {
    SettingsScreen {
        /// The settings of one tracker. Its title is the tracker's name.
        #[default] Tracker = t::settings_screen::TRACKER,
        General = t::settings_screen::GENERAL,
        Appearance = t::settings_screen::APPEARANCE,
        Library = t::settings_screen::LIBRARY,
        Reader = t::settings_screen::READER,
        Sources = t::settings_screen::SOURCES,
        Comments = t::settings_screen::COMMENTS,
        Downloads = t::settings_screen::DOWNLOADS,
        Notifications = t::settings_screen::NOTIFICATIONS,
        Privacy = t::settings_screen::PRIVACY,
        Backup = t::settings_screen::BACKUP,
        Storage = t::settings_screen::STORAGE,
        About = t::settings_screen::ABOUT,
        /// The log, the demo, and what else helps with finding problems.
        Debug = t::settings_screen::DEBUG,
    }
}

#[uniffi::export]
impl SettingsScreen {
    /// The background color of the white icon.
    pub fn color(&self) -> String {
        match self {
            Self::General | Self::About | Self::Debug => "#8e8e93",
            Self::Tracker => "#5ac8fa",
            Self::Appearance => "#0a84ff",
            Self::Library => "#ff3b30",
            Self::Reader => "#30b350",
            Self::Sources => "#ff9500",
            Self::Comments => "#34aadc",
            Self::Downloads => "#30b0c7",
            Self::Notifications => "#ff2d55",
            Self::Privacy => "#5e5ce6",
            Self::Backup => "#af52de",
            Self::Storage => "#2aa5bd",
        }
        .to_owned()
    }
    /// The settings page of the core, or `None` if the apps implement the screen themselves.
    pub fn page(&self) -> Option<SettingsPage> {
        match self {
            Self::Tracker => Some(SettingsPage::Tracker),
            Self::General => Some(SettingsPage::General),
            Self::Appearance => Some(SettingsPage::Appearance),
            Self::Library => Some(SettingsPage::Library),
            Self::Privacy => Some(SettingsPage::Privacy),
            Self::Downloads => Some(SettingsPage::Downloads),
            Self::Notifications => Some(SettingsPage::Notifications),
            Self::Backup => Some(SettingsPage::Backup),
            Self::Debug => Some(SettingsPage::Debug),
            _ => None,
        }
    }
}

impl SettingsScreen {
    /// The settings on screens that the apps implement themselves, with search keywords.
    fn native_rows(self) -> Vec<(String, &'static str)> {
        let accounts = if self == Self::Backup { IMPORTERS } else { &[] };
        let accounts = accounts.iter().map(|importer| (t::import::from_app(importer.name()), "account library"));
        self.fixed_native_rows().iter().map(|(title, words)| (title.get().to_owned(), *words)).chain(accounts).collect()
    }
    fn fixed_native_rows(self) -> &'static [(crate::texts::Text, &'static str)] {
        match self {
            Self::Sources => &[
                (t::settings_menu::GET_SOURCES, "extensions install plugins mihon tachiyomi"),
                (t::settings_menu::SOURCE_REPOSITORIES, "extension add repo url"),
                (t::settings_menu::SOURCES, "pin hide turn off"),
                (t::settings_menu::LANGUAGES, ""),
                (t::settings_menu::SETTINGS_OF_A_SOURCE, "preferences"),
                (t::settings_menu::MOVE_SERIES, "migrate change source"),
                (t::settings_menu::SOURCE_UPDATES, "extension look for updates daily install them automatically"),
                (t::settings_menu::FILES, "cbz zip comics local import own"),
                (t::servers::SERVERS, "komga kavita suwayomi tachidesk own comics self-hosted address"),
            ],
            Self::Comments => &[(t::settings_menu::SHOW_COMMENTS_FROM, "comick provider talk discussion turn off")],
            Self::Backup => &[(t::settings_menu::BACK_UP_NOW, ""), (t::settings_menu::EXPORT_A_BACKUP, "save file"), (t::settings_menu::RESTORE_A_BACKUP, "import file"), (t::settings_menu::COPY_TO_A_FOLDER, "icloud drive files automatic"), (t::backup::BACKUP_SERVER, "webdav nextcloud owncloud nas cloud upload automatic copy"), (t::backup::BACKUP_PASSWORD, "encrypt encryption protect files"), (t::backup::EXPORT_FOR_MIHON, "tachiyomi tachibk fork switch app"), (t::settings_menu::IMPORT_FROM_ANOTHER_APP, "mihon tachiyomi aidoku paperback migrate tachibk")],
            Self::Storage => &[
                (t::settings_menu::CHAPTER_PAGES, "clear cache"),
                (t::settings_menu::COVERS, "clear cache images"),
                (t::settings_menu::LISTS_AND_SERIES, "clear cache"),
                (t::settings_menu::KEEP_PAGES_UP_TO, "cache size limit"),
                (t::settings_menu::CLEAR_WEBSITE_DATA, "cookies cloudflare checks"),
            ],
            Self::About => &[(t::settings_menu::VERSION, ""), (t::releases::CHECK, "new version upgrade download"), (t::releases::CHECK_AT_START, "new version upgrade automatic"), (t::community::JOIN_THE_DISCORD, "chat help support community feedback"), (t::settings_menu::LICENSES, "open source code used libraries"), (t::settings_menu::UPDATE_TRACKERS, "plugins"), (t::settings::REPORT_A_PROBLEM, "bug issue github error help"), (t::settings_menu::RESET_ALL_SETTINGS, "defaults")],
            _ => &[],
        }
    }
}

/// A group of settings screens.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsGroup {
    pub title: Option<String>,
    pub screens: Vec<SettingsScreen>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsSearchResult {
    pub screen: SettingsScreen,
    /// The page within the reader's settings.
    pub part: Option<ReaderSettingsPage>,
    /// The id of the row to scroll to, if the core describes the screen.
    pub row: Option<String>,
    pub title: String,
    /// The path to the setting, such as "Reader › Page Layout".
    pub path: String,
}

/// Other words for a setting, by its id. The reader's settings include the names that other apps use for them.
const KEYWORDS: &[(&str, &str)] = &[
    ("start", "launch home screen tab"),
    ("vibrates", "haptic feedback"),
    ("matureContent", "nsfw adult 18+ erotica"),
    ("blursMature", "nsfw adult 18+ censor hide covers"),
    ("theme", "dark light mode"),
    ("lightTheme", "day automatic"),
    ("darkTheme", "night automatic"),
    ("phoneColors", "material you monet wallpaper dynamic colors"),
    ("themes", "custom make create own colors colours"),
    ("tabs", "bottom bar navigation reorder move remove add history"),
    ("style", "look design buttons round square cards shape"),
    ("pages", "home sections reorder move remove add widgets script custom"),
    ("blackBackground", "amoled oled"),
    ("ownAccent", "color tint"),
    ("genreColors", "genre colours colors hide block tags"),
    ("unwanted", "hide block ignore blacklist filter types manga manhwa manhua words authors genres"),
    ("columns", "grid size"),
    ("columnsSideways", "grid size landscape"),
    ("chapterTitles", "spoilers names"),
    ("aheadOnMobile", "cellular wi-fi wifi data preload"),
    ("stripGap", "webtoon spacing"),
    ("appIcon", "launcher home screen"),
    ("eink", "e-reader e-ink epaper boox kindle kobo black white contrast bold text size full refresh flash ghosting"),
    ("titlesJapanese", "romaji names manga language"),
    ("titlesKorean", "romanized names manhwa language"),
    ("titlesChinese", "pinyin names manhua language"),
    ("dates", "time ago relative"),
    ("unreadMark", "badge count"),
    ("showsProgress", "bar line read seek slider"),
    ("log", "debug errors crash report problem bug"),
    ("sendsLog", "live stream server watch debug remote"),
    ("logs:everything", "verbose debug logging"),
    ("logs:networkRequests", "http traffic verbose debug"),
    ("logs:networkContents", "http headers body verbose debug"),
    ("logs:trackers", "sync verbose debug"),
    ("logs:sources", "extensions plugins console verbose debug"),
    ("logs:interface", "touches navigation verbose debug"),
    ("logs:database", "sql slow verbose debug"),
    ("logs:background", "jobs battery notifications verbose debug"),
    ("logs:frames", "fps lag slow stutter performance verbose debug"),
    ("showsTouches", "fingers taps pointer screenshot recording debug demo"),
    ("showsFrames", "fps lag slow stutter performance dropped debug"),
    ("showsPageNumber", "show count"),
    ("showsClock", "time battery"),
    ("stopsAtBreaks", "next pull infinite webtoon scroll"),
    ("disablesZoomOut", "pinch webtoon side margins padding lock"),
    ("cutsGaps", "gutter whitespace crop blank"),
    ("keepsZoom", "closer larger enlarge margins remember"),
    ("keepsDrawings", "gutter spread double pages split"),
    ("contrast", "filter color"),
    ("volumeKeys", "buttons invert"),
    ("iphoneVolumeKeys", "buttons invert"),
    ("doubleTapZooms", "double tap to zoom gesture"),
    ("ownBrightness", "custom brightness dim screen dark night"),
    ("darkenWhen", "night schedule time automatic evening"),
    ("keepsAwake", "sleep timeout lock always on"),
    ("showsBehindCamera", "cutout area notch punch hole dynamic island fullscreen"),
    ("readPoint", "finished mark percent credits"),
    ("readsPanels", "guided view comic"),
    ("pageTurn", "animation slide cover fade transition"),
    ("showsTimeLeft", "remaining minutes estimate"),
    ("hold", "long press tap actions gesture"),
    ("twoFingers", "gesture"),
    ("namesNotifications", "hide titles private mature"),
    ("showsBadge", "count unread"),
    ("hidesMatureReading", "private 18+"),
    ("keepsBookmarked", "downloads delete"),
    ("refreshesLibrary", "sync update"),
    ("libraryTap", "click cover open continue resume"),
    ("continuesInLibrary", "resume shelf last read"),
    ("changes", "undo journal history sent"),
    ("swipeLeft", "gesture mark read bookmark download"),
    ("swipeRight", "gesture mark read bookmark download"),
    ("ownLinks", "custom website search url address"),
    ("updatesTracker", "sync progress tracking"),
    ("addsWhenReading", "track automatically ask"),
    ("changesStatus", "completed finished reread on hold paused dropped"),
    ("linksNew", "sync match add automatically same series"),
    ("groups", "scanlator blacklist filter"),
    ("isPrivate", "incognito mode"),
    ("locks", "face id touch id passcode biometric security"),
    ("coversSwitcher", "secure screen blur"),
    ("clearHistory", "delete"),
    ("mode", "default viewer paged webtoon long strip direction"),
    ("pageTaps", "navigation layout paged"),
    ("stripTaps", "navigation layout webtoon"),
    ("spread", "double page dual book"),
    ("fit", "scale type zoom stretch smart fit start position"),
    ("padding", "webtoon side padding pinch zoom out width"),
    ("backupEvery", "automatic schedule"),
    ("downloadsOnMobile", "cellular wi-fi wifi offline"),
    ("downloadsAhead", "offline automatic"),
    ("notifiesChapters", "alerts push badge updates"),
    ("notifiesWhen", "quiet hours night do not disturb daily digest summary"),
    ("activity", "sync status refused waiting changes failed errors"),
    ("lastChecks", "why no notification alert missing background"),
    ("silentSeries", "why no notification alert missing muted quiet"),
    ("checksEvery", "background refresh interval battery"),
    ("checksOnlyWhenDue", "smart update schedule release battery data background"),
    ("afterReading", "delete remove offline downloads"),
    ("dim", "custom brightness filter color"),
    ("warmth", "custom night blue light filter color"),
    ("grayscale", "color filter grayscale"),
    ("inverts", "color filter negative inverted"),
    ("ahead", "preload prefetch amount pages"),
    ("rotation", "default rotation type lock landscape portrait"),
    ("stopAfter", "sleep timer auto scroll turn speed interval"),
    ("showsTurns", "always show chapter transition"),
    ("wide", "split rotate automatically zoom into images landscape double spread navigate pan invert page placement"),
    ("stripWide", "split rotate images landscape double spread"),
    ("splitsBackwards", "invert split page placement order"),
    ("coverAlone", "shift double pages offset"),
    ("cropsPages", "trim white margins edges"),
    ("cropsStrips", "trim white margins edges webtoon"),
    ("animatesTurns", "animate page transitions animation eink e-ink"),
    ("pageInvert", "invert tap zones"),
    ("stripInvert", "invert tap zones"),
    ("paddingUse", "landscape portrait webtoon side padding"),
    ("skipsRead", "skip chapters marked read duplicate"),
    ("skipsFiltered", "hidden bookmarked downloaded unread extras"),
    ("buttons", "toolbar bottom bar customize reorder"),
    ("backdrop", "color colour theme"),
    ("fullSize", "quality image high resolution downsample"),
];

#[uniffi::export]
impl Vendetta {
    /// The settings screens in groups. A tracker's screen isn't included, because it is opened from the tracker.
    pub fn settings_menu(&self) -> Vec<SettingsGroup> {
        use SettingsScreen::*;
        vec![
            SettingsGroup { title: Some(t::settings_menu::FOR_ALL_TRACKERS.get().to_owned()), screens: vec![General, Appearance, Library, Reader, Sources, Comments, Downloads, Notifications] },
            SettingsGroup { title: None, screens: vec![Privacy, Backup, Storage, Debug, About] },
        ]
    }

    /// Finds settings by name, options and keywords. `lock` is as in `settings_form`.
    pub fn search_settings(&self, text: String, tracker: Option<String>, lock: String) -> Result<Vec<SettingsSearchResult>> {
        let wanted = normalize_text(&text);
        let wanted: Vec<_> = wanted.split_whitespace().collect();
        if wanted.is_empty() {
            return Ok(vec![]);
        }
        // Matches in a name come before matches in options and keywords. English names are always searched too,
        // for users who only know those or can't read the app's language.
        let (mut named, mut others): (Vec<SettingsSearchResult>, Vec<SettingsSearchResult>) = (vec![], vec![]);
        let mut look = |(screen, part): (SettingsScreen, Option<ReaderSettingsPage>), row: Option<&str>, title: [&str; 2], place: [&[&str]; 2], more: &str| {
            let hit = SettingsSearchResult { screen, part, row: row.map(str::to_owned), title: title[0].to_owned(), path: place[0].join(" › ") };
            let (name, all) = (normalize_text(&title.join(" ")), normalize_text(&format!("{} {} {} {more}", title.join(" "), hit.path, place[1].join(" "))));
            // Words are matched from their start: "log" shouldn't find "catalog".
            let has = |text: &str| wanted.iter().all(|w| text.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(w)) || text.contains(&format!(" {w}")));
            // A screen can contain a row with the same name.
            if has(&all) && !named.contains(&hit) && !others.contains(&hit) {
                if has(&name) { named.push(hit) } else { others.push(hit) }
            }
        };
        let form = |screen: SettingsScreen| self.form_sections(screen, tracker.clone(), lock.clone());
        let choices = |row: &FormRow| match &row.control {
            FormControl::Choice { options, .. } => options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>().join(" "),
            _ => String::new(),
        };
        let name = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref()).map(|t| t.name);
        let own = name.map(|name| (SettingsScreen::Tracker, name));
        for (screen, called) in own.into_iter().chain(self.settings_menu().into_iter().flat_map(|g| g.screens).map(|s| (s, s.label()))) {
            let english = if screen == SettingsScreen::Tracker { called.clone() } else { with_language(Some("en"), || screen.label()) };
            look((screen, None), None, [&called, &english], [&[&called], &[]], "");
            // The form in both languages, which has the same rows.
            for ((part, section), (_, in_english)) in form(screen)?.iter().zip(&with_language(Some("en"), || form(screen))?) {
                let page = part.filter(|p| *p != ReaderSettingsPage::Main);
                let names = page.map(|p| [p.label(), with_language(Some("en"), || p.label())]);
                let place: Vec<_> = std::iter::once(called.as_str()).chain(names.iter().map(|n| n[0].as_str())).chain(section.title.as_deref()).collect();
                let english: Vec<_> = std::iter::once(english.as_str()).chain(names.iter().map(|n| n[1].as_str())).chain(in_english.title.as_deref()).collect();
                for (row, in_english) in section.rows.iter().zip(&in_english.rows).filter(|(r, _)| !r.label.is_empty()) {
                    // The result opens the page instead of the row that links to it.
                    if let FormControl::Page { part } = row.control {
                        look((screen, Some(part)), None, [&row.label, &in_english.label], [&place, &english], "");
                        continue;
                    }
                    let words = KEYWORDS.iter().find(|(id, _)| *id == row.id).map_or("", |(_, words)| words);
                    look((screen, page), Some(&row.id), [&row.label, &in_english.label], [&place, &english], &format!("{words} {} {}", choices(row), choices(in_english)));
                }
            }
            for ((title, words), (in_english, _)) in screen.native_rows().iter().zip(with_language(Some("en"), || screen.native_rows())) {
                look((screen, None), None, [title, &in_english], [&[&called], &[&english]], words);
            }
        }
        named.append(&mut others);
        Ok(named)
    }
}
impl Vendetta {
    /// The sections of a screen. Those of the reader include the page that they are on.
    fn form_sections(&self, screen: SettingsScreen, tracker: Option<String>, lock: String) -> Result<Vec<(Option<ReaderSettingsPage>, FormSection)>> {
        if screen != SettingsScreen::Reader {
            let form = screen.page().map(|page| self.settings_form(page, tracker, lock)).transpose()?;
            return Ok(form.into_iter().flatten().map(|section| (None, section)).collect());
        }
        let mut all = vec![];
        for part in ReaderSettingsPage::PAGES {
            all.extend(self.reader_form(ReaderScope::All, ReaderMode::Automatic, part, None)?.into_iter().map(|section| (Some(part), section)));
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use super::*;
    use crate::FormValue;
    use crate::tests::Fixture;

    #[test]
    fn finds_settings_by_what_people_call_them() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let find = |text: &str| core.search_settings(text.into(), None, "Face ID".into()).unwrap().into_iter().map(|h| h.title).collect::<Vec<_>>();
        assert_eq!(find("incognito"), ["Private Reading"]);
        assert_eq!(find("NSFW"), ["Show Mature Content"]);
        assert_eq!(find("log")[..2], ["Log", "Send the Log to a Computer"]);
        assert_eq!(find("kindle"), ["E-Ink", "Tap Zones", "Tap Zones"]);
        assert_eq!(find("crop strip")[0], "Crop Borders");
        assert_eq!(find("reader")[0], "Reader");
        assert!(find(" ").is_empty() && find("xyzzy").is_empty());
        let hit = &core.search_settings("scale".into(), None, "x".into()).unwrap()[0];
        assert_eq!((hit.path.as_str(), hit.part, hit.row.as_deref()), ("Reader › Page Layout", Some(ReaderSettingsPage::Pages), Some("fit")));
        let page = &core.search_settings("taps and gestures".into(), None, "x".into()).unwrap()[0];
        assert_eq!((page.part, page.row.as_deref()), (Some(ReaderSettingsPage::Taps), None), "straight to it");
        let json = |value: serde_json::Result<String>| value.unwrap();
        let known = json(serde_json::to_string(&core.app_options().unwrap())) + &json(serde_json::to_string(&core.reader_options(crate::ReaderScope::All).unwrap()));
        for (id, _) in KEYWORDS {
            let elsewhere = ["matureContent", "theme", "lightTheme", "darkTheme", "themes", "pages", "ownAccent", "groups", "clearHistory", "tabs", "unwanted", "updatesTracker", "addsWhenReading", "changesStatus", "linksNew", "appIcon", "doubleTapZooms", "changes", "showsTurns", "activity", "lastChecks", "silentSeries", "log"];
            assert!(elsewhere.contains(id) || id.starts_with("logs:") || known.contains(&format!("\"{id}\":")), "{id} is no setting");
        }
    }

    #[test]
    fn finds_the_reader_by_the_names_of_other_readers() {
        let core = Fixture::new().open();
        let missing: Vec<_> = [
            ("default reading mode", "mode"), ("default rotation type", "rotation"), ("double tap to zoom", "doubleTapZooms"), ("disable zoom out", "disablesZoomOut"), ("keep screen on", "keepsAwake"),
            ("show page number", "showsPageNumber"), ("background color", "backdrop"), ("animate page transitions", "animatesTurns"),
            ("skip chapters marked read", "skipsRead"), ("skip filtered chapters", "skipsFiltered"), ("always show chapter transition", "showsTurns"), ("tap zones", "pageTaps"), ("invert tap zones", "stripInvert"),
            ("scale type", "fit"), ("zoom start position", "fit"), ("crop borders", "cropsStrips"), ("automatically zoom into wide images", "wide"), ("split wide pages", "wide"),
            ("invert split page placement", "wide"), ("rotate wide pages", "stripWide"), ("side padding", "padding"), ("volume keys", "volumeKeys"),
            ("invert volume keys", "volumeKeys"), ("long tap", "hold"), ("custom brightness", "ownBrightness"), ("color filter", "warmth"), ("grayscale", "grayscale"),
            ("inverted", "inverts"), ("long strip", "mode"), ("webtoon", "padding"), ("double page", "spread"), ("auto scroll", "stopAfter"), ("preload", "ahead"),
        ].into_iter().filter(|(name, id)| {
            let hits = core.search_settings((*name).into(), None, "x".into()).unwrap();
            !hits.iter().any(|h| h.screen == SettingsScreen::Reader && h.row.as_deref() == Some(id))
        }).collect();
        assert_eq!(missing, []);
        // Tests use the form of Android, which doesn't have the iPhone's row.
        assert_eq!(["volumeKeys", "iphoneVolumeKeys"].map(|id| KEYWORDS.iter().find(|w| w.0 == id).unwrap().1), ["buttons invert"; 2]);
    }

    #[test]
    fn finds_settings_by_their_english_names_in_every_language() {
        let fixture = Fixture::new();
        let core = fixture.open();
        for (language, _) in crate::texts::languages() {
            let find = |text: &str| with_language(Some(language), || core.search_settings(text.into(), None, "x".into())).unwrap();
            for text in ["Lang", "language"] {
                let hit = &find(text)[0];
                assert_eq!((hit.screen, hit.row.as_deref()), (SettingsScreen::General, Some("language")), "{text} in {language}");
                assert_eq!(find(&hit.title)[0], *hit, "its own name in {language}");
            }
            assert_eq!(find("reader")[0].screen, SettingsScreen::Reader, "{language}");
            assert!(find("reader page").iter().any(|h| h.row.as_deref() == Some("fit")), "{language}");
            assert_eq!(find("kindle").iter().filter(|h| h.screen == SettingsScreen::Reader).count(), 2, "{language}");
            assert_eq!(find("get sources").len(), 1, "{language}");
        }
    }

    /// Writes `spec/settings.json`, from which `scripts/parity.ts` generates a readable list. It is generated from the forms
    /// themselves, so no setting can be missing. Settings that depend on the value of another one include that condition.
    #[test]
    fn lists_every_setting() {
        let fixture = Fixture::new();
        let tracking = json!({ "tracking": { "statuses": ["reading", "completed", "onHold", "dropped", "planned"], "keeps": ["startedAt"], "score": { "min": 1, "max": 10, "step": 1 } }, "name": "Your Tracker",
            "tabs": [{ "id": "first", "title": "The Tracker's First Page", "icon": "home", "page": { "id": "first" } }],
            "theme": { "light": "a", "dark": "b", "variants": [{ "id": "a", "name": "Each of the tracker's", "dark": false, "colors": {} }, { "id": "b", "name": "Each of your own", "dark": true, "colors": {} }] } });
        crate::tests::publish(&fixture.repository(), "1.0.0", &crate::tests::package_with("1.0.0", "export default {};", tracking));
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        core.set_series_ignored("test".into(), serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap(), true).unwrap();

        let screens: Vec<_> = std::iter::once(SettingsScreen::Tracker).chain(core.settings_menu().into_iter().flat_map(|g| g.screens)).map(|screen| {
            let form = || core.form_sections(screen, Some("test".into()), "Face ID or a passcode".into()).unwrap().into_iter().map(|(part, mut section)| {
                // Rows that open another page aren't settings.
                section.rows.retain(|r| !matches!(r.control, FormControl::Page { .. }));
                section.title = match part {
                    Some(part) if part != ReaderSettingsPage::Main => Some(std::iter::once(part.label()).chain(section.title).collect::<Vec<_>>().join(" › ")),
                    _ => section.title,
                };
                section
            }).collect::<Vec<_>>();
            let change = |id: &str, value: FormValue| match screen {
                SettingsScreen::Reader => core.change_reader(crate::ReaderScope::All, id.to_owned(), value).unwrap(),
                _ => core.apply_setting(id.to_owned(), value, Some("test".into())).unwrap(),
            };
            let usual = form();
            let mut sections: Vec<_> = usual.iter().map(|s| (s.title.clone(), s.footer.clone(), s.rows.iter().map(|r| (r.clone(), None::<String>)).collect::<Vec<_>>())).collect();
            for row in usual.iter().flat_map(|s| &s.rows) {
                // Every other value with its label, and the value that restores the default.
                let (others, back) = match &row.control {
                    FormControl::Switch { is_on: on, .. } => (vec![(FormValue::Toggle { is_on: !on }, if *on { "off" } else { "on" }.to_owned())], FormValue::Toggle { is_on: *on }),
                    FormControl::Choice { value, options } => (
                        options.iter().filter(|o| o.value != *value).map(|o| (FormValue::Text { text: o.value.clone() }, format!("“{}”", o.label))).collect(),
                        FormValue::Text { text: value.clone() },
                    ),
                    FormControl::Slider { min, max, value, .. } => (vec![(FormValue::Number { number: if value == min { *max } else { *min } }, "in use".to_owned())], FormValue::Number { number: *value }),
                    _ => continue,
                };
                let count = others.len();
                let mut found: Vec<(usize, FormRow, Vec<String>)> = vec![];
                for (value, name) in others {
                    change(&row.id, value);
                    for (place, section) in form().iter().enumerate() {
                        for new in section.rows.iter().filter(|new| sections[place].2.iter().all(|(r, _)| r.id != new.id)) {
                            match found.iter_mut().find(|(_, r, _)| r.id == new.id) {
                                Some((.., names)) => names.push(name.clone()),
                                None => found.push((place, new.clone(), vec![name.clone()])),
                            }
                        }
                    }
                }
                change(&row.id, back);
                for (place, new, names) in found {
                    let when = match &row.control {
                        FormControl::Choice { value, options } if count > 1 && names.len() == count => {
                            format!("isn't “{}”", options.iter().find(|o| o.value == *value).map_or("", |o| &o.label))
                        }
                        _ => format!("is {}", names.join(" or ")),
                    };
                    let known = &mut sections[place].2;
                    let after = known.iter().position(|(r, _)| r.id == row.id).map_or(known.len(), |n| n + 1);
                    known.insert(after, (new, Some(format!("{} {when}", row.label))));
                }
            }
            assert_eq!(form(), usual, "{screen:?} is as before");
            let sections: Vec<_> = sections.into_iter().filter(|(.., rows)| !rows.is_empty()).map(|(title, footer, rows)| {
                let rows: Vec<_> = rows.into_iter().map(|(row, when)| {
                    let (kind, usual, choices) = match &row.control {
                        FormControl::Switch { is_on: on, .. } => ("switch", if *on { "On" } else { "Off" }.to_owned(), vec![]),
                        FormControl::Choice { value, options } => {
                            let named = |v: &str| options.iter().find(|o| o.value == v).map(|o| o.label.clone()).unwrap_or_default();
                            ("choice", named(value), options.iter().map(|o| o.label.clone()).collect())
                        }
                        FormControl::Slider { text, .. } => ("slider", text.clone(), vec![]),
                        FormControl::Stepper { value, min, max } => ("number", value.to_string(), vec![format!("{min} to {max}")]),
                        FormControl::Color { .. } => ("colour", String::new(), vec![]),
                        FormControl::Action { .. } => ("button", String::new(), vec![]),
                        FormControl::Link { .. } | FormControl::Page { .. } => ("screen", String::new(), vec![]),
                    };
                    json!({ "id": row.id, "label": row.label, "kind": kind, "usual": usual, "choices": choices, "when": when, "only": (row.id == "volumeKeys").then_some("Android") })
                }).collect();
                json!({ "title": title, "footer": footer, "rows": rows })
            }).collect();
            json!({ "name": screen.label(), "sections": sections, "others": screen.native_rows().into_iter().map(|(name, _)| name).collect::<Vec<_>>() })
        }).collect();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../spec/settings.json");
        // The folder is missing when only the core was copied.
        if std::path::Path::new(file).with_file_name("features.json").exists() {
            std::fs::write(file, serde_json::to_string_pretty(&screens).unwrap() + "\n").unwrap();
        }
    }
}
