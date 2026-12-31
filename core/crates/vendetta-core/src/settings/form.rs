//! The parts of a settings page. Both apps draw them and send changes back as a `FormValue`.

use serde::Serialize;
use serde_json::{Value, json};

use crate::t;
use crate::settings::illustrations::{self, Illustration, Illustrated};
use super::options::*;
use super::reader::ReaderOptions;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormSection {
    pub title: Option<String>,
    pub footer: Option<String>,
    pub rows: Vec<FormRow>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormRow {
    /// Identifies the setting when its value changes.
    pub id: String,
    pub label: String,
    pub is_enabled: bool,
    /// The name of an SF Symbol.
    pub symbol: Option<String>,
    /// Whether the series or kind that is being changed can have its own value.
    pub can_override: bool,
    /// Whether this series has its own value. `FormValue::Default` removes it.
    pub is_overridden: bool,
    /// Shown below the label when the open series or its kind overrides this value.
    pub note: Option<String>,
    pub control: FormControl,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormOption {
    pub value: String,
    pub label: String,
    /// Options with illustrations are shown side by side instead of in a menu.
    pub illustration: Option<Illustration>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FormControl {
    /// Asks for confirmation before it is turned on if there is a question.
    Switch { is_on: bool, question: Option<FormQuestion> },
    Choice { value: String, options: Vec<FormOption> },
    Slider { value: f64, min: f64, max: f64, step: f64, text: String },
    Stepper { value: u32, min: u32, max: u32 },
    /// `#rrggbb`.
    Color { value: String },
    /// Asks for confirmation if there is a question.
    Action { is_destructive: bool, question: Option<FormQuestion> },
    /// Opens another page of the reader's settings for the same scope.
    Page { part: ReaderSettingsPage },
    /// Opens a screen that both apps implement themselves.
    Link { destination: SettingsLink, detail: Option<String> },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FormQuestion {
    pub title: String,
    /// Can be empty.
    pub message: String,
    pub button: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsLink {
    GenreColors,
    Themes,
    Tabs,
    /// The sections on the tracker's pages.
    Pages,
    Categories,
    Groups,
    /// The series that the user isn't interested in.
    IgnoredSeries,
    /// Recent changes that can be undone.
    RecentChanges,
    /// When trackers were reached, and which changes they refused.
    Activity,
    /// What checks in the background found.
    LastChecks,
    /// The series without notifications, by the reason.
    SilentSeries,
    /// What the app did.
    Log,
    /// Sends the log to a computer while it is written.
    LogServer,
    /// Pages that are hidden in all chapters.
    HiddenPages,
    /// Reconstructs the drawing behind removed logos.
    Inpainting,
    /// The buttons in the bottom bar of the reader.
    ReaderButtons,
    /// The custom tap zones.
    PageTapZones,
    LongStripTapZones,
    AppIcon,
    /// For the screens of e-readers.
    Eink,
    /// The links that are shown on every series.
    CustomLinks,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FormValue {
    Toggle { is_on: bool },
    Text { text: String },
    Number { number: f64 },
    /// Removes the override, so that the inherited value applies. Only for settings of one series or kind.
    Default,
}

impl FormValue {
    pub(crate) fn into_json(self) -> Value {
        match self {
            Self::Toggle { is_on: on } => json!(on),
            Self::Text { text } => json!(text),
            // Integer settings can't be deserialized from a number with a fraction.
            Self::Number { number } if number.fract() == 0.0 && number >= 0.0 => json!(number as u64),
            Self::Number { number } => json!(number),
            Self::Default => Value::Null,
        }
    }
}

macro_rules! choice {
    ($id:literal, $label:expr, $value:expr, $type:ident) => {
        picker($id, $label, stored_name(&$value), $type::ALL.iter().map(|o| (stored_name(o), o.label())))
    };
}
pub(crate) use choice;

pub(crate) fn section(title: &str, footer: &str, rows: Vec<Option<FormRow>>) -> FormSection {
    let text = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    FormSection { title: text(title), footer: text(footer), rows: rows.into_iter().flatten().collect() }
}

pub(crate) fn row(id: &str, label: &str, control: FormControl) -> Option<FormRow> {
    Some(FormRow { id: id.to_owned(), label: label.to_owned(), is_enabled: true, symbol: None, can_override: false, is_overridden: false, note: None, control })
}

pub(crate) fn switch(id: &str, label: &str, on: bool) -> Option<FormRow> {
    row(id, label, FormControl::Switch { is_on: on, question: None })
}

pub(crate) fn percent(id: &str, label: &str, value: f64, (min, max): (f64, f64)) -> Option<FormRow> {
    row(id, label, FormControl::Slider { value, min, max, step: 0.05, text: format!("{:.0}%", value * 100.0) })
}

/// An hour of the day.
pub(crate) fn hour(id: &str, label: &str, value: u32) -> Option<FormRow> {
    picker(id, label, value, (0..24).map(|h| (h.to_string(), format!("{h}:00"))))
}

pub(crate) fn picker(id: &str, label: &str, value: impl ToString, options: impl IntoIterator<Item = (String, String)>) -> Option<FormRow> {
    let options = options.into_iter().map(|(value, label)| FormOption { value, label, illustration: None }).collect();
    row(id, label, FormControl::Choice { value: value.to_string(), options })
}

/// Adds an illustration to each option.
pub(crate) fn with_illustrations(row: Option<FormRow>, illustration: impl Fn(&str) -> Option<Illustration>) -> Option<FormRow> {
    row.map(|mut row| {
        if let FormControl::Choice { options, .. } = &mut row.control {
            options.iter_mut().for_each(|o| o.illustration = illustration(&o.value));
        }
        row
    })
}

pub(crate) fn illustrated<T: Illustrated + serde::de::DeserializeOwned>(row: Option<FormRow>) -> Option<FormRow> {
    with_illustrations(row, |value| Some(serde_json::from_value::<T>(json!(value)).ok()?.illustration()))
}

pub(crate) fn tap_zones(row: Option<FormRow>, o: &ReaderOptions, mode: ReaderMode) -> Option<FormRow> {
    with_illustrations(row, |value| Some(illustrations::tap_zones(serde_json::from_value(json!(value)).ok()?, None, o, mode)))
}

pub(crate) fn tap_sizes(row: Option<FormRow>, o: &ReaderOptions, mode: ReaderMode) -> Option<FormRow> {
    // These illustrations show the size of the zones.
    let zones = if mode.is_long_strip() { o.long_strip_tap_zones } else { o.page_tap_zones }.resolve_automatic(mode);
    with_illustrations(row, |value| Some(illustrations::tap_zones(zones, serde_json::from_value(json!(value)).ok(), o, mode))).filter(|_| zones != TapZones::Off)
}

pub(crate) fn tap_inversions(row: Option<FormRow>, o: &ReaderOptions, mode: ReaderMode) -> Option<FormRow> {
    with_illustrations(row, |value| {
        let swap = serde_json::from_value(json!(value)).ok()?;
        let o = if mode.is_long_strip() { ReaderOptions { long_strip_tap_inversion: swap, ..o.clone() } } else { ReaderOptions { page_tap_inversion: swap, ..o.clone() } };
        Some(illustrations::tap_zones(if mode.is_long_strip() { o.long_strip_tap_zones } else { o.page_tap_zones }.resolve_automatic(mode), None, &o, mode))
    })
}

impl FormControl {
    /// The current value as text.
    pub(crate) fn value_text(&self) -> Option<String> {
        match self {
            Self::Switch { is_on: on, .. } => Some(if *on { t::settings::ON } else { t::settings::OFF }.get().to_owned()),
            Self::Choice { value, options } => options.iter().find(|o| o.value == *value).map(|o| o.label.clone()),
            Self::Slider { text, .. } => Some(text.clone()),
            Self::Stepper { value, .. } => Some(value.to_string()),
            _ => None,
        }
    }
}

/// The stored name of an enum case.
pub(crate) fn stored_name(value: &impl Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// The prefix of the ids of settings that a tracker defines.
pub(crate) const TRACKER_SETTING_PREFIX: &str = "own:";

/// SF Symbols by the id of the setting.
pub(crate) const SYMBOLS: &[(&str, &str)] = &[
    ("part.pages", "book.pages"),
    ("part.strips", "arrow.up.and.down"),
    ("part.taps", "hand.tap"),
    ("part.screen", "slider.horizontal.3"),
    ("part.colours", "camera.filters"),
    ("part.chapters", "list.bullet"),
    ("part.erasing", "eraser"),
    ("mode", "book"),
    ("fit", "arrow.up.left.and.arrow.down.right"),
    ("landscapeFit", "rectangle.portrait.rotate"),
    ("pageTurn", "book.pages"),
    ("readsPanels", "rectangle.3.group"),
    ("keepsZoom", "plus.magnifyingglass"),
    ("wide", "rectangle.split.2x1"),
    ("splitsBackwards", "arrow.left.arrow.right"),
    ("keepsDrawings", "photo"),
    ("spread", "book.pages"),
    ("coverAlone", "book.closed"),
    ("cropsPages", "crop"),
    ("pageCropStrength", "slider.horizontal.3"),
    ("cropByHand", "rectangle.dashed"),
    ("cropsAlike", "square.on.square"),
    ("rebuildsPages", "square.split.1x2"),
    ("swipeCloses", "arrow.down.to.line"),
    ("pageTaps", "hand.tap"),
    ("pageTapSize", "arrow.up.left.and.arrow.down.right"),
    ("pageInvert", "arrow.left.arrow.right"),
    ("padding", "arrow.right.and.line.vertical.and.arrow.left"),
    ("paddingUse", "rectangle.portrait.rotate"),
    ("stripGap", "arrow.up.and.down"),
    ("stripWide", "rectangle.split.2x1"),
    ("cropsStrips", "crop"),
    ("stripCropStrength", "slider.horizontal.3"),
    ("stripTaps", "hand.tap"),
    ("stripTapSize", "arrow.up.left.and.arrow.down.right"),
    ("stripInvert", "arrow.left.arrow.right"),
    ("tapScroll", "arrow.down.square"),
    ("cleansScans", "wand.and.stars"),
    ("stopAfter", "moon.zzz"),
    ("hiddenPages", "eye.slash"),
    ("buttons", "rectangle.bottomthird.inset.filled"),
    ("backdrop", "circle.lefthalf.filled"),
    ("rotation", "rotate.right"),
    ("showsPageNumber", "number"),
    ("showsClock", "clock"),
    ("showsPercent", "percent"),
    ("showsChapter", "book.closed"),
    ("showsTimeLeft", "hourglass"),
    ("linePlace", "rectangle.bottomthird.inset.filled"),
    ("lineSize", "textformat.size"),
    ("volumeKeys", "speaker.wave.2"),
    ("disablesZoomOut", "minus.magnifyingglass"),
    ("cutsGaps", "scissors"),
    ("stopsAtBreaks", "arrow.down.to.line"),
    ("contrast", "circle.lefthalf.striped.horizontal"),
    ("keepsAwake", "sun.max"),
    ("showsBehindCamera", "arrow.up.left.and.arrow.down.right"),
    ("rubsErase", "eraser"),
    ("asksAboutRepeats", "arrow.counterclockwise"),
    ("painter", "paintbrush"),
    ("doubleTapZooms", "hand.tap.fill"),
    ("hold", "hand.point.up.left"),
    ("iphoneVolumeKeys", "speaker.wave.2"),
    ("showsProgress", "ruler"),
    ("darkenWhen", "moon.stars"),
    ("nightFrom", "sunset"),
    ("nightTo", "sunrise"),
    ("readPoint", "checkmark.circle"),
    ("twoFingers", "hand.pinch"),
    ("pageZones", "squareshape.split.3x3"),
    ("stripZones", "squareshape.split.3x3"),
    ("animatesTurns", "wand.and.rays"),
    ("dim", "moon"),
    ("ownBrightness", "sun.max"),
    ("brightness", "sun.min"),
    ("warmth", "thermometer.medium"),
    ("grayscale", "camera.filters"),
    ("inverts", "circle.righthalf.filled"),
    ("sharpens", "sparkles"),
    ("fullSize", "photo"),
    ("ahead", "square.and.arrow.down"),
    ("aheadOnMobile", "antenna.radiowaves.left.and.right"),
    ("showsTurns", "rectangle.split.1x2"),
    ("skipsRead", "forward"),
    ("skipsFiltered", "line.3.horizontal.decrease"),
    ("reset", "arrow.counterclockwise"),
    ("resetSeries", "arrow.counterclockwise"),
    ("useForAll", "checkmark.circle"),
];
