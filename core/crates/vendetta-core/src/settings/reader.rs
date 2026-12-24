//! Settings of the reader, for every series and for single ones.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::settings::buttons::{self, ReaderButton};
use crate::t;
use super::form::*;
use super::options::*;

pub(crate) const READER: &str = "reader";

impl AfterReading {
    /// How many of the chapters read last stay. Nothing when all do.
    pub(crate) fn kept(self) -> Option<usize> {
        match self {
            Self::Keep => None,
            Self::Remove => Some(0),
            Self::Keep1 => Some(1),
            Self::Keep3 => Some(3),
            Self::Keep5 => Some(5),
        }
    }
}

/// Some settings with several choices were switches once.
pub(crate) fn once_a_switch<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(from: D, was: fn(bool) -> T) -> std::result::Result<T, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Bool(on) => was(on),
        value => serde_json::from_value(value).map_err(serde::de::Error::custom)?,
    })
}

pub(crate) fn after_reading<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<AfterReading, D::Error> {
    once_a_switch(from, |on| if on { AfterReading::Remove } else { AfterReading::Keep })
}

pub(crate) fn unread_mark<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<UnreadMark, D::Error> {
    once_a_switch(from, |on| if on { UnreadMark::Number } else { UnreadMark::Off })
}

#[uniffi::export]
impl StopAfter {
    /// Nothing when it goes on.
    pub fn seconds(&self) -> Option<u32> {
        match self {
            Self::Never => None,
            Self::Quarter => Some(15 * 60),
            Self::Half => Some(30 * 60),
            Self::Hour => Some(3600),
            Self::TwoHours => Some(2 * 3600),
        }
    }
}

#[uniffi::export]
impl ReaderMode {
    pub fn is_strip(&self) -> bool {
        matches!(self, Self::Strip | Self::StripWithGaps)
    }
}

impl TapSize {
    /// From an edge of the screen, as a part of it.
    pub(crate) fn reach(self) -> f64 {
        match self {
            Self::Small => 0.2,
            Self::Medium => 1.0 / 3.0,
            Self::Large => 0.42,
        }
    }
}

