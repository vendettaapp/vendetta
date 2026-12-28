//! The settings of the reader have three layers: those for all series, those for a kind such as manhwa, and those for one series.
//! Each layer only stores the settings that differ from the layer below.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::all_sources::BUILT_IN;
use crate::error::Result;
use crate::library::filters::TYPE_FACET;
use crate::model::{ReadingDirection, SeriesItem};
use crate::sources::chapter_matching::comparison_key;
use crate::t;
use crate::Vendetta;
use super::app::{GLOBAL_SCOPE, to_json_map, with_overrides, deserialize_known};
use super::form::stored_name;
use super::options::{ReaderMode, choices};
use super::reader::{GLOBAL_ONLY, ReaderOptions};

/// The prefix of the reader's settings in the database.
pub(crate) const READER_PREFIX: &str = "reader.";
/// Before version 0.2, all of them were stored as one JSON text under this key.
pub(crate) const OLD_READER_KEY: &str = "reader";
/// Patterns that match the scopes of every series and of every kind.
pub(crate) const ALL_SERIES_SCOPES: &str = "series:*";
pub(crate) const ALL_KIND_SCOPES: &str = "kind:*";

choices! {
    /// The kind of a series, by its country of origin.
    SeriesKind { #[default] Manga = t::settings::MANGA, Manhwa = t::settings::MANHWA, Manhua = t::settings::MANHUA, Comic = t::settings::COMICS }
}

/// The series that a setting of the reader applies to.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReaderScope {
    All,
    Kind { kind: SeriesKind },
    Series { tracker: String, id: String },
}

pub(crate) struct Layers {
    /// The scope of the top layer.
    pub(crate) scope: String,
    /// The stored settings of each layer, from bottom to top.
    all: Vec<Map<String, Value>>,
}

impl Layers {
    pub(crate) fn options(&self) -> ReaderOptions {
        deserialize_known(self.all.iter().flatten().map(|(id, value)| (id.clone(), value.clone())).collect())
    }
    /// The settings of the top layer, unless it is the one for all series.
    pub(crate) fn overrides(&self) -> Option<&Map<String, Value>> {
        self.all.last().filter(|_| self.scope != GLOBAL_SCOPE)
    }
    /// Whether a layer between all series and the top one overrides a setting.
    pub(crate) fn has_inherited_override(&self, id: &str) -> bool {
        self.all.iter().rev().skip(1).rev().skip(1).any(|layer| layer.contains_key(id))
    }
    /// The options without the top layer.
    pub(crate) fn inherited(mut self) -> ReaderOptions {
        self.all.pop();
        self.options()
    }
}

impl SeriesKind {
    /// `None` for countries other than those of manga, manhwa and manhua.
    pub(crate) fn from_country(country: &str) -> Option<Self> {
        match country {
            "JP" => Some(Self::Manga),
            "KR" => Some(Self::Manhwa),
            "CN" | "TW" | "HK" => Some(Self::Manhua),
            _ => None,
        }
    }
}

fn kind_scope(kind: SeriesKind) -> String {
    format!("kind:{}", stored_name(&kind))
}

/// Finds the kind in the metadata. Trackers write it in their own language, and sources often only have it as a genre.
pub(crate) fn detect_kind(item: &SeriesItem) -> Option<SeriesKind> {
    if let Some(kind) = item.country.as_deref().and_then(SeriesKind::from_country) {
        return Some(kind);
    }
    let names: Vec<_> = item.facets.get(TYPE_FACET).into_iter().chain(&item.kind).chain(&item.genres).map(|n| comparison_key(n)).collect();
    names.iter().find_map(|name| match name.as_str() {
        "manga" | "oneshot" | "doujinshi" | "doujin" | "манга" | "манґа" | "ваншот" | "日漫" | "漫画" | "マンガ" => Some(SeriesKind::Manga),
        "manhwa" | "manhwas" | "webtoon" | "webtoons" | "манхва" | "вебтун" | "韩漫" | "만화" | "웹툰" => Some(SeriesKind::Manhwa),
        "manhua" | "manhuas" | "маньхуа" | "маньхва" | "国漫" | "条漫" => Some(SeriesKind::Manhua),
        "comic" | "comics" | "oel" | "westerncomic" | "westerncomics" | "комикс" | "комікс" => Some(SeriesKind::Comic),
        _ => None,
    })
}

