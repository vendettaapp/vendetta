//! The list of settings screens, and finding a setting in all of them.

use serde::{Deserialize, Serialize};

use crate::library::searching::plain;
use crate::settings::options::choices;
use crate::t;
use crate::texts::speaking;
use crate::{FormControl, FormRow, FormSection, ReaderMode, Result, SettingsPage, Vendetta};

choices! {
    SettingsScreen {
        /// What is only for one tracker. It goes by the name of that.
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
    }
}

#[uniffi::export]
impl SettingsScreen {
    /// Behind its icon, which is white.
    pub fn color(&self) -> String {
        match self {
            Self::General | Self::About => "#8e8e93",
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
    /// The form that the core describes, for those that have one.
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
            _ => None,
        }
    }
}

impl SettingsScreen {
    /// What is on the screens that each app draws itself, with other words for it.
    fn rows(self) -> &'static [(crate::texts::Text, &'static str)] {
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
                (t::settings_menu::KOMGA, "server own comics self-hosted"),
                (t::settings_menu::SUWAYOMI_SERVER, "tachidesk"),
            ],
            Self::Comments => &[(t::settings_menu::SHOW_COMMENTS_FROM, "comick provider talk discussion turn off")],
            Self::Backup => &[(t::settings_menu::BACK_UP_NOW, ""), (t::settings_menu::EXPORT_A_BACKUP, "save file"), (t::settings_menu::RESTORE_A_BACKUP, "import file"), (t::settings_menu::COPY_TO_A_FOLDER, "icloud drive files automatic"), (t::settings_menu::IMPORT_FROM_ANOTHER_APP, "mihon tachiyomi aidoku paperback migrate tachibk")],
            Self::Storage => &[
                (t::settings_menu::CHAPTER_PAGES, "clear cache"),
                (t::settings_menu::COVERS, "clear cache images"),
                (t::settings_menu::LISTS_AND_SERIES, "clear cache"),
                (t::settings_menu::KEEP_PAGES_UP_TO, "cache size limit"),
                (t::settings_menu::CLEAR_WEBSITE_DATA, "cookies cloudflare checks"),
            ],
            Self::About => &[(t::settings_menu::VERSION, ""), (t::releases::CHECK, "new version upgrade download"), (t::releases::CHECK_AT_START, "new version upgrade automatic"), (t::community::JOIN_THE_DISCORD, "chat help support community feedback"), (t::settings_menu::LICENCES, "open source code used libraries"), (t::settings_menu::UPDATE_TRACKERS, "plugins"), (t::settings_menu::LOG, "debug errors"), (t::settings_menu::RESET_ALL_SETTINGS, "defaults")],
            _ => &[],
        }
    }
}

/// Screens that belong together.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsGroup {
    pub title: Option<String>,
    pub screens: Vec<SettingsScreen>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsHit {
    pub screen: SettingsScreen,
    /// The row to show there, if it is one of a form.
    pub row: Option<String>,
    pub title: String,
    /// Where it is, such as "Reader › Pages".
    pub place: String,
}

