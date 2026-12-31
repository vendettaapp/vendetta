//! The settings of the reader: what they are, and how they are stored for all series, a kind or one.

use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::log::{self, LogArea};
use crate::reader::chapter_crop::CropMargins;
use crate::reader::long_strips::LongStripTap;
use crate::reader::cropping::CropRect;
use crate::reader::chapter_transitions::{ChapterTransitionStyle, deserialize_transition_style};
use crate::reader::inputs::{InputAction, DEFAULT_PAGE_ZONES, DEFAULT_LONG_STRIP_ZONES, deserialize_double_tap};
use crate::settings::buttons::{self, ReaderButton};
use crate::settings::illustrations::{self, Illustration};
use crate::t;
use super::app::{GLOBAL_SCOPE, to_json_map};
use super::form::*;
use super::layers::{Layers, ALL_KIND_SCOPES, ALL_SERIES_SCOPES, READER_PREFIX, ReaderScope};
use super::options::*;

const TUTORIAL_SHOWN_KEY: &str = "tapsTold";

impl AfterReading {
    /// How many of the last read chapters stay downloaded. `None` keeps all.
    pub(crate) fn kept_count(self) -> Option<usize> {
        match self {
            Self::Keep => None,
            Self::Remove => Some(0),
            Self::Keep1 => Some(1),
            Self::Keep3 => Some(3),
            Self::Keep5 => Some(5),
        }
    }
}

/// Deserializes a setting with several options that used to be a switch.
pub(crate) fn from_former_switch<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(from: D, was: fn(bool) -> T) -> std::result::Result<T, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Bool(on) => was(on),
        value => serde_json::from_value(value).map_err(serde::de::Error::custom)?,
    })
}

pub(crate) fn after_reading<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<AfterReading, D::Error> {
    from_former_switch(from, |on| if on { AfterReading::Remove } else { AfterReading::Keep })
}

pub(crate) fn notification_names<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<NotificationNames, D::Error> {
    from_former_switch(from, |on| if on { NotificationNames::Always } else { NotificationNames::Never })
}

pub(crate) fn unread_mark<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<UnreadMark, D::Error> {
    from_former_switch(from, |on| if on { UnreadMark::Number } else { UnreadMark::Off })
}

#[uniffi::export]
impl ScreenTimeout {
    /// How long the screen stays on after the last touch. `None` keeps it on, 0 uses the device's setting.
    pub fn seconds(&self) -> Option<u32> {
        match self {
            Self::Always => None,
            Self::Minutes5 => Some(5 * 60),
            Self::Minutes15 => Some(15 * 60),
            Self::Minutes30 => Some(30 * 60),
            Self::System => Some(0),
        }
    }
}

#[uniffi::export]
impl AutoStopDelay {
    /// `None` never stops.
    pub fn seconds(&self) -> Option<u32> {
        match self {
            Self::Never => None,
            Self::Minutes15 => Some(15 * 60),
            Self::Minutes30 => Some(30 * 60),
            Self::OneHour => Some(3600),
            Self::TwoHours => Some(2 * 3600),
        }
    }
}

#[uniffi::export]
impl ReaderMode {
    pub fn is_long_strip(&self) -> bool {
        matches!(self, Self::LongStrip | Self::LongStripWithGaps)
    }
}