#[uniffi::export]
impl Vendetta {
    /// The series itself or its kind, if it has custom values for the first settings of the sheet in the reader.
    pub fn custom_reader_scope(&self, series: ReaderScope) -> Result<Option<ReaderScope>> {
        let mut custom = None;
        for id in ["mode", "fit", "padding"] {
            match self.scope_of_value(series.clone(), id)? {
                ReaderScope::All => {}
                scope @ ReaderScope::Kind { .. } => custom = custom.or(Some(scope)),
                scope @ ReaderScope::Series { .. } => return Ok(Some(scope)),
            }
        }
        Ok(custom)
    }
    /// The kind of a series, or `None` if the tracker doesn't provide it.
    pub fn series_kind(&self, tracker: String, series: String) -> Result<Option<SeriesKind>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        if let Some(kind) = self.store.entry(&tracker, &series)?.and_then(|e| detect_kind(&e.item)) {
            return Ok(Some(kind));
        }
        let page = self.cached_series(tracker, series).map(|page| page.value.info);
        Ok(page.and_then(|info| {
            let by_direction = info.reading.map(|direction| match direction {
                ReadingDirection::RightToLeft => SeriesKind::Manga,
                ReadingDirection::Vertical => SeriesKind::Manhwa,
                ReadingDirection::LeftToRight => SeriesKind::Comic,
            });
            detect_kind(&info.item(None)).or(by_direction)
        }))
    }
}

impl Vendetta {
    pub(crate) fn layers(&self, scope: &ReaderScope) -> Result<Layers> {
        let mut scopes = vec![GLOBAL_SCOPE.to_owned()];
        match scope {
            ReaderScope::All => {}
            ReaderScope::Kind { kind } => scopes.push(kind_scope(*kind)),
            ReaderScope::Series { tracker, id } => {
                scopes.extend(self.series_kind(tracker.clone(), id.clone())?.map(kind_scope));
                let (tracker, id) = self.resolve_series(tracker.clone(), id.clone());
                // A series that isn't in the database has no settings.
                scopes.push(self.store.series_scope(&tracker, &id)?.unwrap_or_else(|| "series:".to_owned()));
            }
        }
        let all = scopes.iter().map(|scope| self.store.settings(scope, READER_PREFIX)).collect::<Result<Vec<_>>>()?;
        Ok(Layers { scope: scopes.pop().unwrap_or_default(), all })
    }
    /// The scope that provides the value of a setting for this series.
    pub(crate) fn scope_of_value(&self, series: ReaderScope, id: &str) -> Result<ReaderScope> {
        let layers = self.layers(&series)?;
        if layers.overrides().is_some_and(|own| own.contains_key(id)) {
            return Ok(series);
        }
        let ReaderScope::Series { tracker, id: item } = series else { return Ok(ReaderScope::All) };
        Ok(self.series_kind(tracker, item)?.filter(|_| layers.has_inherited_override(id)).map_or(ReaderScope::All, |kind| ReaderScope::Kind { kind }))
    }
    pub(crate) fn scope_to_write(&self, scope: &ReaderScope) -> Result<String> {
        match scope {
            ReaderScope::All => Ok(GLOBAL_SCOPE.to_owned()),
            ReaderScope::Kind { kind } => Ok(kind_scope(*kind)),
            ReaderScope::Series { tracker, id } => {
                let (tracker, id) = self.resolve_series(tracker.clone(), id.clone());
                self.store.get_or_create_series_scope(&tracker, &id)
            }
        }
    }

