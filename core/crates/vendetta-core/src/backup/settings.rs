//! Saves and restores the settings in a backup. Restoring merges them with the current ones.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::backup::{Backup, ids_with_settings};
use crate::browse::followed_authors;
use crate::browse::search_history::{self, SearchHistory};
use crate::error::Result;
use crate::library::order::manual_order_key;
use crate::library::tidying::distinct_key;
use crate::settings::app::{GLOBAL_SCOPE, APP_PREFIX, AppOptions, OLD_APP_KEY, TrackerOptions, to_json_map, with_overrides};
use crate::settings::layers::{OLD_READER_KEY, READER_PREFIX, with_replacements};
use crate::settings::themes::THEMES_KEY;
use crate::settings::{MATURE_CONTENT, theme_key};
use crate::trackers::manifest::ThemeVariant;
use crate::trackers::setting_keys;
use crate::{ReaderScope, Vendetta};

impl Vendetta {
    pub(super) fn restore_settings(&self, backup: &Backup) -> Result<()> {
        let trackers: Vec<_> = ids_with_settings(&backup.trackers).collect();
        let new_theme_ids = self.merge_themes(parse_or_default(setting_text(backup, THEMES_KEY)))?;
        // Backups only have settings that the user changed, so one that is missing had its default value. Keys in the backup that aren't
        // listed here are ignored, so that a manipulated file can't write arbitrary settings.
        for key in [MATURE_CONTENT, crate::comments::SETTING] {
            self.store.set_setting(key, setting_text(backup, key).map(String::as_str))?;
        }
        for tracker in trackers {
            // What the user collected in these is merged, so a missing one changes nothing.
            let [searches, manual_order, authors, distinct] = [search_history::key(tracker), manual_order_key(tracker), followed_authors::key(tracker), distinct_key(tracker)];
            for key in setting_keys(tracker) {
                let text = setting_text(backup, &key);
                if text.is_none() && [&searches, &manual_order, &authors, &distinct].contains(&&key) {
                    continue;
                }
                if key == searches {
                    self.merge_searches(tracker, parse_or_default(text))?;
                } else if key == manual_order {
                    self.merge_manual_order(tracker, parse_or_default(text))?;
                } else if key == authors {
                    self.add_followed_authors(tracker, parse_or_default(text))?;
                } else if key == distinct {
                    let mut pairs: Vec<[String; 2]> = self.load_json(&key)?;
                    let mut added: Vec<[String; 2]> = parse_or_default(text);
                    added.retain(|[a, b]| !pairs.iter().any(|[first, second]| (a, b) == (first, second) || (a, b) == (second, first)));
                    pairs.extend(added);
                    self.store_json(&key, &pairs)?;
                } else if key.starts_with(&theme_key(tracker)) {
                    let id = text.map(|old| new_theme_ids.iter().find(|(id, _)| id == old).map_or(old, |(_, new)| new));
                    self.store.set_setting(&key, id.map(String::as_str))?;
                } else {
                    self.store.set_setting(&key, text.map(String::as_str))?;
                }
            }
        }
        if let Some(text) = setting_text(backup, OLD_READER_KEY) {
            self.import_old_reader_settings(text)?;
        }
        let settings_of = |prefix| backup.app_settings.iter().filter_map(move |(scope, key, text)| Some((scope.as_str(), key.strip_prefix(prefix)?, serde_json::from_str::<Value>(text).ok()?)));
        let global_settings = |prefix| settings_of(prefix).filter(|(scope, _, _)| *scope == GLOBAL_SCOPE).map(|(_, key, value)| (key.to_owned(), value)).collect::<Map<_, _>>();
        self.store_reader_options(&with_overrides(&self.reader_options(ReaderScope::All)?, with_replacements(global_settings(READER_PREFIX))))?;
        let format_settings: Vec<_> = settings_of(READER_PREFIX).filter(|(scope, _, _)| scope.starts_with("kind:")).collect();
        self.store.update_settings(READER_PREFIX, &format_settings.iter().map(|(scope, key, value)| (*scope, *key, Some(value))).collect::<Vec<_>>())?;
        self.migrate_reader_settings()?;
        let mut app: Map<String, Value> = setting_text(backup, OLD_APP_KEY).and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
        app.extend(global_settings(APP_PREFIX));
        let current = self.app_options()?;
        let restored = with_overrides(&current, app);
        self.set_app_options(merge_options(current, restored))
    }
    /// Scope, key and JSON value of all options of the app and the reader. Options with their default value are included, so that restoring can tell them
    /// apart from options that the app version of the backup didn't have.
    pub(super) fn app_and_reader_settings(&self) -> Result<Vec<(String, String, String)>> {
        let mut settings = self.store.settings_in_scopes("kind:*")?;
        for (prefix, values) in [(APP_PREFIX, to_json_map(&self.app_options()?)?), (READER_PREFIX, to_json_map(&self.reader_options(ReaderScope::All)?)?)] {
            settings.extend(values.into_iter().map(|(key, value)| (GLOBAL_SCOPE.to_owned(), format!("{prefix}{key}"), value.to_string())));
        }
        Ok(settings)
    }

