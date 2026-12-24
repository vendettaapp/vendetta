//! What a page of settings is made of. Both apps draw these, and answer with a `FormValue`.

use serde::Serialize;
use serde_json::{Value, json};

use crate::settings::pictures::{self, Picture, Pictured};
use crate::t;
use super::options::*;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormSection {
    pub title: Option<String>,
    pub footer: Option<String>,
    pub rows: Vec<FormRow>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormRow {
    /// Goes back with a change.
    pub id: String,
    pub label: String,
    pub enabled: bool,
    /// The name of one of Apple's SF Symbols.
    pub symbol: Option<String>,
    /// Set for this series only. `FormValue.usual` lets go of that.
    pub is_own: bool,
    pub control: FormControl,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormOption {
    pub value: String,
    pub label: String,
    /// When options have these, they are shown next to each other instead of in a menu.
    pub picture: Option<Picture>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FormControl {
    Switch { on: bool },
    Choice { value: String, options: Vec<FormOption> },
    Slider { value: f64, min: f64, max: f64, step: f64, text: String },
    Stepper { value: u32, min: u32, max: u32 },
    /// `#rrggbb`.
    Color { value: String },
    /// Asks first when there is a question.
    Action { destructive: bool, question: Option<FormQuestion> },
    /// Opens a screen that each app has.
    Link { destination: SettingsLink, detail: Option<String> },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormQuestion {
    pub title: String,
    pub message: String,
    pub button: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsLink {
    GenreColors,
    Themes,
    Tabs,
    /// The sections of the tracker's pages.
    Pages,
    Categories,
    Groups,
    /// Series that the reader isn't interested in.
    Unwanted,
    /// Pages of chapters that never show.
    HiddenPages,
    /// At the bottom of the reader.
    ReaderButtons,
    AppIcon,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FormValue {
    On { on: bool },
    Text { text: String },
    Number { number: f64 },
    /// What all series use. Only for settings of one series.
    Usual,
}

impl FormValue {
    pub(crate) fn json(self) -> Value {
        match self {
            Self::On { on } => json!(on),
            Self::Text { text } => json!(text),
            // Whole numbers have to stay whole for those settings that are.
            Self::Number { number } if number.fract() == 0.0 && number >= 0.0 => json!(number as u64),
            Self::Number { number } => json!(number),
            Self::Usual => Value::Null,
        }
    }
}

macro_rules! choice {
    ($id:literal, $label:expr, $value:expr, $type:ident) => {
        pick($id, $label, stored(&$value), $type::ALL.iter().map(|o| (stored(o), o.label())))
    };
}
pub(crate) use choice;

pub(crate) fn section(title: &str, footer: &str, rows: Vec<Option<FormRow>>) -> FormSection {
    let text = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    FormSection { title: text(title), footer: text(footer), rows: rows.into_iter().flatten().collect() }
}

pub(crate) fn row(id: &str, label: &str, control: FormControl) -> Option<FormRow> {
    Some(FormRow { id: id.to_owned(), label: label.to_owned(), enabled: true, symbol: None, is_own: false, control })
}

pub(crate) fn switch(id: &str, label: &str, on: bool) -> Option<FormRow> {
    row(id, label, FormControl::Switch { on })
}

pub(crate) fn percent(id: &str, label: &str, value: f64, (min, max): (f64, f64)) -> Option<FormRow> {
    row(id, label, FormControl::Slider { value, min, max, step: 0.05, text: format!("{:.0}%", value * 100.0) })
}

pub(crate) fn pick(id: &str, label: &str, value: impl ToString, options: impl IntoIterator<Item = (String, String)>) -> Option<FormRow> {
    let options = options.into_iter().map(|(value, label)| FormOption { value, label, picture: None }).collect();
    row(id, label, FormControl::Choice { value: value.to_string(), options })
}

/// The same, with a drawing of each.
pub(crate) fn draw(row: Option<FormRow>, picture: impl Fn(&str) -> Option<Picture>) -> Option<FormRow> {
    row.map(|mut row| {
        if let FormControl::Choice { options, .. } = &mut row.control {
            options.iter_mut().for_each(|o| o.picture = picture(&o.value));
        }
        row
    })
}

pub(crate) fn drawn<T: Pictured + serde::de::DeserializeOwned>(row: Option<FormRow>) -> Option<FormRow> {
    draw(row, |value| Some(serde_json::from_value::<T>(json!(value)).ok()?.picture()))
}

pub(crate) fn tap_zones(row: Option<FormRow>, swap: TapSwap, size: TapSize, mode: ReaderMode) -> Option<FormRow> {
    draw(row, |value| Some(pictures::taps(serde_json::from_value(json!(value)).ok()?, swap, size, mode)))
}

pub(crate) fn tap_sizes(row: Option<FormRow>, zones: TapZones, swap: TapSwap, mode: ReaderMode) -> Option<FormRow> {
    // What Automatic stands for, because the drawings are about the size.
    let zones = match zones {
        TapZones::Automatic if mode.is_strip() || mode == ReaderMode::Vertical => TapZones::LShape,
        TapZones::Automatic => TapZones::Sides,
        zones => zones,
    };
    draw(row, |value| Some(pictures::taps(zones, swap, serde_json::from_value(json!(value)).ok()?, mode))).filter(|_| zones != TapZones::Off)
}

/// A setting's name as it is stored.
pub(crate) fn stored(value: &impl Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

pub(crate) const TAPS: crate::texts::Text = t::settings::GREEN_GOES_ON_ORANGE_GOES_BACK;

/// Before the ids of settings that a tracker brings.
pub(crate) const OWN: &str = "own:";

/// Apple's own, by the setting they stand for.
pub(crate) const SYMBOLS: &[(&str, &str)] = &[
    ("mode", "book"),
    ("fit", "arrow.up.left.and.arrow.down.right"),
    ("start", "arrow.left.to.line"),
    ("wide", "rectangle.split.2x1"),
    ("splitsBackwards", "arrow.left.arrow.right"),
    ("spread", "book.pages"),
    ("coverAlone", "book.closed"),
    ("cropsPages", "crop"),
    ("swipeCloses", "arrow.down.to.line"),
    ("pageTaps", "hand.tap"),
    ("pageTapSize", "arrow.up.left.and.arrow.down.right"),
    ("pageInvert", "arrow.left.arrow.right"),
    ("pageSeconds", "timer"),
    ("padding", "arrow.right.and.line.vertical.and.arrow.left"),
    ("paddingUse", "rectangle.portrait.rotate"),
    ("stripGap", "arrow.up.and.down"),
    ("cropsStrips", "crop"),
    ("stripTaps", "hand.tap"),
    ("stripTapSize", "arrow.up.left.and.arrow.down.right"),
    ("stripInvert", "arrow.left.arrow.right"),
    ("tapScroll", "arrow.down.square"),
    ("scrollSpeed", "speedometer"),
    ("stopAfter", "moon.zzz"),
    ("hiddenPages", "eye.slash"),
    ("buttons", "rectangle.bottomthird.inset.filled"),
    ("backdrop", "circle.lefthalf.filled"),
    ("rotation", "rotate.right"),
    ("showsPageNumber", "number"),
    ("showsClock", "clock"),
    ("volumeKeys", "speaker.wave.2"),
    ("cutsGaps", "scissors"),
    ("contrast", "circle.lefthalf.striped.horizontal"),
    ("keepsAwake", "sun.max"),
    ("scrollHides", "eye.slash"),
    ("doubleTapZooms", "plus.magnifyingglass"),
    ("animatesTurns", "wand.and.rays"),
    ("dim", "moon"),
    ("warmth", "thermometer.medium"),
    ("grayscale", "camera.filters"),
    ("inverts", "circle.righthalf.filled"),
    ("sharpens", "sparkles"),
    ("fullSize", "photo"),
    ("ahead", "square.and.arrow.down"),
    ("aheadOnMobile", "antenna.radiowaves.left.and.right"),
    ("loadsNextChapter", "forward.end"),
    ("showsTurns", "rectangle.split.1x2"),
    ("skipsRead", "forward"),
    ("reset", "arrow.counterclockwise"),
    ("resetSeries", "arrow.counterclockwise"),
];