    /// Stores the settings for all series. Defaults aren't stored, so that a new default reaches users who never changed them.
    pub(crate) fn store_reader_options(&self, all: &ReaderOptions) -> Result<()> {
        let (all, defaults) = (to_json_map(all)?, to_json_map(&ReaderOptions::default())?);
        let changes: Vec<_> = all.iter().map(|(id, value)| (GLOBAL_SCOPE, id.as_str(), Some(value).filter(|v| defaults.get(id) != Some(v)))).collect();
        self.store.update_settings(READER_PREFIX, &changes)
    }

    /// Migrates settings that were removed, and those that only exist for all series now. Does nothing the second time.
    pub(crate) fn migrate_reader_settings(&self) -> Result<()> {
        let stored = self.store.settings_by_name(READER_PREFIX, &[&REMOVED_SETTINGS[..], &GLOBAL_ONLY[..]].concat())?;
        let is_override = |scope: &str, id: &str| scope != GLOBAL_SCOPE && GLOBAL_ONLY.contains(&id);
        let mut changes = vec![];
        for (scope, id, value) in &stored {
            if REMOVED_SETTINGS.contains(&id.as_str()) || is_override(scope, id) {
                changes.push((scope.as_str(), id.as_str(), None));
            }
            changes.extend(replacement(id, value).map(|(id, value)| (scope.as_str(), id, Some(value))));
        }
        // The value that was set last for a series or a kind becomes the one for all series, unless all series have one.
        let is_set = |id: &str| stored.iter().any(|(scope, name, _)| scope == GLOBAL_SCOPE && name == id);
        let last = |id: &str, from: Option<&str>| stored.iter().rfind(|(scope, name, _)| is_override(scope, name) && name == id && from.is_none_or(|s| s == scope));
        for id in ["pageSeconds", "scrollSpeed"].into_iter().filter(|id| !is_set(id)) {
            changes.extend(last(id, None).map(|(_, _, value)| (GLOBAL_SCOPE, id, Some(value.clone()))));
        }
        // The brightness only applies together with the switch of the same scope.
        if !is_set("ownBrightness") && let Some((scope, _, on)) = last("ownBrightness", None).filter(|(_, _, on)| *on == json!(true)) {
            changes.push((GLOBAL_SCOPE, "ownBrightness", Some(on.clone())));
            changes.extend(last("brightness", Some(scope)).map(|(_, _, value)| (GLOBAL_SCOPE, "brightness", Some(value.clone()))));
        }
        self.store.update_settings(READER_PREFIX, &changes.iter().map(|(scope, id, value)| (*scope, *id, value.as_ref())).collect::<Vec<_>>())
    }