    /// Adds the custom themes of a backup. An id can already belong to another theme here, so themes can get new ids. Returns the old and the new id of each.
    fn merge_themes(&self, incoming: Vec<ThemeVariant>) -> Result<Vec<(String, String)>> {
        let mut new_ids = vec![];
        for theme in incoming {
            let existing = self.custom_themes()?;
            let is_same = |t: &&ThemeVariant| (&t.name, t.dark, &t.colors) == (&theme.name, theme.dark, &theme.colors);
            let old = theme.id.clone();
            let new = match existing.iter().find(is_same) {
                Some(theme) => theme.id.clone(),
                None => self.save_theme(ThemeVariant { id: String::new(), ..theme })?,
            };
            if new != old {
                new_ids.push((old, new));
            }
        }
        Ok(new_ids)
    }

    fn merge_searches(&self, tracker: &str, incoming: SearchHistory) -> Result<()> {
        self.update_search_history(tracker, |history| {
            history.add_recent(incoming.recent);
            let new: Vec<_> = incoming.saved.into_iter().filter(|s| history.saved.iter().all(|existing| existing.name != s.name)).collect();
            history.saved.extend(new);
            history.default_name = incoming.default_name.filter(|name| history.saved.iter().any(|s| s.name == *name)).or(history.default_name.take());
        })
    }
}

fn setting_text<'a>(backup: &'a Backup, key: &str) -> Option<&'a String> {
    backup.settings.iter().find(|(known, _)| known == key).map(|(_, value)| value)
}

fn parse_or_default<T: Default + DeserializeOwned>(text: Option<&String>) -> T {
    text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default()
}