impl TapSize {
    /// The size of a zone at the edge of the screen, as a fraction of it.
    pub(crate) fn reach(self) -> f64 {
        match self {
            Self::Small => 0.2,
            Self::Medium => 1.0 / 3.0,
            Self::Large => 0.42,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct ReaderOptions {
    pub mode: ReaderMode,
    #[serde(rename = "backdrop")]
    pub background: ReaderBackground,
    pub rotation: ReaderRotation,
    pub shows_page_number: bool,
    /// Shows the time and the battery level next to the page number.
    pub shows_clock: bool,
    pub shows_percent: bool,
    pub shows_chapter: bool,
    pub shows_time_left: bool,
    #[serde(rename = "linePlace")]
    pub status_line_position: StatusLinePosition,
    #[serde(rename = "lineSize")]
    pub status_line_size: StatusLineSize,
    /// Shows a progress bar at the lower edge.
    pub shows_progress: bool,
    #[serde(deserialize_with = "screen_timeout")]
    #[serde(rename = "keepsAwake")]
    pub screen_timeout: ScreenTimeout,
    /// The camera may cover a part of a page. Otherwise the page gives way.
    pub shows_behind_camera: bool,
    pub full_size: bool,
    #[serde(rename = "sharpens")]
    pub sharpens_images: bool,
    /// Turns gray paper white and faded ink black.
    #[serde(rename = "cleansScans")]
    pub whitens_paper: bool,
    pub animates_turns: bool,
    #[serde(rename = "doubleTapZooms", deserialize_with = "deserialize_double_tap")]
    pub double_tap: InputAction,
    #[serde(rename = "hold")]
    pub long_press: InputAction,
    #[serde(rename = "twoFingers")]
    pub two_finger_tap: InputAction,
    pub volume_keys: VolumeKeys,
    /// A separate setting, because it is off by default on the iPhone.
    pub iphone_volume_keys: VolumeKeys,
    /// The buttons in the bottom bar, the same for all series.
    pub buttons: Vec<ReaderButton>,

    // Pages
    /// Shows the pages of a comic whose images hold several or were cut in the middle one by one again.
    pub rebuilds_pages: bool,
    pub fit: PageFit,
    pub landscape_fit: LandscapeFit,
    pub page_turn: PageTurn,
    /// Shows one panel at a time.
    pub reads_panels: bool,
    /// Keeps the zoom level when the page turns.
    pub keeps_zoom: bool,
    #[serde(rename = "wide")]
    pub wide_pages: WidePages,
    #[serde(rename = "splitsBackwards")]
    pub splits_in_reverse: bool,
    /// Splits only wide images that consist of two pages, not double-page drawings.
    #[serde(rename = "keepsDrawings")]
    pub keeps_spreads_whole: bool,
    #[serde(rename = "spread")]
    pub two_page_mode: TwoPageMode,
    #[serde(rename = "coverAlone")]
    pub shows_cover_alone: bool,
    pub crops_pages: bool,
    pub page_crop_strength: CropStrength,
    /// The pages of a chapter are cropped alike, so that they don't jump.
    pub crops_alike: bool,
    /// What the user cropped by hand, for `CropStrength::Custom`.
    #[serde(rename = "ownCrop")]
    pub custom_crop: Option<CropMargins>,
    #[serde(rename = "pageTaps")]
    pub page_tap_zones: TapZones,
    pub page_tap_size: TapSize,
    #[serde(rename = "pageInvert")]
    pub page_tap_inversion: TapInversion,
    /// The actions of custom zones, row by row. The same for all series.
    #[serde(rename = "pageZones")]
    pub custom_page_tap_zones: Vec<InputAction>,
    pub swipe_closes: bool,
    /// Rubbing over a part of a page offers to erase it on all pages.
    #[serde(rename = "rubsErase")]
    pub erases_by_rubbing: bool,
    /// Offers to hide pages that are repeated in several chapters.
    #[serde(rename = "asksAboutRepeats")]
    pub asks_about_repeated_pages: bool,
    /// The time until automatic page turning shows the next page.
    #[serde(rename = "pageSeconds")]
    pub automatic_turn_seconds: f64,

    // Long strip
    /// The margin at each side, as a fraction of the width.
    #[serde(rename = "padding")]
    pub side_padding: f64,
    #[serde(rename = "paddingUse")]
    pub side_padding_usage: MarginUsage,
    /// Pinching can enlarge a long strip, but not shrink it below its default width.
    pub disables_zoom_out: bool,
    /// The gap between pages in `LongStripWithGaps`.
    #[serde(rename = "stripGap")]
    pub long_strip_gap: f64,
    #[serde(rename = "stripWide")]
    pub long_strip_wide_pages: LongStripWidePages,
    #[serde(rename = "cropsStrips")]
    pub crops_long_strips: bool,
    #[serde(rename = "stripCropStrength")]
    pub long_strip_crop_strength: CropStrength,
    /// Shortens long single-color areas between the panels.
    #[serde(rename = "cutsGaps")]
    pub shortens_gaps: bool,
    /// Scrolling stops at the end of a chapter.
    #[serde(rename = "stopsAtBreaks")]
    pub stops_at_transitions: bool,
    #[serde(rename = "stripTaps")]
    pub long_strip_tap_zones: TapZones,
    #[serde(rename = "stripTapSize")]
    pub long_strip_tap_size: TapSize,
    #[serde(rename = "stripInvert")]
    pub long_strip_tap_inversion: TapInversion,
    #[serde(rename = "stripZones")]
    pub custom_long_strip_tap_zones: Vec<InputAction>,
    #[serde(rename = "tapScroll")]
    pub long_strip_tap: LongStripTap,
    /// The speed of automatic scrolling in points per second.
    #[serde(rename = "scrollSpeed")]
    pub automatic_scroll_speed: f64,
    #[serde(rename = "stopAfter")]
    pub auto_stop_delay: AutoStopDelay,

    // Chapters
    #[serde(rename = "showsTurns", deserialize_with = "deserialize_transition_style")]
    pub chapter_transitions: ChapterTransitionStyle,
    pub skips_read: bool,
    /// Chapters that the filter of the chapter list leaves out are skipped.
    pub skips_filtered: bool,
    #[serde(rename = "readPoint")]
    pub read_threshold: ReadThreshold,
    /// The number of pages to load ahead.
    #[serde(rename = "ahead")]
    pub preload_page_count: u32,
    /// When off, only one page and no next chapter is preloaded without Wi-Fi.
    #[serde(rename = "aheadOnMobile")]
    pub preloads_on_mobile_data: bool,

    // Colors
    #[serde(rename = "dim")]
    pub dimming: f64,
    /// Sets the brightness of the screen while the reader is open.
    #[serde(rename = "ownBrightness")]
    pub custom_brightness: bool,
    pub brightness: f64,
    pub warmth: f64,
    /// 1 is unchanged.
    pub contrast: f64,
    #[serde(rename = "grayscale")]
    pub is_grayscale: bool,
    #[serde(deserialize_with = "color_inversion")]
    #[serde(rename = "inverts")]
    pub color_inversion: ColorInversion,
    #[serde(rename = "darkenWhen")]
    pub dimming_schedule: DimmingSchedule,
    /// Hours of the day.
    #[serde(rename = "nightFrom")]
    pub night_start_hour: u32,
    #[serde(rename = "nightTo")]
    pub night_end_hour: u32,
}

fn screen_timeout<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<ScreenTimeout, D::Error> {
    from_former_switch(from, |on| if on { ScreenTimeout::Always } else { ScreenTimeout::System })
}
fn color_inversion<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<ColorInversion, D::Error> {
    from_former_switch(from, |on| if on { ColorInversion::All } else { ColorInversion::Off })
}

impl Default for ReaderOptions {
    fn default() -> Self {
        Self {
            mode: ReaderMode::Automatic,
            background: ReaderBackground::Black,
            rotation: ReaderRotation::Free,
            shows_page_number: true,
            shows_clock: false,
            shows_percent: false,
            shows_chapter: false,
            shows_time_left: false,
            status_line_position: StatusLinePosition::Bottom,
            status_line_size: StatusLineSize::Small,
            shows_progress: false,
            screen_timeout: ScreenTimeout::Always,
            shows_behind_camera: true,
            full_size: false,
            sharpens_images: false,
            whitens_paper: false,
            animates_turns: true,
            double_tap: InputAction::Zoom,
            long_press: InputAction::Menu,
            two_finger_tap: InputAction::Nothing,
            volume_keys: VolumeKeys::On,
            iphone_volume_keys: VolumeKeys::Off,
            buttons: buttons::DEFAULT_BUTTONS.to_vec(),
            rebuilds_pages: false,
            fit: PageFit::Screen,
            landscape_fit: LandscapeFit::Same,
            page_turn: PageTurn::Slide,
            reads_panels: false,
            wide_pages: WidePages::Whole,
            splits_in_reverse: false,
            keeps_spreads_whole: false,
            keeps_zoom: false,
            two_page_mode: TwoPageMode::Landscape,
            shows_cover_alone: true,
            crops_pages: false,
            page_crop_strength: CropStrength::Medium,
            crops_alike: false,
            custom_crop: None,
            page_tap_zones: TapZones::Automatic,
            page_tap_size: TapSize::Medium,
            page_tap_inversion: TapInversion::None,
            custom_page_tap_zones: DEFAULT_PAGE_ZONES.to_vec(),
            swipe_closes: true,
            erases_by_rubbing: true,
            asks_about_repeated_pages: true,
            automatic_turn_seconds: 8.0,
            side_padding: 0.0,
            side_padding_usage: MarginUsage::Always,
            long_strip_gap: 12.0,
            long_strip_wide_pages: LongStripWidePages::Whole,
            crops_long_strips: false,
            long_strip_crop_strength: CropStrength::Medium,
            shortens_gaps: false,
            stops_at_transitions: false,
            disables_zoom_out: false,
            long_strip_tap_zones: TapZones::Automatic,
            long_strip_tap_size: TapSize::Medium,
            long_strip_tap_inversion: TapInversion::None,
            custom_long_strip_tap_zones: DEFAULT_LONG_STRIP_ZONES.to_vec(),
            long_strip_tap: LongStripTap::default(),
            automatic_scroll_speed: DEFAULT_SCROLL_SPEED,
            auto_stop_delay: AutoStopDelay::Never,
            chapter_transitions: ChapterTransitionStyle::Card,
            skips_read: false,
            skips_filtered: false,
            read_threshold: ReadThreshold::LastPage,
            preload_page_count: 6,
            preloads_on_mobile_data: true,
            dimming: 0.0,
            custom_brightness: false,
            brightness: 0.5,
            warmth: 0.0,
            contrast: 1.0,
            is_grayscale: false,
            color_inversion: ColorInversion::Off,
            dimming_schedule: DimmingSchedule::Always,
            night_start_hour: 21,
            night_end_hour: 7,
        }
    }
}

#[uniffi::export]
impl ReaderOptions {
    /// The speed of automatic page turning or scrolling as text.
    pub fn speed_text(&self, mode: ReaderMode) -> String {
        if mode.is_long_strip() { format!("{:.0}%", self.automatic_scroll_speed / DEFAULT_SCROLL_SPEED * 100.0) } else { t::settings::seconds(format!("{:.0}", self.automatic_turn_seconds)) }
    }
    /// What the buttons that lower and raise the number of `speed_text` do. Fewer seconds per page are faster.
    pub fn speed_button_labels(&self, mode: ReaderMode) -> Vec<String> {
        let (slower, faster) = (t::reader::SLOWER.get().to_owned(), t::reader::FASTER.get().to_owned());
        if mode.is_long_strip() { vec![slower, faster] } else { vec![faster, slower] }
    }
    /// Only the options that affect the bitmaps and the layout of pages. The others are reset, so that changing them doesn't reload the pages.
    pub fn page_layout_options(&self) -> ReaderOptions {
        Self {
            mode: self.mode,
            background: self.background,
            full_size: self.full_size,
            sharpens_images: self.sharpens_images,
            whitens_paper: self.whitens_paper,
            // The other options are drawn over the pages.
            color_inversion: if self.color_inversion == ColorInversion::LightPages { ColorInversion::LightPages } else { ColorInversion::Off },
            chapter_transitions: self.chapter_transitions,
            rebuilds_pages: self.rebuilds_pages,
            fit: self.fit,
            landscape_fit: self.landscape_fit,
            page_turn: self.page_turn,
            reads_panels: self.reads_panels,
            keeps_zoom: self.keeps_zoom,
            wide_pages: self.wide_pages,
            splits_in_reverse: self.splits_in_reverse,
            keeps_spreads_whole: self.keeps_spreads_whole,
            two_page_mode: self.two_page_mode,
            shows_cover_alone: self.shows_cover_alone,
            crops_pages: self.crops_pages,
            page_crop_strength: self.page_crop_strength,
            crops_alike: self.crops_alike,
            custom_crop: self.custom_crop,
            side_padding: self.side_padding,
            side_padding_usage: self.side_padding_usage,
            long_strip_gap: self.long_strip_gap,
            long_strip_wide_pages: self.long_strip_wide_pages,
            crops_long_strips: self.crops_long_strips,
            long_strip_crop_strength: self.long_strip_crop_strength,
            shortens_gaps: self.shortens_gaps,
            ..Self::default()
        }
    }
    /// Whether all pages are inverted, whatever their content.
    pub fn inverts_all(&self) -> bool {
        self.color_inversion == ColorInversion::All
    }
    /// On the screen of an e-reader: white around the pages, and nothing that makes grays out of them or moves.
    pub fn on_eink(&self, contrast: f64) -> ReaderOptions {
        Self { background: ReaderBackground::White, animates_turns: false, dimming: 0.0, warmth: 0.0, color_inversion: ColorInversion::Off, contrast, ..self.clone() }
    }
    /// The page fit on a screen or window of this size.
    pub fn page_fit(&self, width: f64, height: f64) -> PageFit {
        match self.landscape_fit {
            LandscapeFit::Same => self.fit,
            _ if width <= height => self.fit,
            LandscapeFit::Screen => PageFit::Screen,
            LandscapeFit::Width => PageFit::Width,
            LandscapeFit::Height => PageFit::Height,
        }
    }
    /// The options that apply at this hour. `is_dark` is the device's dark mode.
    pub fn effective_at(&self, is_dark: bool, hour: u32) -> ReaderOptions {
        let darkens = match self.dimming_schedule {
            DimmingSchedule::Always => true,
            DimmingSchedule::DarkMode => is_dark,
            // The night usually spans midnight.
            DimmingSchedule::Night if self.night_start_hour > self.night_end_hour => hour >= self.night_start_hour || hour < self.night_end_hour,
            DimmingSchedule::Night => (self.night_start_hour..self.night_end_hour).contains(&hour),
        };
        if darkens {
            return self.clone();
        }
        Self { dimming: 0.0, warmth: 0.0, custom_brightness: false, color_inversion: ColorInversion::Off, ..self.clone() }
    }
}

/// Settings that can't be overridden for a series, because they depend on the user and the ambient light.
pub(crate) const GLOBAL_ONLY: [&str; 4] = ["ownBrightness", "brightness", "pageSeconds", "scrollSpeed"];
/// The scroll speed that is shown as 100%, in points per second.
const DEFAULT_SCROLL_SPEED: f64 = 80.0;

#[uniffi::export]
impl Vendetta {
    /// The tap zones to show in the user's first chapter. Returns them only once.
    pub fn tap_zones_tutorial(&self, options: ReaderOptions, mode: ReaderMode) -> Result<Option<Illustration>> {
        let zones = if mode.is_long_strip() { options.long_strip_tap_zones } else { options.page_tap_zones };
        if self.demo || zones == TapZones::Off || self.store.setting(TUTORIAL_SHOWN_KEY)?.is_some() {
            return Ok(None);
        }
        self.store.set_setting(TUTORIAL_SHOWN_KEY, Some("true"))?;
        Ok((!self.store.has_read_multiple_chapters()?).then(|| illustrations::tap_zones(zones.resolve_automatic(mode), None, &options, mode)))
    }
    /// The options that apply to a series, a kind or all series.
    pub fn reader_options(&self, scope: ReaderScope) -> Result<ReaderOptions> {
        Ok(self.layers(&scope)?.options())
    }
    /// Raises or lowers the number of `speed_text` by one step, within its limits.
    pub fn change_speed(&self, mode: ReaderMode, raises_number: bool) -> Result<()> {
        let step = if raises_number { 1.0 } else { -1.0 };
        self.update_reader_options(|o| {
            if mode.is_long_strip() { o.automatic_scroll_speed = (o.automatic_scroll_speed + step * 10.0).clamp(20.0, 400.0) } else { o.automatic_turn_seconds = (o.automatic_turn_seconds + step).clamp(2.0, 60.0) }
        })
    }
    /// Has to be called at the start on a device that folds. Only there the settings have something to choose for that.
    pub fn set_can_fold(&self) {
        self.can_fold.store(true, Ordering::Relaxed);
    }
    /// Crops all pages like the one that the user cropped by hand, usually those of this series. `area` is the part of the page that stays.
    pub fn crop_by_hand(&self, scope: ReaderScope, area: CropRect, width: f64, height: f64) -> Result<()> {
        let layers = self.layers(&scope)?;
        let new = ReaderOptions { crops_pages: true, page_crop_strength: CropStrength::Custom, custom_crop: Some(CropMargins::around(area, width, height)), ..layers.options() };
        let (new, inherited) = (to_json_map(&new)?, to_json_map(&layers.inherited())?);
        let write_scope = self.scope_to_write(&scope)?;
        let changes = ["cropsPages", "pageCropStrength", "ownCrop"].map(|id| (write_scope.as_str(), id, new.get(id).filter(|v| inherited.get(id) != Some(v))));
        self.store.update_settings(READER_PREFIX, &changes)
    }
    /// `None` removes the override.
    pub fn set_reader_mode(&self, scope: ReaderScope, mode: Option<ReaderMode>) -> Result<()> {
        self.change_reader(scope, "mode".to_owned(), mode.map_or(FormValue::Default, |m| FormValue::Text { text: stored_name(&m) }))
    }
    pub fn change_reader(&self, scope: ReaderScope, id: String, value: FormValue) -> Result<()> {
        let scope = if GLOBAL_ONLY.contains(&id.as_str()) { ReaderScope::All } else { scope };
        let layers = self.layers(&scope)?;
        match (id.as_str(), value) {
            ("reset", _) => self.store.clear_settings(&layers.scope, READER_PREFIX),
            ("useForAll", _) => self.use_for_all_series(&layers),
            ("resetSeries", _) => [ALL_SERIES_SCOPES, ALL_KIND_SCOPES].iter().try_for_each(|scope| self.store.clear_settings(scope, READER_PREFIX)),
            (id, FormValue::Default) => self.store.update_settings(READER_PREFIX, &[(&self.scope_to_write(&scope)?, id, None)]),
            (id, value) => {
                // Fails for a value that can't be deserialized.
                let new = with_changed_setting(&layers.options(), id, value)?;
                let (new, usual) = (to_json_map(&new)?, to_json_map(&layers.inherited())?);
                let place = match scope {
                    ReaderScope::All => "",
                    ReaderScope::Kind { .. } => " for a kind of series",
                    ReaderScope::Series { .. } => " for a series",
                };
                for change in log::describe_settings::<ReaderOptions>(new.get_key_value(id)) {
                    self.platform.log_note(LogArea::Settings, format!("Changed reader.{change}{place}"));
                }
                // An override with the inherited value is deleted, so that later changes for all series reach this one. Webtoons only follow the
                // setting for joined pages if it is their own.
                let is_kept = id == "rebuildsPages" && matches!(scope, ReaderScope::Series { .. });
                self.store.update_settings(READER_PREFIX, &[(&self.scope_to_write(&scope)?, id, new.get(id).filter(|v| is_kept || usual.get(id) != Some(v)))])
            }
        }
    }
}

/// Returns `options` with one setting changed, by its stored name.
pub(crate) fn with_changed_setting<T: Serialize + serde::de::DeserializeOwned>(options: &T, id: &str, value: FormValue) -> Result<T> {
    let mut all = serde_json::to_value(options).map_err(CoreError::internal)?;
    let place = all.get_mut(id).ok_or_else(|| CoreError::internal(format!("There is no setting called {id}")))?;
    *place = value.into_json();
    serde_json::from_value(all).map_err(CoreError::internal)
}

impl Vendetta {
    /// Imports the reading mode from another app. An existing override stays as it is.
    pub(crate) fn import_reader_mode(&self, tracker: &str, series: &str, mode: ReaderMode) -> Result<()> {
        let scope = ReaderScope::Series { tracker: tracker.to_owned(), id: series.to_owned() };
        if self.layers(&scope)?.overrides().is_some_and(|own| own.contains_key("mode")) { Ok(()) } else { self.set_reader_mode(scope, Some(mode)) }
    }
    /// The reading mode that the user set for one series.
    pub(crate) fn own_reader_mode(&self, tracker: &str, series: &str) -> Result<Option<ReaderMode>> {
        let layers = self.layers(&ReaderScope::Series { tracker: tracker.to_owned(), id: series.to_owned() })?;
        Ok(layers.overrides().and_then(|own| serde_json::from_value(own.get("mode")?.clone()).ok()))
    }
    /// Makes the settings of the top layer those of all series. It only keeps the ones that a layer in between overrides.
    fn use_for_all_series(&self, layers: &Layers) -> Result<()> {
        let defaults = to_json_map(&ReaderOptions::default())?;
        let own = layers.overrides().into_iter().flatten();
        let changes: Vec<_> = own.flat_map(|(id, value)| {
            let for_all = (GLOBAL_SCOPE, id.as_str(), Some(value).filter(|value| defaults.get(id) != Some(*value)));
            let own = (layers.scope.as_str(), id.as_str(), None);
            [Some(for_all), Some(own).filter(|_| !layers.has_inherited_override(id))]
        }).flatten().collect();
        self.store.update_settings(READER_PREFIX, &changes)
    }
    /// Changes the settings for all series.
    pub(crate) fn update_reader_options(&self, change: impl FnOnce(&mut ReaderOptions)) -> Result<()> {
        let old = self.layers(&ReaderScope::All)?.options();
        let mut new = old.clone();
        change(&mut new);
        let (old, new) = (to_json_map(&old)?, to_json_map(&new)?);
        let changes: Vec<_> = new.iter().filter(|(id, value)| old.get(*id) != Some(value)).map(|(id, value)| (GLOBAL_SCOPE, id.as_str(), Some(value))).collect();
        self.store.update_settings(READER_PREFIX, &changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn what_was_a_switch_is_still_known() {
        let read = |stored: Value| serde_json::from_value::<ReaderOptions>(stored).unwrap();
        let old = read(json!({ "keepsAwake": false, "inverts": true }));
        assert_eq!((old.screen_timeout, old.color_inversion), (ScreenTimeout::System, ColorInversion::All));
        assert_eq!(read(json!({ "keepsAwake": true, "inverts": false })), ReaderOptions::default());
        assert_eq!(read(serde_json::to_value(&old).unwrap()), old);
    }
    #[test]
    fn landscape_can_have_its_own_page_fit() {
        let fits = |landscape_fit| {
            let o = ReaderOptions { fit: PageFit::Height, landscape_fit, ..Default::default() };
            [(1000.0, 2000.0), (2000.0, 1000.0), (1000.0, 1000.0)].map(|(width, height)| o.page_fit(width, height))
        };
        assert_eq!(fits(LandscapeFit::Same), [PageFit::Height; 3]);
        assert_eq!(fits(LandscapeFit::Width), [PageFit::Height, PageFit::Width, PageFit::Height]);
    }
    #[test]
    fn it_goes_on_as_fast_as_someone_reads() {
        let core = Fixture::new().open();
        let speeds = || { let o = core.reader_options(ReaderScope::Series { tracker: "test".into(), id: "a".into() }).unwrap(); [ReaderMode::LongStrip, ReaderMode::LeftToRight].map(|m| o.speed_text(m)) };
        assert_eq!(speeds(), ["100%", "8 s"]);
        core.change_speed(ReaderMode::LongStrip, false).unwrap();
        core.change_speed(ReaderMode::LeftToRight, false).unwrap();
        assert_eq!(speeds(), ["88%", "7 s"], "the minus button always lowers the number");
        assert_eq!([ReaderMode::LongStrip, ReaderMode::LeftToRight].map(|m| ReaderOptions::default().speed_button_labels(m).concat()), ["SlowerFaster", "FasterSlower"]);
        for mode in [ReaderMode::LongStripWithGaps, ReaderMode::Vertical] {
            (0..70).for_each(|_| core.change_speed(mode, true).unwrap());
        }
        assert_eq!(speeds(), ["500%", "60 s"], "it has an end");
    }
    #[test]
    fn it_gets_dark_when_it_should() {
        let o = |darken_when| ReaderOptions { dimming: 0.5, color_inversion: ColorInversion::LightPages, contrast: 1.2, dimming_schedule: darken_when, ..Default::default() };
        let is_dark = |o: &ReaderOptions, mode, hour| {
            let now = o.effective_at(mode, hour);
            assert_eq!(now.contrast, 1.2, "that has nothing to do with the night");
            assert_eq!(now.dimming > 0.0, now.color_inversion == ColorInversion::LightPages);
            now.dimming > 0.0
        };
        assert!(is_dark(&o(DimmingSchedule::Always), false, 12));
        assert_eq!([true, false].map(|mode| is_dark(&o(DimmingSchedule::DarkMode), mode, 12)), [true, false]);
        assert_eq!([20, 21, 0, 6, 7].map(|h| is_dark(&o(DimmingSchedule::Night), true, h)), [false, true, true, true, false]);
        let early = ReaderOptions { night_start_hour: 1, night_end_hour: 5, ..o(DimmingSchedule::Night) };
        assert_eq!([0, 1, 4, 5].map(|h| is_dark(&early, false, h)), [false, true, true, false]);
    }
    #[test]
    fn where_to_tap_is_told_once_and_only_to_newcomers() {
        let read = |core: &Vendetta, chapter: &str| {
            let reading = serde_json::from_value(json!({ "chapter": chapter, "name": chapter, "page": 0, "offset": 0.0, "pages": 10, "finished": false, "read_at": 0 })).unwrap();
            core.record_reading("test".into(), serde_json::from_value(json!({ "id": "a", "title": "a" })).unwrap(), reading, 1).unwrap();
        };
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        let ask = |core: &Vendetta, options| core.tap_zones_tutorial(options, ReaderMode::LeftToRight).unwrap();
        assert_eq!(ask(&core, ReaderOptions { page_tap_zones: TapZones::Off, ..ReaderOptions::default() }), None);
        read(&core, "1");
        assert_eq!(ask(&core, ReaderOptions::default()).unwrap().shapes.len(), 10, "both sides, without a label");
        assert_eq!(ask(&core, ReaderOptions::default()), None);
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        read(&core, "1");
        read(&core, "2");
        assert_eq!(ask(&core, ReaderOptions::default()), None, "someone who knows");
    }
}