    /// Imports the JSON text that versions before 0.2 and their backups have. Existing settings of a series stay as they are.
    pub(crate) fn import_old_reader_settings(&self, text: &str) -> Result<()> {
        let mut old: Old = deserialize_known(serde_json::from_str(text).unwrap_or_default());
        let all = with_overrides(&self.reader_options(ReaderScope::All)?, with_replacements(std::mem::take(&mut old.all)));
        self.store_reader_options(&all)?;
        let all = to_json_map(&all)?;
        // Series used to have only a mode, and later a copy of everything.
        for (series, mode) in std::mem::take(&mut old.modes) {
            old.own.entry(series).or_default().insert("mode".to_owned(), json!(mode));
        }
        for (kind, own) in &old.kinds {
            let scope = format!("kind:{kind}");
            self.store.update_settings(READER_PREFIX, &own.iter().map(|(id, value)| (scope.as_str(), id.as_str(), Some(value))).collect::<Vec<_>>())?;
        }
        for (series, mut own) in old.own {
            // Converted to the current names, so that values can be compared with those for all series.
            let now = to_json_map(&with_overrides(&ReaderOptions::default(), own.clone()))?;
            own.iter_mut().for_each(|(id, value)| if let Some(now) = now.get(id) { *value = now.clone() });
            if own.len() > all.len() / 2 {
                own.retain(|id, value| all.get(id) != Some(value));
            }
            for (tracker, id) in self.find_old_series(&series, old.by_tracker)? {
                let scope = self.store.get_or_create_series_scope(&tracker, &id)?;
                let here = self.store.settings(&scope, READER_PREFIX)?;
                let new: Vec<_> = own.iter().filter(|(id, _)| !here.contains_key(*id)).map(|(id, value)| (scope.as_str(), id.as_str(), Some(value))).collect();
                self.store.update_settings(READER_PREFIX, &new)?;
            }
        }
        Ok(())
    }
    /// The old settings only had the id of a series, which two trackers can use for different series. Returns all candidates.
    fn find_old_series(&self, series: &str, by_tracker: bool) -> Result<Vec<(String, String)>> {
        if let Some((tracker, id)) = series.split_once('/').filter(|_| by_tracker) {
            return Ok(vec![(tracker.to_owned(), id.to_owned())]);
        }
        let (tracker, id) = self.resolve_series(BUILT_IN.to_owned(), series.to_owned());
        let mut trackers = if tracker == BUILT_IN { self.store.trackers_with_series(&id)? } else { vec![tracker] };
        if trackers.is_empty() {
            trackers = self.store.trackers()?.into_iter().map(|t| t.id).chain([BUILT_IN.to_owned()]).collect();
        }
        Ok(trackers.into_iter().map(|tracker| (tracker, id.clone())).collect())
    }
}

/// Settings that version 0.2 removed.
const REMOVED_SETTINGS: [&str; 5] = ["scrollHides", "start", "cropsOnlySides", "stopsAtPanels", "loadsNextChapter"];