/// What people may call a setting, by its id.
const WORDS: &[(&str, &str)] = &[
    ("start", "launch home screen tab"),
    ("vibrates", "haptic feedback"),
    ("matureContent", "nsfw adult 18+ erotica"),
    ("blursMature", "nsfw adult 18+ censor hide covers"),
    ("theme", "dark light mode"),
    ("themes", "custom make create own colors colours"),
    ("tabs", "bottom bar navigation reorder move remove add history"),
    ("style", "look design buttons round square cards shape"),
    ("pages", "home sections reorder move remove add widgets script custom"),
    ("blackBackground", "amoled oled"),
    ("ownAccent", "color tint"),
    ("genreColors", "genre colours colors hide block tags"),
    ("columns", "grid size"),
    ("columnsSideways", "grid size landscape"),
    ("chapterTitles", "spoilers names"),
    ("aheadOnMobile", "cellular wi-fi wifi data preload"),
    ("stripGap", "webtoon spacing"),
    ("appIcon", "launcher home screen"),
    ("dates", "time ago relative"),
    ("unreadMark", "badge count"),
    ("showsProgress", "bar line read"),
    ("showsClock", "time battery"),
    ("cutsGaps", "gutter whitespace crop blank"),
    ("contrast", "filter color"),
    ("volumeKeys", "buttons"),
    ("namesNotifications", "hide titles private"),
    ("hidesMatureReading", "private 18+"),
    ("keepsBookmarked", "downloads delete"),
    ("refreshesLibrary", "sync update"),
    ("updatesTracker", "sync progress tracking"),
    ("groups", "scanlator blacklist filter"),
    ("isPrivate", "incognito mode"),
    ("locks", "face id touch id passcode biometric security"),
    ("coversSwitcher", "secure screen blur"),
    ("clearHistory", "delete"),
    ("mode", "webtoon long strip direction"),
    ("pageTaps", "navigation layout"),
    ("stripTaps", "navigation layout"),
    ("spread", "double page dual"),
    ("fit", "scale type zoom"),
    ("padding", "webtoon side padding"),
    ("backupEvery", "automatic schedule"),
    ("downloadsOnMobile", "cellular wi-fi wifi offline"),
    ("downloadsAhead", "offline automatic"),
    ("notifiesChapters", "alerts push badge updates"),
    ("afterReading", "delete remove offline downloads"),
    ("dim", "brightness filter color"),
    ("warmth", "night blue light filter color"),
    ("grayscale", "color filter"),
    ("inverts", "color filter negative"),
    ("ahead", "preload prefetch"),
    ("rotation", "lock landscape portrait"),
    ("keepsAwake", "sleep"),
    ("pageSeconds", "auto turn"),
    ("scrollSpeed", "auto scroll"),
    ("stopAfter", "sleep timer auto scroll turn"),
    ("showsTurns", "transition"),
];

#[uniffi::export]
impl Vendetta {
    /// The screens in groups, as the settings list them. That of a tracker isn't here, because it is behind the tracker itself.
    pub fn settings_menu(&self) -> Vec<SettingsGroup> {
        use SettingsScreen::*;
        vec![
            SettingsGroup { title: Some(t::settings_menu::FOR_ALL_TRACKERS.get().to_owned()), screens: vec![General, Appearance, Library, Reader, Sources, Comments, Downloads, Notifications] },
            SettingsGroup { title: None, screens: vec![Privacy, Backup, Storage, About] },
        ]
    }