/// Combines the current options with those of a backup. The backup's values win, and lists and maps are merged.
fn merge_options(current: AppOptions, backup: AppOptions) -> AppOptions {
    fn merge_maps<V>(mut current: HashMap<String, V>, backup: HashMap<String, V>) -> HashMap<String, V> {
        current.extend(backup);
        current
    }
    fn merge_lists<V: PartialEq>(current: Vec<V>, mut backup: Vec<V>) -> Vec<V> {
        let added: Vec<_> = current.into_iter().filter(|s| !backup.contains(s)).collect();
        backup.extend(added);
        backup
    }
    fn merge_by_tracker<V: Default>(current: HashMap<String, V>, mut backup: HashMap<String, V>, merge: fn(V, V) -> V) -> HashMap<String, V> {
        for (tracker, current_value) in current {
            let backup_value = backup.remove(&tracker).unwrap_or_default();
            backup.insert(tracker, merge(current_value, backup_value));
        }
        backup
    }
    /// The pattern names all fields, so that the compiler reports a new one that isn't merged.
    fn merge_tracker_options(current: TrackerOptions, backup: TrackerOptions) -> TrackerOptions {
        let TrackerOptions { updates_tracker, adds_when_reading, changes_status, new_series, links_new_series, fills_dates, tab_order } = backup;
        TrackerOptions {
            updates_tracker: updates_tracker.or(current.updates_tracker),
            adds_when_reading: adds_when_reading.or(current.adds_when_reading),
            changes_status: changes_status.or(current.changes_status),
            new_series: new_series.or(current.new_series),
            links_new_series: links_new_series.or(current.links_new_series),
            fills_dates: fills_dates.or(current.fills_dates),
            tab_order: tab_order.or(current.tab_order),
        }
    }
    let mut library_filters = backup.saved_library_filters;
    for (tracker, views) in current.saved_library_filters {
        let merged = library_filters.entry(tracker).or_default();
        let added: Vec<_> = views.into_iter().filter(|v| merged.iter().all(|existing| existing.name != v.name)).collect();
        merged.extend(added);
    }
    AppOptions {
        // The app lock isn't restored, so that a backup file can't turn it off.
        uses_app_lock: current.uses_app_lock,
        lock_delay: current.lock_delay,
        // Only the user can turn on that the log is sent somewhere or gets private data.
        log_options: current.log_options,
        log_options_until: current.log_options_until,
        log_server: current.log_server,
        sends_log: current.sends_log,
        sends_log_until: current.sends_log_until,
        // These depend on the screen of the device.
        uses_eink: current.uses_eink,
        bold_text: current.bold_text,
        text_size: current.text_size,
        page_contrast: current.page_contrast,
        full_refresh_pages: current.full_refresh_pages,
        saved_library_filters: library_filters,
        library_orders: merge_by_tracker(current.library_orders, backup.library_orders, merge_maps),
        hidden_shelves: merge_by_tracker(current.hidden_shelves, backup.hidden_shelves, merge_lists),
        library_filters: merge_maps(current.library_filters, backup.library_filters),
        genre_colors: merge_by_tracker(current.genre_colors, backup.genre_colors, merge_maps),
        hidden_genres: merge_by_tracker(current.hidden_genres, backup.hidden_genres, merge_lists),
        hidden_kinds: merge_lists(current.hidden_kinds, backup.hidden_kinds),
        hidden_words: merge_lists(current.hidden_words, backup.hidden_words),
        trackers: merge_by_tracker(current.trackers, backup.trackers, merge_tracker_options),
        pinned_sources: merge_lists(current.pinned_sources, backup.pinned_sources),
        hidden_sources: merge_lists(current.hidden_sources, backup.hidden_sources),
        source_languages: merge_lists(current.source_languages, backup.source_languages),
        group_order: merge_lists(current.group_order, backup.group_order),
        collapsed_groups: merge_lists(current.collapsed_groups, backup.collapsed_groups),
        custom_links: merge_lists(current.custom_links, backup.custom_links),
        ..backup
    }
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;
    use serde_json::json;

    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::tests::Fixture;
    use crate::{SavedLibraryFilter, ReaderMode, SavedSearch};

    #[test]
    fn restoring_merges_custom_lists() {
        let (source_device, target_device, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let (source, target) = (source_device.open(), target_device.open());
        let theme = |name: &str, color: &str| ThemeVariant { id: String::new(), name: name.into(), dark: true, colors: HashMap::from([("text".into(), color.into())]) };
        let series = |id: &str| ReaderScope::Series { tracker: t(), id: id.into() };
        let search = |name: &str| SavedSearch { name: name.into(), query: name.into(), filters: HashMap::new(), notifies_new_series: false };
        let view = |core: &Vendetta, name: &str| core.save_library_filter(t(), name.into(), HashMap::new(), crate::LibraryShelf::All).unwrap();
        block_on(source.install_tracker(t(), None)).unwrap();
        let source_theme = source.save_theme(theme("Theirs", "#111111")).unwrap();
        source.set_theme(BUILT_IN.into(), Some(source_theme.clone())).unwrap();
        source.set_reader_mode(series("a"), Some(ReaderMode::LongStrip)).unwrap();
        source.set_reader_mode(series("b"), Some(ReaderMode::LongStrip)).unwrap();
        source.save_search(t(), search("theirs")).unwrap();
        source.set_default_search(t(), Some("theirs".into())).unwrap();
        view(&source, "Theirs");
        let target_theme = target.save_theme(theme("Ours", "#222222")).unwrap();
        assert_eq!(target_theme, source_theme, "both devices number their themes from one");
        target.set_reader_mode(series("b"), Some(ReaderMode::Vertical)).unwrap();
        target.set_reader_mode(series("c"), Some(ReaderMode::Vertical)).unwrap();
        target.save_search(t(), search("ours")).unwrap();
        view(&target, "Ours");

        let file = source.create_backup().unwrap();
        for _ in 0..2 {
            block_on(target.restore_backup(file.clone(), None)).unwrap();
            let themes = target.custom_themes().unwrap();
            assert_eq!(themes.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Ours", "Theirs"]);
            let used = target.trackers().unwrap().into_iter().find(|t| t.id == BUILT_IN).unwrap().theme_override.unwrap();
            assert_eq!(themes.iter().find(|t| t.id == used).unwrap().name, "Theirs");
            let modes = ["a", "b", "c"].map(|id| target.reader_options(series(id)).unwrap().mode);
            assert_eq!(modes, [ReaderMode::LongStrip, ReaderMode::Vertical, ReaderMode::Vertical]);
            let searches = target.search_history(t()).unwrap();
            assert_eq!((searches.saved.len(), searches.default_name.as_deref()), (2, Some("theirs")));
            let views: &Vec<SavedLibraryFilter> = &target.app_options().unwrap().saved_library_filters["test"];
            assert_eq!(views.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Theirs", "Ours"]);
        }
    }

    #[test]
    fn settings_with_default_values_are_restored() {
        let (fixture, tracker) = (Fixture::new(), || BUILT_IN.to_owned());
        let core = fixture.open();
        let backup = core.create_backup().unwrap();
        let theme = core.save_theme(ThemeVariant { id: String::new(), name: "Mine".into(), dark: true, colors: HashMap::new() }).unwrap();
        core.set_theme(tracker(), Some(theme)).unwrap();
        core.set_mature_content(true).unwrap();
        core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: "a".into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        block_on(core.restore_backup(backup, None)).unwrap();
        assert_eq!(core.trackers().unwrap().into_iter().find(|t| t.id == BUILT_IN).unwrap().theme_override, None);
        assert!(!core.allows_mature_content().unwrap());
        assert_eq!(core.search_history(tracker()).unwrap().saved.len(), 1, "saved searches are merged");
        assert_eq!(core.custom_themes().unwrap().len(), 1, "custom themes are merged");
    }

    /// Every option has to be in exactly one of the three lists, so this test fails for a new one until it is added.
    #[test]
    fn every_app_option_is_merged_or_excluded() {
        // Options with lists or maps: the current value, the value in the backup, and the merged value.
        let link = |name: &str| json!({ "name": name, "address": "https://shop.example/{title}" });
        let view = |name: &str, on: bool| json!({ "name": name, "filters": { "a": { "type": "toggle", "value": on } } });
        let filter = |on: bool| json!({ "a": { "type": "toggle", "value": on } });
        let order = |sort: &str| json!({ "sort": sort, "isReversed": true });
        let lists = || (json!(["a", "b"]), json!(["b", "c"]), json!(["b", "c", "a"]));
        let merged = HashMap::from([
            ("genreColors", (json!({ "t": { "A": "#1", "B": "#1" }, "u": {} }), json!({ "t": { "B": "#2", "C": "#2" } }), json!({ "t": { "A": "#1", "B": "#2", "C": "#2" }, "u": {} }))),
            ("hiddenGenres", (json!({ "t": ["A", "B"], "u": ["A"] }), json!({ "t": ["B", "C"], "v": ["C"] }), json!({ "t": ["B", "C", "A"], "u": ["A"], "v": ["C"] }))),
            ("hiddenKinds", (json!(["manhwa", "comic"]), json!(["manhua", "manhwa"]), json!(["manhua", "manhwa", "comic"]))),
            ("hiddenWords", (json!(["a", "b"]), json!(["b", "c"]), json!(["b", "c", "a"]))),
            ("libraryFilters", (json!({ "t": filter(true), "u": filter(true) }), json!({ "t": filter(false) }), json!({ "t": filter(false), "u": filter(true) }))),
            ("libraryOrders", (json!({ "t": { "A": order("title"), "B": order("title") }, "u": { "A": order("title") } }), json!({ "t": { "B": order("score") } }), json!({ "t": { "A": order("title"), "B": order("score") }, "u": { "A": order("title") } }))),
            ("hiddenShelves", (json!({ "t": ["A", "B"], "u": ["A"] }), json!({ "t": ["B", "C"], "v": ["C"] }), json!({ "t": ["B", "C", "A"], "u": ["A"], "v": ["C"] }))),
            ("libraryViews", (json!({ "t": [view("A", true), view("B", true)] }), json!({ "t": [view("B", false)] }), json!({ "t": [view("B", false), view("A", true)] }))),
            ("trackers", (json!({ "t": { "updatesTracker": false, "newSeries": "ask" }, "u": { "updatesTracker": false } }), json!({ "t": { "updatesTracker": true } }), json!({ "t": { "updatesTracker": true, "newSeries": "ask" }, "u": { "updatesTracker": false } }))),
            ("ownLinks", (json!([link("A"), link("B")]), json!([link("B"), link("C")]), json!([link("B"), link("C"), link("A")]))),
            ("foldedGroups", lists()),
            ("groupOrder", lists()),
            ("pinnedSources", lists()),
            ("hiddenSources", lists()),
            ("sourceLanguages", lists()),
        ]);
        // The backup's value replaces the current one.
        let replaced = [
            "language", "start", "opensLinksInside", "vibrates", "checksReleases", "accent", "blackBackground", "phoneColors", "columns", "columnsSideways", "corners", "style", "titlesBelowCovers",
            "marksTracked", "titlesJapanese", "titlesKorean", "titlesChinese", "dates", "showsGenreColors", "hidesLibrary", "libraryStatus", "librarySort", "libraryReversed", "libraryFirst", "continuesInLibrary",
            "libraryCovers", "unreadMark", "showsProgress", "libraryGrouping", "refreshesLibrary", "libraryTap", "groupsHistory", "chapterLanguage", "chapterFilter", "chapterSort", "chapterLayout", "oldestFirst", "groupsByVolume", "showsMissing",
            "showsGroups", "chapterTitles", "swipeLeft", "swipeRight", "linksSources", "checksExtensions", "updatesExtensions", "searchesPinned", "nameLookup", "blursMature", "coversSwitcher", "showsTouches", "showsFrames",
            "isPrivate", "hidesMatureReading", "backupEvery", "backupsKept", "downloadsOnMobile", "downloadsCharging", "downloadsLimit", "downloadsReady",
            "downloadsAhead", "afterReading", "keepsBookmarked", "notifiesChapters",
            "notifiesCaughtUp", "notifiesSequels", "namesNotifications", "notifiesWhen", "quietFrom", "quietUntil", "digestAt", "checksEvery", "checksOnlyWhenDue", "showsBadge", "pageLimit", "libraryInLists", "dayEnds", "breakDays", "hidesRatings",
        ];
        // The current value stays.
        let excluded = ["logs", "logsUntil", "logServer", "sendsLog", "sendsLogUntil", "locks", "lockDelay", "eink", "boldText", "textSize", "pageContrast", "fullRefresh"];

        let Value::Object(defaults) = json!(AppOptions::default()) else { panic!() };
        for (key, value) in &defaults {
            let is_listed = [merged.contains_key(key.as_str()), replaced.contains(&key.as_str()), excluded.contains(&key.as_str())];
            assert_eq!(is_listed.iter().filter(|p| **p).count(), 1, "decide what restoring a backup does with {key}");
            assert!(is_listed[0] || is_listed[2] || !value.is_array() && !value.is_object(), "{key} has values that the user added, which must be merged");
        }
        assert_eq!(defaults.len(), merged.len() + replaced.len() + excluded.len(), "a listed option doesn't exist any more");

        let options = |pick: fn(&(Value, Value, Value)) -> &Value, on: bool| {
            let mut fields = defaults.clone();
            fields.extend(merged.iter().map(|(key, values)| ((*key).to_owned(), pick(values).clone())));
            // Booleans and numbers differ between the current options and the backup.
            for (_, value) in fields.iter_mut() {
                if value.is_boolean() { *value = json!(on) }
                if value.is_number() { *value = json!(u32::from(on)) }
            }
            serde_json::from_value::<AppOptions>(Value::Object(fields)).unwrap()
        };
        let restored = merge_options(options(|v| &v.0, false), options(|v| &v.1, true));
        let of_phone = AppOptions { uses_app_lock: false, lock_delay: 0, bold_text: false, text_size: 0.0, page_contrast: 0.0, full_refresh_pages: 0, log_options_until: 0, sends_log: false, sends_log_until: 0, ..options(|v| &v.2, true) };
        assert_eq!(json!(restored), json!(of_phone));
    }

    #[test]
    fn a_backup_never_sends_the_log_anywhere() {
        let with_log = AppOptions { log_options: vec![crate::LogOption::NetworkContents], log_options_until: i64::MAX / 2000, log_server: "http://192.168.1.5:8799".into(), sends_log: true, ..AppOptions::default() };
        let restored = merge_options(AppOptions::default(), with_log.clone());
        assert!(restored.log_options.is_empty() && restored.log_server.is_empty() && !restored.sends_log);
        assert!(merge_options(with_log, AppOptions::default()).sends_log, "nor does it stop that");
    }

    #[test]
    fn settings_missing_in_backup_are_kept() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.set_app_options(AppOptions { titles_japanese: crate::TitleLanguage::English, columns: 4, vibrates: false, uses_app_lock: true, ..AppOptions::default() }).unwrap();
        core.change_reader(ReaderScope::All, "stopAfter".into(), crate::FormValue::Text { text: "half".into() }).unwrap();
        let stop_after = core.reader_options(ReaderScope::All).unwrap().auto_stop_delay;
        // The format of version 0.1.1, with an unknown value for `vibrates` as a later version could write.
        let app = json!({ "columns": 3, "showsUnread": false, "removesReadDownloads": true, "locks": false, "vibrates": "sometimes" });
        let reader = json!({ "all": { "dim": 0.5 } });
        let mut backup = crate::backup::parse_backup(&core.create_backup().unwrap()).unwrap();
        let current_settings = std::mem::take(&mut backup.app_settings);
        backup.settings = vec![(OLD_APP_KEY.to_owned(), app.to_string()), (OLD_READER_KEY.to_owned(), reader.to_string())];
        core.restore_settings(&backup).unwrap();
        let options = core.app_options().unwrap();
        assert_eq!((options.titles_japanese, options.columns, options.vibrates, options.uses_app_lock), (crate::TitleLanguage::English, 3, false, true));
        assert_eq!((options.unread_mark, options.after_reading), (crate::UnreadMark::Off, crate::AfterReading::Remove));
        let reader_options = core.reader_options(ReaderScope::All).unwrap();
        assert_eq!((reader_options.dimming, reader_options.auto_stop_delay), (0.5, stop_after));
        assert_ne!(stop_after, crate::ReaderOptions::default().auto_stop_delay);
        // This version also saves options with their default value, so they are restored.
        backup.settings.clear();
        backup.app_settings = current_settings.into_iter().filter(|(_, key, _)| !key.ends_with("columns")).collect();
        core.restore_settings(&backup).unwrap();
        let options = core.app_options().unwrap();
        assert_eq!((options.after_reading, options.columns), (AppOptions::default().after_reading, 3));
        assert_eq!(core.reader_options(ReaderScope::All).unwrap().dimming, 0.0);
        assert!(!core.store.settings(GLOBAL_SCOPE, READER_PREFIX).unwrap().contains_key("dim"), "default values aren't stored");
    }

    #[test]
    fn restoring_keeps_dismissed_duplicates() {
        let (fixture, other) = (Fixture::new(), Fixture::new());
        let (core, other) = (fixture.open(), other.open());
        let old = core.create_backup().unwrap();
        for (a, b) in [("a", "b"), ("c", "d")] {
            core.dismiss_duplicate(a.into(), b.into()).unwrap();
        }
        for (a, b) in [("b", "a"), ("e", "f")] {
            other.dismiss_duplicate(a.into(), b.into()).unwrap();
        }
        let pairs = || core.load_json::<Vec<[String; 2]>>(&distinct_key(BUILT_IN)).unwrap();
        block_on(core.restore_backup(old, None)).unwrap();
        assert_eq!(pairs().len(), 2, "the backup is from before they were dismissed");
        for _ in 0..2 {
            block_on(core.restore_backup(other.create_backup().unwrap(), None)).unwrap();
            assert_eq!(pairs(), [["a", "b"], ["c", "d"], ["e", "f"]]);
        }
    }
}