/// The setting that comes closest to a removed one. Turning off loading the next chapter early also kept it from using mobile data.
fn replacement(id: &str, value: &Value) -> Option<(&'static str, Value)> {
    (id == "loadsNextChapter" && *value == json!(false)).then(|| ("aheadOnMobile", json!(false)))
}
/// Adds the replacements of removed settings to those of one layer.
pub(crate) fn with_replacements(mut settings: Map<String, Value>) -> Map<String, Value> {
    let replacements: Vec<_> = settings.iter().filter_map(|(id, value)| replacement(id, value)).collect();
    settings.extend(replacements.into_iter().map(|(id, value)| (id.to_owned(), value)));
    settings
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Old {
    all: Map<String, Value>,
    own: HashMap<String, Map<String, Value>>,
    /// Only in development builds before version 0.2.
    kinds: HashMap<String, Map<String, Value>>,
    modes: HashMap<String, ReaderMode>,
    /// Whether the keys of `own` are "tracker/series".
    by_tracker: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormValue;
    use crate::settings::options::MarginUsage;
    use crate::tests::Fixture;

    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn a_kind_lies_between_all_and_one() {
        let core = Fixture::new().open();
        let reading = crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() };
        for (id, kind) in [("k", "Manhwa"), ("j", "Manga")] {
            core.set_tracking("one".into(), SeriesItem { facets: HashMap::from([(TYPE_FACET.into(), kind.into())]), ..item(id) }, Some(reading.clone())).unwrap();
        }
        assert_eq!(core.series_kind("one".into(), "k".into()).unwrap(), Some(SeriesKind::Manhwa));
        assert_eq!(core.series_kind("one".into(), "x".into()).unwrap(), None);
        let one = |id: &str| ReaderScope::Series { tracker: "one".into(), id: id.into() };
        let manhwa = ReaderScope::Kind { kind: SeriesKind::Manhwa };
        let set = |scope: &ReaderScope, number| core.change_reader(scope.clone(), "dim".into(), FormValue::Number { number }).unwrap();
        let dim = |scope: &ReaderScope| core.reader_options(scope.clone()).unwrap().dimming;
        set(&ReaderScope::All, 0.1);
        set(&manhwa, 0.2);
        assert_eq!([dim(&one("k")), dim(&one("j")), dim(&one("x")), dim(&ReaderScope::All)], [0.2, 0.1, 0.1, 0.1]);
        set(&one("k"), 0.3);
        assert_eq!([dim(&one("k")), dim(&manhwa)], [0.3, 0.2]);
        core.change_reader(one("k"), "reset".into(), FormValue::Default).unwrap();
        assert_eq!(dim(&one("k")), 0.2);
        core.change_reader(manhwa.clone(), "reset".into(), FormValue::Default).unwrap();
        assert_eq!([dim(&one("k")), dim(&manhwa)], [0.1, 0.1]);
        // Choosing the mode that the kind already has doesn't create an override.
        core.set_reader_rotation(manhwa, crate::ReaderRotation::Portrait).unwrap();
        core.set_reader_rotation(one("k"), crate::ReaderRotation::Portrait).unwrap();
        assert!(!core.store.has_settings(ALL_SERIES_SCOPES, READER_PREFIX).unwrap());
    }

    /// Stores settings as older versions did, each a second after the one before.
    fn store_old_settings(core: &Vendetta, rows: &[(&str, &str, Value)]) {
        for (at, (scope, id, value)) in rows.iter().enumerate() {
            core.store.set_setting_at(scope, &format!("{READER_PREFIX}{id}"), &value.to_string(), at as i64 + 1);
        }
    }
    #[test]
    fn settings_of_a_series_move_to_all_series() {
        let core = Fixture::new().open();
        store_old_settings(&core, &[
            ("series:1", "scrollSpeed", json!(120.0)), ("series:2", "ownBrightness", json!(true)), ("series:2", "brightness", json!(0.2)), ("kind:manhwa", "scrollSpeed", json!(200.0)),
            ("series:3", "brightness", json!(0.9)), ("series:1", "pageSeconds", json!(4.0)), ("", "pageSeconds", json!(12.0)), ("series:3", "dim", json!(0.4)),
        ]);
        core.migrate_settings().unwrap();
        let all = core.reader_options(ReaderScope::All).unwrap();
        assert_eq!((all.automatic_scroll_speed, all.automatic_turn_seconds, all.custom_brightness, all.brightness), (200.0, 12.0, true, 0.2), "the last value, or the one for all series");
        let own: Vec<_> = core.store.settings_in_scopes("*:*").unwrap().into_iter().map(|(scope, id, _)| (scope, id)).collect();
        assert_eq!(own, [("series:3".to_owned(), "reader.dim".to_owned())], "no old rows that keep the reset button enabled");
        core.change_speed(ReaderMode::LongStrip, false).unwrap();
        core.migrate_settings().unwrap();
        assert_eq!(core.reader_options(ReaderScope::All).unwrap().automatic_scroll_speed, 190.0, "the migration runs once");
    }
    #[test]
    fn turning_off_the_next_chapter_keeps_it_off_mobile_data() {
        let core = Fixture::new().open();
        store_old_settings(&core, &[("", "loadsNextChapter", json!(false)), ("", "scrollHides", json!(false)), ("series:1", "loadsNextChapter", json!(false)), ("series:2", "stopsAtPanels", json!(false)), ("series:2", "loadsNextChapter", json!(true))]);
        core.migrate_settings().unwrap();
        assert!(!core.reader_options(ReaderScope::All).unwrap().preloads_on_mobile_data);
        assert_eq!(core.store.settings("series:1", READER_PREFIX).unwrap(), *json!({ "aheadOnMobile": false }).as_object().unwrap());
        assert!(core.store.settings("series:2", READER_PREFIX).unwrap().is_empty() && core.store.settings(GLOBAL_SCOPE, READER_PREFIX).unwrap().len() == 1);
        core.change_reader(ReaderScope::All, "aheadOnMobile".into(), FormValue::Toggle { is_on: true }).unwrap();
        core.migrate_settings().unwrap();
        assert!(core.reader_options(ReaderScope::All).unwrap().preloads_on_mobile_data, "it can be turned on again");
        core.store.set_setting(OLD_READER_KEY, Some(&json!({ "all": { "loadsNextChapter": false }, "own": { "7": { "scrollSpeed": 60.0 } } }).to_string())).unwrap();
        core.migrate_settings().unwrap();
        let all = core.reader_options(ReaderScope::All).unwrap();
        assert_eq!((all.preloads_on_mobile_data, all.automatic_scroll_speed), (false, 60.0), "from the settings of version 0.1");
    }
    #[test]
    fn an_override_with_the_inherited_value_is_deleted() {
        let core = Fixture::new().open();
        let one = ReaderScope::Series { tracker: "one".into(), id: "a".into() };
        let set = |scope: &ReaderScope, number| core.change_reader(scope.clone(), "dim".into(), FormValue::Number { number }).unwrap();
        set(&ReaderScope::All, 0.2);
        set(&one, 0.5);
        set(&one, 0.2);
        assert!(!core.store.has_settings(ALL_SERIES_SCOPES, READER_PREFIX).unwrap());
        set(&ReaderScope::All, 0.3);
        assert_eq!(core.reader_options(one).unwrap().dimming, 0.3, "the series inherits changes again");
    }

    #[test]
    fn texts_from_before_still_count() {
        let core = Fixture::new().open();
        let reading = crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() };
        core.set_tracking("one".into(), item("7"), Some(reading)).unwrap();
        core.store.save_tracker("two", "1.0.0", "", "", "").unwrap();
        let mut copy = json!(ReaderOptions { dimming: 0.3, crops_pages: true, ..ReaderOptions::default() });
        // Both settings used to be switches.
        (copy["keepsAwake"], copy["doubleTapZooms"]) = (json!(true), json!(true));
        let old = json!({ "all": { "warmth": 0.2 }, "own": { "7": { "mode": "strip" }, "8": { "mode": "vertical" }, "@two/9": { "mode": "leftToRight" }, "a": copy }, "modes": { "b": "strip" } });
        core.store.set_setting(OLD_READER_KEY, Some(&old.to_string())).unwrap();
        core.migrate_settings().unwrap();
        let of = |tracker: &str, id: &str| core.reader_options(ReaderScope::Series { tracker: tracker.into(), id: id.into() }).unwrap();
        assert_eq!((of("one", "7").mode, of("two", "7").mode), (ReaderMode::LongStrip, ReaderMode::Automatic));
        assert_eq!((of("two", "8").mode, of(BUILT_IN, "8").mode), (ReaderMode::Vertical, ReaderMode::Vertical), "nobody knows whose it is");
        assert_eq!((of("two", "9").mode, of("two", "b").mode, of("two", "b").warmth), (ReaderMode::LeftToRight, ReaderMode::LongStrip, 0.2));
        assert_eq!((of("two", "a").dimming, of("two", "a").warmth, of("two", "a").side_padding_usage), (0.3, 0.0, MarginUsage::Always));
        let own = core.store.settings(&core.store.get_or_create_series_scope("two", "a").unwrap(), READER_PREFIX).unwrap();
        assert_eq!(own.len(), 3, "only what differs");
        assert_eq!(core.store.setting(OLD_READER_KEY).unwrap(), None);
        // Keys with the tracker, as only development builds before 0.2 wrote them.
        core.import_old_reader_settings(&json!({ "own": { "two/7": { "mode": "strip" }, "one/7": { "mode": "vertical" } }, "byTracker": true }).to_string()).unwrap();
        assert_eq!((of("one", "7").mode, of("two", "7").mode), (ReaderMode::LongStrip, ReaderMode::LongStrip), "what was here stays");
        assert_eq!(of("one", "7").warmth, 0.2, "and so does what the text doesn't have");
    }
}