    /// Finds settings by their names, their choices, and what others call them. `lock` is as in `settings_form`.
    pub fn search_settings(&self, text: String, tracker: Option<String>, lock: String) -> Result<Vec<SettingsHit>> {
        let wanted = plain(&text);
        let wanted: Vec<_> = wanted.split_whitespace().collect();
        if wanted.is_empty() {
            return Ok(vec![]);
        }
        // Matches in a name come before those in what else belongs to a setting. Everything has its English name as well,
        // for who doesn't know it in the language of the app, or can't read that.
        let (mut named, mut others): (Vec<SettingsHit>, Vec<SettingsHit>) = (vec![], vec![]);
        let mut look = |screen: SettingsScreen, row: Option<&str>, title: [&str; 2], place: [&[&str]; 2], more: &str| {
            let hit = SettingsHit { screen, row: row.map(str::to_owned), title: title[0].to_owned(), place: place[0].join(" › ") };
            let (name, all) = (plain(&title.join(" ")), plain(&format!("{} {} {} {more}", title.join(" "), hit.place, place[1].join(" "))));
            // Parts of words only count from their start: "log" shouldn't find "catalogue".
            let has = |text: &str| wanted.iter().all(|w| text.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(w)) || text.contains(&format!(" {w}")));
            // A screen may have a row that is called like the screen.
            if has(&all) && !named.contains(&hit) && !others.contains(&hit) {
                if has(&name) { named.push(hit) } else { others.push(hit) }
            }
        };
        let form = |screen: SettingsScreen| -> Result<Vec<FormSection>> {
            match screen.page() {
                Some(page) => self.settings_form(page, tracker.clone(), lock.clone()),
                None if screen == SettingsScreen::Reader => self.reader_form(None, ReaderMode::Automatic),
                None => Ok(vec![]),
            }
        };
        let choices = |row: &FormRow| match &row.control {
            FormControl::Choice { options, .. } => options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>().join(" "),
            _ => String::new(),
        };
        let name = self.trackers()?.into_iter().find(|t| Some(&t.id) == tracker.as_ref()).map(|t| t.name);
        let own = name.map(|name| (SettingsScreen::Tracker, name));
        for (screen, called) in own.into_iter().chain(self.settings_menu().into_iter().flat_map(|g| g.screens).map(|s| (s, s.label()))) {
            let english = if screen == SettingsScreen::Tracker { called.clone() } else { speaking(Some("en"), || screen.label()) };
            look(screen, None, [&called, &english], [&[&called], &[]], "");
            // The same form twice, so they have the same rows.
            for (section, in_english) in form(screen)?.iter().zip(&speaking(Some("en"), || form(screen))?) {
                let place: Vec<_> = std::iter::once(called.as_str()).chain(section.title.as_deref()).collect();
                let english: Vec<_> = std::iter::once(english.as_str()).chain(in_english.title.as_deref()).collect();
                for (row, in_english) in section.rows.iter().zip(&in_english.rows).filter(|(r, _)| !r.label.is_empty()) {
                    let words = WORDS.iter().find(|(id, _)| *id == row.id).map_or("", |(_, words)| words);
                    look(screen, Some(&row.id), [&row.label, &in_english.label], [&place, &english], &format!("{words} {} {}", choices(row), choices(in_english)));
                }
            }
            for (title, words) in screen.rows() {
                look(screen, None, [title.get(), title.english()], [&[&called], &[&english]], words);
            }
        }
        named.append(&mut others);
        Ok(named)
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
        assert_eq!(find("log"), ["Log"]);
        assert_eq!(find("kindle"), ["Tap Zones", "Tap Zones"]);
        assert_eq!(find("crop strips")[0], "Crop Borders");
        assert_eq!(find("reader")[0], "Reader");
        assert!(find(" ").is_empty() && find("xyzzy").is_empty());
        let hit = &core.search_settings("scale".into(), None, "x".into()).unwrap()[0];
        assert_eq!((hit.place.as_str(), hit.row.as_deref()), ("Reader › Pages", Some("fit")));
        for (id, _) in WORDS {
            let known = format!("{:?}{:?}", core.app_options().unwrap(), core.reader_options(None).unwrap());
            let snake: String = id.chars().flat_map(|c| if c.is_uppercase() { vec!['_', c.to_ascii_lowercase()] } else { vec![c] }).collect();
            let elsewhere = ["matureContent", "theme", "themes", "ownAccent", "groups", "clearHistory", "tabs", "updatesTracker", "appIcon"];
            assert!(elsewhere.contains(id) || known.contains(&snake), "{id} is no setting");
        }
    }

    #[test]
    fn finds_settings_by_their_english_names_in_every_language() {
        let fixture = Fixture::new();
        let core = fixture.open();
        for (language, _) in crate::texts::languages() {
            let find = |text: &str| speaking(Some(language), || core.search_settings(text.into(), None, "x".into())).unwrap();
            for text in ["Lang", "language"] {
                let hit = &find(text)[0];
                assert_eq!((hit.screen, hit.row.as_deref()), (SettingsScreen::General, Some("language")), "{text} in {language}");
                assert_eq!(find(&hit.title)[0], *hit, "its own name in {language}");
            }
            assert_eq!(find("reader")[0].screen, SettingsScreen::Reader, "{language}");
            assert!(find("reader pages").iter().any(|h| h.row.as_deref() == Some("fit")), "{language}");
            assert!(find("kindle").iter().all(|h| h.screen == SettingsScreen::Reader) && !find("kindle").is_empty(), "{language}");
            assert_eq!(find("get sources").len(), 1, "{language}");
        }
    }

    /// Writes `spec/settings.json`, which `scripts/parity.ts` turns into a list for people. It is made from the forms
    /// themselves, so no setting can be missing. Those that only show when another has a certain value say so.
    #[test]
    fn lists_every_setting() {
        let fixture = Fixture::new();
        let tracking = json!({ "tracking": { "statuses": ["reading", "completed", "onHold", "dropped", "planned"], "score": { "min": 1, "max": 10, "step": 1 } }, "name": "Your Tracker",
            "tabs": [{ "id": "first", "title": "The Tracker's First Page", "icon": "home", "page": { "id": "first" } }],
            "theme": { "light": "a", "dark": "b", "variants": [{ "id": "a", "name": "Each of the tracker's", "dark": false, "colors": {} }, { "id": "b", "name": "Each of your own", "dark": true, "colors": {} }] } });
        crate::tests::publish(&fixture.repository(), "1.0.0", &crate::tests::package_with("1.0.0", "export default {};", tracking));
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        core.set_mature_content(true).unwrap();
        core.set_unwanted("test".into(), serde_json::from_value(json!({ "id": "s", "title": "A" })).unwrap(), true).unwrap();

        let screens: Vec<_> = std::iter::once(SettingsScreen::Tracker).chain(core.settings_menu().into_iter().flat_map(|g| g.screens)).map(|screen| {
            let form = || match screen.page() {
                Some(page) => core.settings_form(page, Some("test".into()), "Face ID or a passcode".into()).unwrap(),
                None if screen == SettingsScreen::Reader => core.reader_form(None, ReaderMode::Automatic).unwrap(),
                None => vec![],
            };
            let change = |id: &str, value: FormValue| match screen {
                SettingsScreen::Reader => core.change_reader(None, id.to_owned(), value).unwrap(),
                _ => core.apply_setting(id.to_owned(), value, Some("test".into())).unwrap(),
            };
            let usual = form();
            let mut sections: Vec<_> = usual.iter().map(|s| (s.title.clone(), s.footer.clone(), s.rows.iter().map(|r| (r.clone(), None::<String>)).collect::<Vec<_>>())).collect();
            for row in usual.iter().flat_map(|s| &s.rows) {
                // Each other value, with how it is called, and the way back.
                let (others, back) = match &row.control {
                    FormControl::Switch { on } => (vec![(FormValue::On { on: !on }, if *on { "off" } else { "on" }.to_owned())], FormValue::On { on: *on }),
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
            let sections: Vec<_> = sections.into_iter().map(|(title, footer, rows)| {
                let rows: Vec<_> = rows.into_iter().map(|(row, when)| {
                    let (kind, usual, choices) = match &row.control {
                        FormControl::Switch { on } => ("switch", if *on { "On" } else { "Off" }.to_owned(), vec![]),
                        FormControl::Choice { value, options } => {
                            let named = |v: &str| options.iter().find(|o| o.value == v).map(|o| o.label.clone()).unwrap_or_default();
                            ("choice", named(value), options.iter().map(|o| o.label.clone()).collect())
                        }
                        FormControl::Slider { text, .. } => ("slider", text.clone(), vec![]),
                        FormControl::Stepper { value, min, max } => ("number", value.to_string(), vec![format!("{min} to {max}")]),
                        FormControl::Color { .. } => ("colour", String::new(), vec![]),
                        FormControl::Action { .. } => ("button", String::new(), vec![]),
                        FormControl::Link { .. } => ("screen", String::new(), vec![]),
                    };
                    json!({ "id": row.id, "label": row.label, "kind": kind, "usual": usual, "choices": choices, "when": when, "only": (row.id == "volumeKeys").then_some("Android") })
                }).collect();
                json!({ "title": title, "footer": footer, "rows": rows })
            }).collect();
            json!({ "name": screen.label(), "sections": sections, "others": screen.rows().iter().map(|(name, _)| name.get()).collect::<Vec<_>>() })
        }).collect();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../spec/settings.json");
        // Not where only the core was copied to.
        if std::path::Path::new(file).with_file_name("features.json").exists() {
            std::fs::write(file, serde_json::to_string_pretty(&screens).unwrap() + "\n").unwrap();
        }
    }
}