impl TapZones {
    /// As in `ReaderOptions::step`. The shapes are for reading left to right, and the other way round in `RightToLeft`.
    pub(crate) fn step(self, mode: ReaderMode, swap: TapSwap, size: TapSize, x: f64, y: f64) -> i32 {
        let is_mirrored = (mode == ReaderMode::RightToLeft) != matches!(swap, TapSwap::Horizontal | TapSwap::Both);
        let x = if is_mirrored { 1.0 - x } else { x };
        let y = if matches!(swap, TapSwap::Vertical | TapSwap::Both) { 1.0 - y } else { y };
        let reach = size.reach();
        let (left, right, top, bottom) = (x < reach, x > 1.0 - reach, y < reach, y > 1.0 - reach);
        let pick = |back: bool, forward: bool| if back { -1 } else { i32::from(forward) };
        match self {
            Self::Automatic if mode.is_strip() || mode == ReaderMode::Vertical => Self::LShape.step(ReaderMode::Vertical, TapSwap::None, size, x, y),
            Self::Automatic | Self::Sides => pick(left, right),
            Self::LShape => pick(top || (left && !bottom), bottom || right),
            Self::Kindle if y < 0.2 => 0,
            Self::Kindle => pick(left, true),
            Self::Edges if left || right => 1,
            Self::Edges => pick(bottom, false),
            Self::Off => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct ReaderOptions {
    pub mode: ReaderMode,
    pub backdrop: ReaderBackdrop,
    pub rotation: ReaderRotation,
    pub shows_page_number: bool,
    /// The time and the battery, next to the page number.
    pub shows_clock: bool,
    pub keeps_awake: bool,
    pub full_size: bool,
    pub sharpens: bool,
    pub scroll_hides: bool,
    pub double_tap_zooms: bool,
    pub animates_turns: bool,
    pub volume_keys: VolumeKeys,
    /// At the bottom, for all series.
    pub buttons: Vec<ReaderButton>,

    // Pages
    pub fit: PageFit,
    pub start: PageStart,
    pub wide: WidePages,
    pub splits_backwards: bool,
    pub spread: TwoPages,
    pub cover_alone: bool,
    pub crops_pages: bool,
    pub page_taps: TapZones,
    pub page_tap_size: TapSize,
    pub page_invert: TapSwap,
    pub swipe_closes: bool,
    /// Seconds a page stays when pages turn by themselves.
    pub page_seconds: f64,

    // Strips
    /// At each side, as a part of the width.
    pub padding: f64,
    pub padding_use: MarginUse,
    /// Between the pages of strips with gaps.
    pub strip_gap: f64,
    pub crops_strips: bool,
    /// Long stretches of one colour between the pictures become short.
    pub cuts_gaps: bool,
    pub strip_taps: TapZones,
    pub strip_tap_size: TapSize,
    pub strip_invert: TapSwap,
    /// A part of the screen's height.
    pub tap_scroll: f64,
    /// Points a second when the strip moves by itself.
    pub scroll_speed: f64,
    pub stop_after: StopAfter,

    // Chapters
    pub shows_turns: bool,
    pub skips_read: bool,
    /// Pages loaded ahead.
    pub ahead: u32,
    /// Otherwise only one page, and no chapter early, away from Wi-Fi.
    pub ahead_on_mobile: bool,
    pub loads_next_chapter: bool,

    // Colours
    pub dim: f64,
    pub warmth: f64,
    /// 1 leaves it as it is.
    pub contrast: f64,
    pub grayscale: bool,
    pub inverts: bool,
}

impl Default for ReaderOptions {
    fn default() -> Self {
        Self {
            mode: ReaderMode::Automatic,
            backdrop: ReaderBackdrop::Black,
            rotation: ReaderRotation::Free,
            shows_page_number: true,
            shows_clock: false,
            keeps_awake: true,
            full_size: false,
            sharpens: false,
            scroll_hides: true,
            double_tap_zooms: true,
            animates_turns: true,
            volume_keys: VolumeKeys::On,
            buttons: buttons::USUAL.to_vec(),
            fit: PageFit::Screen,
            start: PageStart::Automatic,
            wide: WidePages::Whole,
            splits_backwards: false,
            spread: TwoPages::Landscape,
            cover_alone: true,
            crops_pages: false,
            page_taps: TapZones::Automatic,
            page_tap_size: TapSize::Medium,
            page_invert: TapSwap::None,
            swipe_closes: true,
            page_seconds: 8.0,
            padding: 0.0,
            padding_use: MarginUse::Always,
            strip_gap: 12.0,
            crops_strips: false,
            cuts_gaps: false,
            strip_taps: TapZones::Automatic,
            strip_tap_size: TapSize::Medium,
            strip_invert: TapSwap::None,
            tap_scroll: 0.75,
            scroll_speed: 80.0,
            stop_after: StopAfter::Never,
            shows_turns: true,
            skips_read: false,
            ahead: 6,
            ahead_on_mobile: true,
            loads_next_chapter: true,
            dim: 0.0,
            warmth: 0.0,
            contrast: 1.0,
            grayscale: false,
            inverts: false,
        }
    }
}

#[uniffi::export]
impl ReaderOptions {
    /// What a tap does: 1 for forward, -1 for back, 0 for the controls. `x` and `y` go from 0 to 1.
    pub fn step(&self, mode: ReaderMode, x: f64, y: f64) -> i32 {
        if mode.is_strip() { self.strip_taps.step(mode, self.strip_invert, self.strip_tap_size, x, y) } else { self.page_taps.step(mode, self.page_invert, self.page_tap_size, x, y) }
    }
    /// Without what doesn't change how pages are drawn and laid out, so that moving a slider doesn't start pages over.
    pub fn for_pages(&self) -> ReaderOptions {
        let usual = Self::default();
        Self {
            dim: 0.0,
            warmth: 0.0,
            contrast: 1.0,
            grayscale: false,
            inverts: false,
            shows_clock: false,
            volume_keys: usual.volume_keys,
            buttons: usual.buttons,
            scroll_speed: usual.scroll_speed,
            stop_after: usual.stop_after,
            page_seconds: usual.page_seconds,
            tap_scroll: usual.tap_scroll,
            ahead: usual.ahead,
            ahead_on_mobile: usual.ahead_on_mobile,
            ..self.clone()
        }
    }
}

/// How the reader behaves for all series, and what is different for some.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Reading {
    all: ReaderOptions,
    /// By series, only what was set for it, under the names in `ReaderOptions`.
    own: HashMap<String, Map<String, Value>>,
    /// From before a series could have single settings of its own.
    #[serde(skip_serializing)]
    modes: HashMap<String, ReaderMode>,
}

impl Reading {
    /// Series used to have either only a mode or a copy of everything.
    fn renewed(mut self) -> Self {
        for (series, mode) in std::mem::take(&mut self.modes) {
            self.own.entry(series).or_default().insert("mode".to_owned(), json!(mode));
        }
        if let Ok(Value::Object(all)) = serde_json::to_value(&self.all) {
            for own in self.own.values_mut().filter(|o| o.len() + 5 > all.len()) {
                own.retain(|id, value| all.get(id) != Some(value));
            }
        }
        self.own.retain(|_, own| !own.is_empty());
        self
    }
    fn has_own(&self, series: Option<&str>, id: &str) -> bool {
        series.and_then(|s| self.own.get(s)).is_some_and(|own| own.contains_key(id))
    }
    fn options(&self, series: Option<&str>) -> ReaderOptions {
        let Some(own) = series.and_then(|s| self.own.get(s)) else { return self.all.clone() };
        let Ok(Value::Object(mut all)) = serde_json::to_value(&self.all) else { return self.all.clone() };
        all.extend(own.clone());
        serde_json::from_value(Value::Object(all)).unwrap_or_else(|_| self.all.clone())
    }
    /// Without a value it follows all series again.
    fn set(&mut self, series: &str, id: &str, value: Option<FormValue>) -> Result<()> {
        let own = self.own.entry(series.to_owned()).or_default();
        match value {
            Some(value) => {
                // Only what can be read again.
                changed(&self.all, id, value.clone())?;
                own.insert(id.to_owned(), value.json());
            }
            None => drop(own.remove(id)),
        }
        self.own.retain(|_, own| !own.is_empty());
        Ok(())
    }
}

pub(crate) fn reader_sections(o: &ReaderOptions, mode: Option<ReaderMode>) -> Vec<FormSection> {
    let mut form = vec![];
    if mode.is_none_or(|m| !m.is_strip()) {
        form.push(section(t::settings::PAGES.get(), "", vec![
            drawn::<PageFit>(choice!("fit", t::settings::SIZE.get(), o.fit, PageFit)),
            choice!("start", t::settings::START_AT.get(), o.start, PageStart).filter(|_| o.fit != PageFit::Screen),
            drawn::<WidePages>(choice!("wide", t::settings::WIDE_PAGES.get(), o.wide, WidePages)),
            switch("splitsBackwards", t::settings::SWAP_THE_HALVES.get(), o.splits_backwards).filter(|_| o.wide == WidePages::Split),
            drawn::<TwoPages>(choice!("spread", t::settings::TWO_PAGES.get(), o.spread, TwoPages)).filter(|_| mode != Some(ReaderMode::Vertical)),
            switch("coverAlone", t::settings::FIRST_PAGE_ALONE.get(), o.cover_alone).filter(|_| o.spread != TwoPages::Never && mode != Some(ReaderMode::Vertical)),
            switch("cropsPages", t::settings::CROP_BORDERS.get(), o.crops_pages),
            switch("swipeCloses", t::settings::SWIPE_DOWN_TO_CLOSE.get(), o.swipe_closes),
        ]));
        let shape = mode.unwrap_or(ReaderMode::LeftToRight);
        form.push(section(if mode.is_none() { t::settings::TAPS_ON_PAGES.get() } else { t::settings::TAPS.get() }, TAPS.get(), vec![
            tap_zones(choice!("pageTaps", t::settings::TAP_ZONES.get(), o.page_taps, TapZones), o.page_invert, o.page_tap_size, shape),
            tap_sizes(choice!("pageTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.page_tap_size, TapSize), o.page_taps, o.page_invert, shape),
            choice!("pageInvert", t::settings::SWAP_SIDES.get(), o.page_invert, TapSwap).filter(|_| o.page_taps != TapZones::Off),
        ]));
    }
    if mode.is_none_or(|m| m.is_strip()) {
        form.push(section(t::settings::STRIPS.get(), "", vec![
            percent("padding", t::settings::SIDE_MARGINS.get(), o.padding, (0.0, 0.3)),
            choice!("paddingUse", t::settings::USE_THEM.get(), o.padding_use, MarginUse).filter(|_| o.padding > 0.0),
            row("stripGap", t::settings::GAPS_BETWEEN_PAGES.get(), FormControl::Slider { value: o.strip_gap, min: 4.0, max: 60.0, step: 2.0, text: format!("{:.0}", o.strip_gap) })
                .filter(|_| mode != Some(ReaderMode::Strip)),
            switch("cropsStrips", t::settings::CROP_BORDERS.get(), o.crops_strips),
            switch("cutsGaps", t::settings::SHORTEN_EMPTY_STRETCHES.get(), o.cuts_gaps),
        ]));
        form.push(section(if mode.is_none() { t::settings::TAPS_ON_STRIPS.get() } else { t::settings::TAPS.get() }, TAPS.get(), vec![
            tap_zones(choice!("stripTaps", t::settings::TAP_ZONES.get(), o.strip_taps, TapZones), o.strip_invert, o.strip_tap_size, ReaderMode::Strip),
            tap_sizes(choice!("stripTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.strip_tap_size, TapSize), o.strip_taps, o.strip_invert, ReaderMode::Strip),
            choice!("stripInvert", t::settings::SWAP_SIDES.get(), o.strip_invert, TapSwap).filter(|_| o.strip_taps != TapZones::Off),
            percent("tapScroll", t::settings::TAP_SCROLLS.get(), o.tap_scroll, (0.25, 1.0)).filter(|_| o.strip_taps != TapZones::Off),
        ]));
    }
    form.push(section(t::settings::AUTOMATIC_READING.get(), "", vec![
        row("pageSeconds", t::settings::TURN_PAGES_AFTER.get(), FormControl::Slider { value: o.page_seconds, min: 2.0, max: 60.0, step: 1.0, text: t::settings::seconds(format!("{:.0}", o.page_seconds)) })
            .filter(|_| mode.is_none_or(|m| !m.is_strip())),
        row("scrollSpeed", t::settings::SCROLLING_SPEED.get(), FormControl::Slider {
            value: o.scroll_speed, min: 20.0, max: 400.0, step: 10.0, text: format!("{:.0}%", o.scroll_speed / 80.0 * 100.0),
        }).filter(|_| mode.is_none_or(|m| m.is_strip())),
        choice!("stopAfter", t::settings::STOP_AFTER.get(), o.stop_after, StopAfter),
    ]));
    form.push(section(t::settings::SCREEN.get(), "", vec![
        drawn::<ReaderBackdrop>(choice!("backdrop", t::settings::BACKGROUND.get(), o.backdrop, ReaderBackdrop)),
        choice!("rotation", t::settings::ORIENTATION.get(), o.rotation, ReaderRotation),
        switch("showsPageNumber", t::settings::PAGE_NUMBER.get(), o.shows_page_number),
        switch("showsClock", t::settings::CLOCK_AND_BATTERY.get(), o.shows_clock),
        switch("keepsAwake", t::settings::KEEP_SCREEN_ON.get(), o.keeps_awake),
        switch("scrollHides", t::settings::HIDE_CONTROLS_WHEN_MOVING.get(), o.scroll_hides),
        switch("doubleTapZooms", t::settings::DOUBLE_TAP_TO_ZOOM.get(), o.double_tap_zooms),
        switch("animatesTurns", t::settings::ANIMATE_TAPS.get(), o.animates_turns),
        choice!("volumeKeys", t::settings::VOLUME_KEYS.get(), o.volume_keys, VolumeKeys).filter(|_| cfg!(any(target_os = "android", test))),
    ]));
    form.push(section(t::settings::COLOURS.get(), "", vec![
        percent("dim", t::settings::DIM.get(), o.dim, (0.0, 0.8)),
        percent("warmth", t::settings::WARMTH.get(), o.warmth, (0.0, 1.0)),
        percent("contrast", t::settings::CONTRAST.get(), o.contrast, (0.5, 1.5)),
        switch("grayscale", t::settings::BLACK_AND_WHITE.get(), o.grayscale),
        switch("inverts", t::settings::INVERT.get(), o.inverts),
    ]));
    form.push(section(t::settings::QUALITY.get(), t::settings::VERY_LARGE_PAGES_ARE_MADE_SMALLER.get(), vec![
        switch("sharpens", t::settings::SHARPEN.get(), o.sharpens),
        switch("fullSize", t::settings::FULL_RESOLUTION.get(), o.full_size),
    ]));
    let ahead = t::settings::load_ahead(o.ahead.into());
    form.push(section(t::settings::CHAPTERS.get(), t::settings::WITHOUT_BREAKS_CHAPTERS_RUN_INTO_EACH.get(), vec![
        row("ahead", &ahead, FormControl::Stepper { value: o.ahead, min: 1, max: 30 }),
        switch("aheadOnMobile", t::settings::LOAD_AHEAD_ON_MOBILE_DATA.get(), o.ahead_on_mobile),
        switch("loadsNextChapter", t::settings::LOAD_NEXT_CHAPTER_EARLY.get(), o.loads_next_chapter),
        switch("showsTurns", t::settings::ALWAYS_SHOW_CHAPTER_BREAKS.get(), o.shows_turns),
        switch("skipsRead", t::settings::SKIP_READ_CHAPTERS.get(), o.skips_read),
    ]));
    form
}

#[uniffi::export]
impl Vendetta {
    /// What counts while a series is read, or for all of them.
    pub fn reader_options(&self, series: Option<String>) -> Result<ReaderOptions> {
        Ok(self.reading()?.options(series.as_deref()))
    }
    /// Nothing goes back to what all series use.
    pub fn set_reader_mode(&self, series: String, mode: Option<ReaderMode>) -> Result<()> {
        self.change_reader(Some(series), "mode".to_owned(), mode.map_or(FormValue::Usual, |m| FormValue::Text { text: stored(&m) }))
    }
    /// `usual` is the mode that Automatic stands for in the series. Without a series it is the one being read in, for
    /// only what matters there, or Automatic for everything there is.
    pub fn reader_form(&self, series: Option<String>, usual: ReaderMode) -> Result<Vec<FormSection>> {
        let reading = self.reading()?;
        let series = series.as_deref();
        let options = reading.options(series);
        let modes = ReaderMode::ALL.iter().map(|m| {
            let is_known = series.is_some() && *m == ReaderMode::Automatic && usual != ReaderMode::Automatic;
            (stored(m), if is_known { t::settings::automatic_with(usual.label()) } else { m.label() })
        });
        let footer = if series.is_some() {
            t::settings::ONLY_FOR_THIS_SERIES_WHAT_YOU.get()
        } else {
            t::settings::FOR_ALL_SERIES_EXCEPT_WHERE_ONE.get()
        };
        let mut form = vec![section("", footer, vec![drawn::<ReaderMode>(pick("mode", t::settings::READING_MODE.get(), stored(&options.mode), modes))])];
        let mode = match series {
            Some(_) if options.mode != ReaderMode::Automatic => options.mode,
            _ => usual,
        };
        form.extend(reader_sections(&options, Some(mode).filter(|m| *m != ReaderMode::Automatic)));
        if series.is_none() {
            let hidden = self.hidden_pages()?.len();
            form.push(section("", "", vec![
                row("buttons", t::settings::READER_BUTTONS.get(), FormControl::Link { destination: SettingsLink::ReaderButtons, detail: None }),
                row("hiddenPages", t::settings::HIDDEN_PAGES.get(), FormControl::Link { destination: SettingsLink::HiddenPages, detail: Some(hidden.to_string()) }).filter(|_| hidden > 0 && usual == ReaderMode::Automatic),
            ]));
        }
        let reset = |label: &str, enabled| row("reset", label, FormControl::Action { destructive: true, question: None }).map(|r| FormRow { enabled, ..r });
        if let Some(series) = series {
            form.push(section("", "", vec![reset(t::settings::RESET_THIS_SERIES.get(), reading.own.contains_key(series))]));
        } else if usual == ReaderMode::Automatic {
            let own = row("resetSeries", t::settings::RESET_ALL_SERIES.get(), FormControl::Action {
                destructive: true,
                question: Some(FormQuestion {
                    title: t::settings::RESET_ALL_SERIES_2.get().to_owned(),
                    message: t::settings::THOSE_WITH_SETTINGS_OF_THEIR_OWN.get().to_owned(),
                    button: t::settings::RESET.get().to_owned(),
                }),
            });
            form.push(section("", "", vec![
                reset(t::settings::RESET_READER_SETTINGS.get(), options != ReaderOptions::default()),
                own.map(|r| FormRow { enabled: !reading.own.is_empty(), ..r }),
            ]));
        }
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            row.symbol = SYMBOLS.iter().find(|(id, _)| *id == row.id).map(|(_, symbol)| (*symbol).to_owned());
            row.is_own = reading.has_own(series, &row.id);
        }
        Ok(form)
    }
    pub fn change_reader(&self, series: Option<String>, id: String, value: FormValue) -> Result<()> {
        let mut reading = self.reading()?;
        match (id.as_str(), series.as_deref(), value) {
            ("reset", Some(series), _) => drop(reading.own.remove(series)),
            ("reset", None, _) => reading.all = ReaderOptions::default(),
            ("resetSeries", ..) => reading.own.clear(),
            (id, Some(series), FormValue::Usual) => reading.set(series, id, None)?,
            (id, Some(series), value) => reading.set(series, id, Some(value))?,
            (id, None, value) => reading.all = changed(&reading.all, id, value)?,
        }
        self.store_options(READER, &reading)
    }
}

/// `options` with one of them changed, by its stored name.
pub(crate) fn changed<T: Serialize + serde::de::DeserializeOwned>(options: &T, id: &str, value: FormValue) -> Result<T> {
    let mut all = serde_json::to_value(options).map_err(CoreError::internal)?;
    let place = all.get_mut(id).ok_or_else(|| CoreError::internal(format!("There is no setting called {id}")))?;
    *place = value.json();
    serde_json::from_value(all).map_err(CoreError::internal)
}

impl Vendetta {
    pub(crate) fn reading(&self) -> Result<Reading> {
        Ok(self.stored_options::<Reading>(READER)?.renewed())
    }
    /// What all series use.
    pub(crate) fn change_reading(&self, change: impl FnOnce(&mut ReaderOptions)) -> Result<()> {
        let mut reading = self.reading()?;
        change(&mut reading.all);
        self.store_options(READER, &reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    fn rows(form: &[FormSection]) -> Vec<FormRow> {
        form.iter().flat_map(|s| s.rows.clone()).collect()
    }

    #[test]
    fn series_read_differently() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let of = |series: &str| core.reader_options(Some(series.to_owned())).unwrap();
        let change = |series: Option<&str>, id: &str, value| core.change_reader(series.map(str::to_owned), id.to_owned(), value).unwrap();
        core.set_reader_mode("a".to_owned(), Some(ReaderMode::Strip)).unwrap();
        assert_eq!((of("a").mode, of("b").mode), (ReaderMode::Strip, ReaderMode::Automatic));
        change(None, "dim", FormValue::Number { number: 0.5 });
        assert_eq!(of("a").dim, 0.5);
        change(Some("a"), "dim", FormValue::Number { number: 0.0 });
        assert_eq!((of("a").dim, of("b").dim), (0.0, 0.5));
        let own = || rows(&core.reader_form(Some("a".to_owned()), ReaderMode::Vertical).unwrap()).into_iter().filter(|r| r.is_own).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(own(), ["mode", "dim"]);
        change(Some("a"), "dim", FormValue::Usual);
        assert_eq!((of("a").dim, own()), (0.5, vec!["mode".to_owned()]));
        assert!(core.change_reader(Some("a".to_owned()), "dim".to_owned(), FormValue::Text { text: "x".to_owned() }).is_err());
        change(Some("a"), "reset", FormValue::On { on: true });
        assert_eq!(of("a").mode, ReaderMode::Automatic);
        assert_eq!(of("a").dim, 0.5);
    }

    #[test]
    fn older_series_keep_their_settings() {
        let own = json!(ReaderOptions { dim: 0.3, crops_pages: true, ..ReaderOptions::default() });
        let old: Reading = serde_json::from_value(json!({ "all": { "warmth": 0.2 }, "own": { "a": own }, "modes": { "b": "strip" } })).unwrap();
        let now = old.renewed();
        assert_eq!((now.options(Some("a")).dim, now.options(Some("a")).warmth, now.own["a"].len()), (0.3, 0.0, 3));
        assert_eq!((now.options(Some("b")).mode, now.options(Some("b")).warmth), (ReaderMode::Strip, 0.2));
        let again: Reading = serde_json::from_value(json!(now)).unwrap();
        assert_eq!(again.renewed().own, now.own);
    }

    #[test]
    fn reader_settings_have_symbols_and_drawings() {
        let fixture = Fixture::new();
        let all = rows(&fixture.open().reader_form(None, ReaderMode::Automatic).unwrap());
        assert!(all.iter().all(|r| r.symbol.is_some()), "{:?}", all.iter().find(|r| r.symbol.is_none()));
        for row in all {
            if let FormControl::Choice { options, .. } = row.control {
                assert!(options.iter().all(|o| o.picture.is_some() == options[0].picture.is_some()), "{}", row.id);
            }
        }
    }

    #[test]
    fn taps() {
        let step = |zones: TapZones, mode, swap, x, y| zones.step(mode, swap, TapSize::Medium, x, y);
        let (ltr, rtl) = (ReaderMode::LeftToRight, ReaderMode::RightToLeft);
        assert_eq!([0.1, 0.5, 0.9].map(|x| step(TapZones::Automatic, ltr, TapSwap::None, x, 0.5)), [-1, 0, 1]);
        assert_eq!([0.1, 0.5, 0.9].map(|x| step(TapZones::Automatic, rtl, TapSwap::None, x, 0.5)), [1, 0, -1]);
        assert_eq!(step(TapZones::Automatic, rtl, TapSwap::Horizontal, 0.1, 0.5), -1);
        assert_eq!([0.1, 0.5, 0.9].map(|y| step(TapZones::Automatic, ReaderMode::Strip, TapSwap::None, 0.5, y)), [-1, 0, 1]);
        assert_eq!(step(TapZones::Automatic, ReaderMode::Strip, TapSwap::Vertical, 0.5, 0.1), 1);
        let sized = |size, x| ReaderOptions { page_tap_size: size, ..ReaderOptions::default() }.step(ltr, x, 0.5);
        assert_eq!([TapSize::Small, TapSize::Medium, TapSize::Large].map(|size| sized(size, 0.7)), [0, 1, 1]);
        assert_eq!([TapSize::Small, TapSize::Medium, TapSize::Large].map(|size| sized(size, 0.4)), [0, 0, -1]);
    }
}
