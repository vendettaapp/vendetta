//! The settings of the reader and their pages.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::log::{self, LogArea};
use crate::reader::long_strips::MAX_MARGIN;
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
    /// Shows a progress bar at the lower edge.
    pub shows_progress: bool,
    #[serde(deserialize_with = "screen_timeout")]
    #[serde(rename = "keepsAwake")]
    pub screen_timeout: ScreenTimeout,
    /// Pages use the part of the screen around the camera, too.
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
    /// The distance of a tap, as a fraction of the screen's height.
    #[serde(rename = "tapScroll")]
    pub tap_scroll_distance: f64,
    /// The speed of automatic scrolling in points per second.
    #[serde(rename = "scrollSpeed")]
    pub automatic_scroll_speed: f64,
    #[serde(rename = "stopAfter")]
    pub auto_stop_delay: AutoStopDelay,

    // Chapters
    #[serde(rename = "showsTurns", deserialize_with = "deserialize_transition_style")]
    pub chapter_transitions: ChapterTransitionStyle,
    pub skips_read: bool,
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
            tap_scroll_distance: 0.75,
            automatic_scroll_speed: DEFAULT_SCROLL_SPEED,
            auto_stop_delay: AutoStopDelay::Never,
            chapter_transitions: ChapterTransitionStyle::Card,
            skips_read: false,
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

/// The settings that `on_eink` replaces, so they aren't shown there.
const SET_BY_EINK: [&str; 6] = ["backdrop", "animatesTurns", "dim", "warmth", "contrast", "inverts"];

/// The note below the tap zones. Custom zones are the same for all series, so they can only be changed in the settings for all.
fn zones_note(zones: TapZones, is_global: bool) -> &'static str {
    match zones {
        TapZones::Custom if is_global => "",
        TapZones::Custom => t::settings::OWN_ZONES_ARE_IN_SETTINGS.get(),
        _ => t::settings::BLUE_GOES_ON_ORANGE_GOES_BACK.get(),
    }
}

/// Settings that can't be overridden for a series, because they depend on the user and the ambient light.
pub(crate) const GLOBAL_ONLY: [&str; 4] = ["ownBrightness", "brightness", "pageSeconds", "scrollSpeed"];
/// The scroll speed that is shown as 100%, in points per second.
const DEFAULT_SCROLL_SPEED: f64 = 80.0;

fn brightness(o: &ReaderOptions) -> Vec<Option<FormRow>> {
    vec![
        switch("ownBrightness", t::settings::OWN_BRIGHTNESS.get(), o.custom_brightness),
        percent("brightness", t::settings::BRIGHTNESS.get(), o.brightness, (0.0, 1.0)).filter(|_| o.custom_brightness),
    ]
}

fn side_margins(o: &ReaderOptions) -> Option<FormRow> {
    percent("padding", t::settings::SIDE_MARGINS.get(), o.side_padding, (0.0, MAX_MARGIN))
}

impl ReaderSettingsPage {
    /// All pages without duplicate settings.
    pub(crate) const PAGES: [Self; 8] = [Self::Main, Self::Pages, Self::LongStrip, Self::Taps, Self::Screen, Self::Colors, Self::Chapters, Self::Erasing];
    /// The pages that the reader's settings link to, in groups.
    const LINKS: [&[Self]; 2] = [&[Self::Pages, Self::LongStrip, Self::Taps], &[Self::Screen, Self::Colors, Self::Chapters, Self::Erasing]];

    /// The row that opens this page.
    fn link(self) -> Option<FormRow> {
        row(&format!("part.{}", stored_name(&self)), &self.label(), FormControl::Page { part: self })
    }

    /// The sections for a mode. Without one, settings for both paged and long strip modes are included.
    fn sections(self, o: &ReaderOptions, mode: Option<ReaderMode>, is_global: bool) -> Vec<FormSection> {
        let (has_pages, has_strips) = (mode.is_none_or(|m| !m.is_long_strip()), mode.is_none_or(|m| m.is_long_strip()));
        match self {
            Self::Main | Self::Quick => vec![],
            Self::Pages => {
                let in_pairs = mode != Some(ReaderMode::Vertical);
                vec![section("", "", vec![
                    illustrated::<PageFit>(choice!("fit", t::settings::SIZE.get(), o.fit, PageFit)),
                    choice!("landscapeFit", t::settings::LANDSCAPE_FIT.get(), o.landscape_fit, LandscapeFit),
                    illustrated::<WidePages>(choice!("wide", t::settings::WIDE_PAGES.get(), o.wide_pages, WidePages)),
                    switch("splitsBackwards", t::settings::SWAP_THE_HALVES.get(), o.splits_in_reverse).filter(|_| o.wide_pages == WidePages::Split),
                    switch("keepsDrawings", t::settings::KEEP_DRAWINGS_WHOLE.get(), o.keeps_spreads_whole).filter(|_| o.wide_pages == WidePages::Split),
                    illustrated::<TwoPageMode>(choice!("spread", t::settings::TWO_PAGES.get(), o.two_page_mode, TwoPageMode)).filter(|_| in_pairs),
                    switch("coverAlone", t::settings::FIRST_PAGE_ALONE.get(), o.shows_cover_alone).filter(|_| in_pairs && o.two_page_mode != TwoPageMode::Never),
                    switch("cropsPages", t::settings::CROP_BORDERS.get(), o.crops_pages),
                    choice!("pageCropStrength", t::settings::CROP_STRENGTH.get(), o.page_crop_strength, CropStrength).filter(|_| o.crops_pages),
                    choice!("pageTurn", t::settings::PAGE_TURNS.get(), o.page_turn, PageTurn),
                    switch("readsPanels", t::settings::PANEL_BY_PANEL.get(), o.reads_panels),
                    switch("keepsZoom", t::settings::KEEP_ZOOM.get(), o.keeps_zoom).filter(|_| !o.reads_panels),
                ])]
            }
            Self::LongStrip => vec![section("", if o.disables_zoom_out { "" } else { t::settings::PINCH_CHANGES_MARGINS.get() }, vec![
                side_margins(o),
                choice!("paddingUse", t::settings::USE_THEM.get(), o.side_padding_usage, MarginUsage).filter(|_| o.side_padding > 0.0),
                switch("disablesZoomOut", t::settings::DISABLE_ZOOM_OUT.get(), o.disables_zoom_out),
                row("stripGap", t::settings::GAPS_BETWEEN_PAGES.get(), FormControl::Slider { value: o.long_strip_gap, min: 4.0, max: 60.0, step: 2.0, text: format!("{:.0}", o.long_strip_gap) })
                    .filter(|_| mode != Some(ReaderMode::LongStrip)),
                choice!("stripWide", t::settings::WIDE_PAGES.get(), o.long_strip_wide_pages, LongStripWidePages),
                switch("cropsStrips", t::settings::CROP_BORDERS.get(), o.crops_long_strips),
                choice!("stripCropStrength", t::settings::CROP_STRENGTH.get(), o.long_strip_crop_strength, CropStrength).filter(|_| o.crops_long_strips),
                switch("cutsGaps", t::settings::SHORTEN_EMPTY_STRETCHES.get(), o.shortens_gaps),
            ])],
            Self::Taps => {
                let touches = || InputAction::TAP_ACTIONS.iter().map(|o| (stored_name(o), o.label()));
                let gestures = section(t::settings::GESTURES.get(), if o.double_tap == InputAction::Nothing { "" } else { t::settings::TURNS_DONT_WAIT.get() }, vec![
                    picker("doubleTapZooms", t::settings::DOUBLE_TAP.get(), stored_name(&o.double_tap), touches()),
                    picker("hold", t::settings::HOLD.get(), stored_name(&o.long_press), InputAction::LONG_PRESS_ACTIONS.iter().map(|o| (stored_name(o), o.label()))),
                    picker("twoFingers", t::settings::TWO_FINGERS.get(), stored_name(&o.two_finger_tap), touches()),
                    switch("swipeCloses", t::settings::SWIPE_DOWN_TO_CLOSE.get(), o.swipe_closes).filter(|_| has_pages && mode != Some(ReaderMode::Vertical)),
                    choice!("volumeKeys", t::settings::VOLUME_KEYS.get(), o.volume_keys, VolumeKeys).filter(|_| cfg!(any(target_os = "android", test))),
                    choice!("iphoneVolumeKeys", t::settings::VOLUME_KEYS.get(), o.iphone_volume_keys, VolumeKeys).filter(|_| cfg!(target_os = "ios")),
                    switch("animatesTurns", t::settings::ANIMATE_TAPS.get(), o.animates_turns),
                ]);
                let shape = mode.unwrap_or(ReaderMode::LeftToRight);
                let on_pages = || section(if mode.is_none() { t::settings::TAPS_ON_PAGES.get() } else { t::settings::TAPS.get() }, zones_note(o.page_tap_zones, is_global), vec![
                    tap_zones(choice!("pageTaps", t::settings::TAP_ZONES.get(), o.page_tap_zones, TapZones), o, shape),
                    row("pageZones", t::settings::OWN_ZONES.get(), FormControl::Link { destination: SettingsLink::PageTapZones, detail: None }).filter(|_| is_global && o.page_tap_zones == TapZones::Custom),
                    tap_sizes(choice!("pageTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.page_tap_size, TapSize), o, shape),
                    tap_inversions(choice!("pageInvert", t::settings::SWAP_SIDES.get(), o.page_tap_inversion, TapInversion), o, shape).filter(|_| !matches!(o.page_tap_zones, TapZones::Off | TapZones::Custom)),
                ]);
                let on_strips = || section(if mode.is_none() { t::settings::TAPS_ON_STRIPS.get() } else { t::settings::TAPS.get() }, zones_note(o.long_strip_tap_zones, is_global), vec![
                    tap_zones(choice!("stripTaps", t::settings::TAP_ZONES.get(), o.long_strip_tap_zones, TapZones), o, ReaderMode::LongStrip),
                    row("stripZones", t::settings::OWN_ZONES.get(), FormControl::Link { destination: SettingsLink::LongStripTapZones, detail: None }).filter(|_| is_global && o.long_strip_tap_zones == TapZones::Custom),
                    tap_sizes(choice!("stripTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.long_strip_tap_size, TapSize), o, ReaderMode::LongStrip),
                    tap_inversions(choice!("stripInvert", t::settings::SWAP_SIDES.get(), o.long_strip_tap_inversion, TapInversion), o, ReaderMode::LongStrip).filter(|_| !matches!(o.long_strip_tap_zones, TapZones::Off | TapZones::Custom)),
                    percent("tapScroll", t::settings::TAP_SCROLLS.get(), o.tap_scroll_distance, (0.25, 1.0)).filter(|_| o.long_strip_tap_zones != TapZones::Off),
                ]);
                let buttons = || section("", "", vec![row("buttons", t::settings::READER_BUTTONS.get(), FormControl::Link { destination: SettingsLink::ReaderButtons, detail: None })]);
                [has_pages.then(on_pages), has_strips.then(on_strips), Some(gestures), is_global.then(buttons)].into_iter().flatten().collect()
            }
            Self::Screen => vec![
                section("", "", vec![
                    illustrated::<ReaderBackground>(choice!("backdrop", t::settings::BACKGROUND.get(), o.background, ReaderBackground)),
                    choice!("rotation", t::settings::ORIENTATION.get(), o.rotation, ReaderRotation),
                    switch("showsBehindCamera", t::settings::SHOW_BEHIND_CAMERA.get(), o.shows_behind_camera),
                    choice!("keepsAwake", t::settings::KEEP_SCREEN_ON.get(), o.screen_timeout, ScreenTimeout),
                    switch("showsProgress", t::settings::THIN_PROGRESS_LINE.get(), o.shows_progress),
                ]),
                section(t::settings::LINE_AT_THE_BOTTOM.get(), "", vec![
                    switch("showsPageNumber", t::settings::PAGE_NUMBER.get(), o.shows_page_number),
                    switch("showsPercent", t::settings::PERCENT.get(), o.shows_percent),
                    switch("showsChapter", t::settings::CHAPTER.get(), o.shows_chapter),
                    switch("showsTimeLeft", t::settings::TIME_LEFT_IN_THE_CHAPTER.get(), o.shows_time_left),
                    switch("showsClock", t::settings::CLOCK_AND_BATTERY.get(), o.shows_clock),
                ]),
                section(t::settings::AUTOMATIC_READING.get(), t::settings::ITS_SPEED_CHANGES_WHILE_IT_RUNS.get(), vec![choice!("stopAfter", t::settings::STOP_AFTER.get(), o.auto_stop_delay, AutoStopDelay)]),
            ],
            Self::Colors => {
                let darkens = o.custom_brightness || o.dimming > 0.0 || o.warmth > 0.0 || o.color_inversion != ColorInversion::Off;
                let has_night = darkens && o.dimming_schedule == DimmingSchedule::Night;
                let hour = |id: &str, label: String, value| row(id, &label, FormControl::Stepper { value, min: 0, max: 23 }).filter(|_| has_night);
                let mut rows = if is_global { brightness(o) } else { vec![] };
                rows.extend([
                    percent("dim", t::settings::DIM.get(), o.dimming, (0.0, 0.8)),
                    percent("warmth", t::settings::WARMTH.get(), o.warmth, (0.0, 1.0)),
                    percent("contrast", t::settings::CONTRAST.get(), o.contrast, (0.5, 1.5)),
                    switch("grayscale", t::settings::BLACK_AND_WHITE.get(), o.is_grayscale),
                    choice!("inverts", t::settings::INVERT.get(), o.color_inversion, ColorInversion),
                    choice!("darkenWhen", t::settings::DARKEN.get(), o.dimming_schedule, DimmingSchedule).filter(|_| darkens),
                    hour("nightFrom", t::settings::from_time(format!("{}:00", o.night_start_hour)), o.night_start_hour),
                    hour("nightTo", t::settings::until_time(format!("{}:00", o.night_end_hour)), o.night_end_hour),
                ]);
                vec![
                    section("", if darkens && o.dimming_schedule != DimmingSchedule::Always { t::settings::BRIGHTNESS_AND_INVERT_GO_BY_IT.get() } else { "" }, rows),
                    section(t::settings::QUALITY.get(), t::settings::VERY_LARGE_PAGES_ARE_MADE_SMALLER.get(), vec![
                        switch("cleansScans", t::settings::CLEAN_FADED_SCANS.get(), o.whitens_paper),
                        switch("sharpens", t::settings::SHARPEN.get(), o.sharpens_images),
                        switch("fullSize", t::settings::FULL_RESOLUTION.get(), o.full_size),
                    ]),
                ]
            }
            Self::Chapters => vec![
                section("", t::settings::WITHOUT_BREAKS_CHAPTERS_RUN_INTO_EACH.get(), vec![
                    illustrated::<ChapterTransitionStyle>(choice!("showsTurns", t::settings::CHAPTER_BREAKS.get(), o.chapter_transitions, ChapterTransitionStyle)),
                    switch("stopsAtBreaks", t::settings::STOP_AT_CHAPTER_ENDS.get(), o.stops_at_transitions).filter(|_| has_strips && o.chapter_transitions != ChapterTransitionStyle::Off),
                ]),
                section("", "", vec![
                    switch("skipsRead", t::settings::SKIP_READ_CHAPTERS.get(), o.skips_read),
                    choice!("readPoint", t::settings::COUNTS_AS_READ.get(), o.read_threshold, ReadThreshold),
                ]),
                section("", "", vec![
                    row("ahead", &t::settings::load_ahead(o.preload_page_count.into()), FormControl::Stepper { value: o.preload_page_count, min: 1, max: 30 }),
                    switch("aheadOnMobile", t::settings::LOAD_AHEAD_ON_MOBILE_DATA.get(), o.preloads_on_mobile_data),
                ]),
            ],
            Self::Erasing => vec![section("", t::settings::RUB_YOUR_FINGER.get(), vec![
                switch("rubsErase", t::settings::ERASE_BY_RUBBING.get(), o.erases_by_rubbing),
                switch("asksAboutRepeats", t::settings::ASK_ABOUT_REPEATS.get(), o.asks_about_repeated_pages),
                row("painter", t::settings::REPAINT_DRAWINGS.get(), FormControl::Link { destination: SettingsLink::Inpainting, detail: None }).filter(|_| is_global),
            ])],
        }
    }
}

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
    /// `None` removes the override.
    pub fn set_reader_mode(&self, scope: ReaderScope, mode: Option<ReaderMode>) -> Result<()> {
        self.change_reader(scope, "mode".to_owned(), mode.map_or(FormValue::Default, |m| FormValue::Text { text: stored_name(&m) }))
    }
    /// `usual` is the mode that Automatic resolves to in the series. For other scopes it is the current mode, which limits the form to relevant
    /// settings, or Automatic for all settings. `reading` is the open series, if any.
    pub fn reader_form(&self, scope: ReaderScope, usual: ReaderMode, part: ReaderSettingsPage, reading: Option<ReaderScope>) -> Result<Vec<FormSection>> {
        let layers = self.layers(&scope)?;
        let options = layers.options();
        let (is_series, is_global) = (matches!(scope, ReaderScope::Series { .. }), scope == ReaderScope::All);
        let is_known = usual != ReaderMode::Automatic;
        let mode = if options.mode == ReaderMode::Automatic || !is_known && is_global { Some(usual).filter(|_| is_known) } else { Some(options.mode) };
        let modes = ReaderMode::ALL.iter().map(|m| {
            (stored_name(m), if is_series && *m == ReaderMode::Automatic && is_known { t::settings::automatic_with(usual.label()) } else { m.label() })
        });
        let modes = illustrated::<ReaderMode>(picker("mode", t::settings::READING_MODE.get(), stored_name(&options.mode), modes));
        let footer = match scope {
            ReaderScope::All => t::settings::FOR_ALL_SERIES_EXCEPT_WHERE_ONE,
            ReaderScope::Kind { .. } => t::settings::ONLY_FOR_THIS_KIND,
            ReaderScope::Series { .. } => t::settings::ONLY_FOR_THIS_SERIES_WHAT_YOU,
        };
        let matters = |part: &&ReaderSettingsPage| mode.is_none_or(|m| **part != if m.is_long_strip() { ReaderSettingsPage::Pages } else { ReaderSettingsPage::LongStrip });
        let mut form = match part {
            ReaderSettingsPage::Quick => vec![
                section("", footer.get(), vec![modes, match mode {
                    Some(m) if m.is_long_strip() => side_margins(&options),
                    _ => illustrated::<PageFit>(choice!("fit", t::settings::SIZE.get(), options.fit, PageFit)),
                }]),
                section(if is_global { "" } else { t::reader::ALL_SERIES.get() }, "", brightness(&options)),
                section(t::common::MORE.get(), "", ReaderSettingsPage::LINKS.concat().iter().filter(matters).map(|p| p.link()).collect()),
                section("", "", self.reader_resets(&layers, &options, is_known)?),
            ],
            ReaderSettingsPage::Main => {
                let mut form = vec![section("", footer.get(), vec![modes])];
                form.extend(ReaderSettingsPage::LINKS.iter().map(|links| section("", "", links.iter().filter(matters).map(|p| p.link()).collect())));
                form.push(section("", "", self.reader_resets(&layers, &options, is_known)?));
                form
            }
            _ => part.sections(&options, mode, is_global),
        };
        if part == ReaderSettingsPage::Erasing && is_global {
            let hidden = self.hidden_pages()?.len();
            let list = row("hiddenPages", t::settings::HIDDEN_PAGES.get(), FormControl::Link { destination: SettingsLink::HiddenPages, detail: Some(hidden.to_string()) });
            form[0].rows.extend(list.filter(|_| hidden > 0));
        }
        if self.app_options()?.is_eink() {
            for section in &mut form {
                section.rows.retain(|r| !SET_BY_EINK.contains(&r.id.as_str()));
                // The zones have no colors there.
                if section.footer.as_deref() == Some(t::settings::BLUE_GOES_ON_ORANGE_GOES_BACK.get()) {
                    section.footer = Some(t::settings::DARK_GOES_ON_LIGHT_GOES_BACK.get().to_owned());
                }
            }
        }
        form.retain(|s| !s.rows.is_empty());
        self.add_override_notes(&mut form, &scope, usual, part, reading)?;
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            row.symbol = SYMBOLS.iter().find(|(id, _)| *id == row.id).map(|(_, symbol)| (*symbol).to_owned());
            let has_value = !matches!(row.control, FormControl::Page { .. } | FormControl::Link { .. } | FormControl::Action { .. });
            row.can_override = !is_global && has_value && !GLOBAL_ONLY.contains(&row.id.as_str());
            row.is_overridden = layers.overrides().is_some_and(|own| own.contains_key(&row.id));
        }
        Ok(form)
    }
    pub fn change_reader(&self, scope: ReaderScope, id: String, value: FormValue) -> Result<()> {
        let scope = if GLOBAL_ONLY.contains(&id.as_str()) { ReaderScope::All } else { scope };
        let layers = self.layers(&scope)?;
        match (id.as_str(), value) {
            ("reset", _) => self.store.clear_settings(&layers.scope, READER_PREFIX),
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
                // An override with the inherited value is deleted, so that later changes for all series reach this one.
                self.store.update_settings(READER_PREFIX, &[(&self.scope_to_write(&scope)?, id, new.get(id).filter(|v| usual.get(id) != Some(v)))])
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
    /// Notes on each row when the open series or its kind overrides the value, because changing it then has no visible effect there.
    fn add_override_notes(&self, form: &mut [FormSection], scope: &ReaderScope, usual: ReaderMode, part: ReaderSettingsPage, reading: Option<ReaderScope>) -> Result<()> {
        let Some(series) = reading.filter(|series| series != scope) else { return Ok(()) };
        let above = self.layers(&series)?;
        let theirs: Vec<_> = self.reader_form(series.clone(), usual, part, None)?.into_iter().flat_map(|s| s.rows).collect();
        let kind = match &series {
            ReaderScope::Series { tracker, id } => self.series_kind(tracker.clone(), id.clone())?.map(|kind| kind.label()),
            _ => None,
        };
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            let Some(value) = theirs.iter().find(|r| r.id == row.id).and_then(|r| r.control.value_text()) else { continue };
            row.note = if above.overrides().is_some_and(|own| own.contains_key(&row.id)) {
                Some(t::reader::this_series_uses(value))
            } else if *scope == ReaderScope::All && above.has_inherited_override(&row.id) {
                kind.clone().map(|kind| t::reader::kind_uses(kind, value))
            } else {
                None
            };
        }
        Ok(())
    }
    /// The rows that reset settings.
    fn reader_resets(&self, layers: &Layers, options: &ReaderOptions, is_reading: bool) -> Result<Vec<Option<FormRow>>> {
        let reset = |label: &str, enabled| row("reset", label, FormControl::Action { is_destructive: true, question: None }).map(|r| FormRow { is_enabled: enabled, ..r });
        if let Some(own) = layers.overrides() {
            let label = if layers.scope.starts_with("kind:") { t::settings::RESET_THIS_KIND } else { t::settings::RESET_THIS_SERIES };
            return Ok(vec![reset(label.get(), !own.is_empty())]);
        }
        // Resetting everything is only possible in the settings, so that nobody does it by accident while reading.
        if is_reading {
            return Ok(vec![]);
        }
        let own = row("resetSeries", t::settings::RESET_ALL_SERIES.get(), FormControl::Action {
            is_destructive: true,
            question: Some(FormQuestion {
                title: t::settings::RESET_ALL_SERIES_2.get().to_owned(),
                message: t::settings::THOSE_WITH_SETTINGS_OF_THEIR_OWN.get().to_owned(),
                button: t::settings::RESET.get().to_owned(),
            }),
        });
        let has_own = self.store.has_settings(ALL_SERIES_SCOPES, READER_PREFIX)? || self.store.has_settings(ALL_KIND_SCOPES, READER_PREFIX)?;
        Ok(vec![reset(t::settings::RESET_READER_SETTINGS.get(), *options != ReaderOptions::default()), own.map(|r| FormRow { is_enabled: has_own, ..r })])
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
    use crate::all_sources::BUILT_IN;
    use crate::SeriesKind;
    use crate::tests::Fixture;
    use serde_json::json;

    fn rows(form: &[FormSection]) -> Vec<FormRow> {
        form.iter().flat_map(|s| s.rows.clone()).collect()
    }
    fn every_row(core: &Vendetta, scope: ReaderScope, usual: ReaderMode) -> Vec<FormRow> {
        ReaderSettingsPage::PAGES.iter().flat_map(|part| rows(&core.reader_form(scope.clone(), usual, *part, None).unwrap())).collect()
    }

    #[test]
    fn what_was_a_switch_is_still_known() {
        let read = |stored: Value| serde_json::from_value::<ReaderOptions>(stored).unwrap();
        let old = read(json!({ "keepsAwake": false, "inverts": true }));
        assert_eq!((old.screen_timeout, old.color_inversion), (ScreenTimeout::System, ColorInversion::All));
        assert_eq!(read(json!({ "keepsAwake": true, "inverts": false })), ReaderOptions::default());
        assert_eq!(read(serde_json::to_value(&old).unwrap()), old);
    }
    #[test]
    fn pages_only_start_over_for_what_changes_them() {
        // All other settings are drawn over the pages or only affect input.
        const DRAWN: [&str; 26] = ["mode", "backdrop", "fullSize", "sharpens", "cleansScans", "inverts", "fit", "landscapeFit", "pageTurn", "readsPanels", "keepsZoom", "wide", "splitsBackwards",
            "keepsDrawings", "spread", "coverAlone", "cropsPages", "pageCropStrength", "padding", "paddingUse", "stripGap", "stripWide", "cropsStrips", "stripCropStrength", "cutsGaps", "showsTurns"];
        let usual = ReaderOptions::default();
        let with_all_rows = ReaderOptions { side_padding: 0.1, wide_pages: WidePages::Split, crops_pages: true, crops_long_strips: true, ..usual.clone() };
        for row in ReaderSettingsPage::PAGES.iter().flat_map(|p| rows(&p.sections(&with_all_rows, None, true))) {
            let changes: Vec<_> = match row.control {
                FormControl::Switch { is_on: on, .. } => vec![FormValue::Toggle { is_on: !on }],
                FormControl::Choice { options, .. } => options.into_iter().map(|o| FormValue::Text { text: o.value }).collect(),
                FormControl::Slider { min, max, .. } => vec![FormValue::Number { number: min }, FormValue::Number { number: max }],
                FormControl::Stepper { min, max, .. } => vec![FormValue::Number { number: min.into() }, FormValue::Number { number: max.into() }],
                _ => continue,
            };
            let is_new = changes.into_iter().any(|value| with_changed_setting(&with_all_rows, &row.id, value).unwrap().page_layout_options() != with_all_rows.page_layout_options());
            assert_eq!(is_new, DRAWN.contains(&row.id.as_str()), "{}", row.id);
        }
        // Inverting all pages is a filter over them. Only inverting pages with a white background changes the bitmaps.
        assert_eq!(ReaderOptions { color_inversion: ColorInversion::All, ..usual.clone() }.page_layout_options(), usual.page_layout_options());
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
    fn the_sheet_has_what_changes_while_reading() {
        let core = Fixture::new().open();
        let one = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let ids = |scope, usual, part| rows(&core.reader_form(scope, usual, part, None).unwrap()).into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(one(), ReaderMode::RightToLeft, ReaderSettingsPage::Quick)[..4], ["mode", "fit", "ownBrightness", "part.pages"]);
        assert_eq!(ids(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick)[..4], ["mode", "padding", "ownBrightness", "part.strips"]);
        // The form changes with the mode, also in the settings for all series.
        core.set_reader_mode(ReaderScope::All, Some(ReaderMode::LeftToRight)).unwrap();
        assert_eq!(ids(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick)[1], "fit");
        let more = ids(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick);
        assert!(more.contains(&"part.pages".into()) && !more.contains(&"part.strips".into()), "{more:?}");
        let main = ids(ReaderScope::All, ReaderMode::Automatic, ReaderSettingsPage::Main);
        assert!(["part.pages", "part.strips", "resetSeries"].iter().all(|id| main.contains(&(*id).into())), "everything can be set there: {main:?}");

        // The brightness is the same for all series.
        core.change_reader(one(), "ownBrightness".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert!(core.reader_options(ReaderScope::All).unwrap().custom_brightness);
        assert_eq!(ids(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick)[2..4], ["ownBrightness", "brightness"]);
        let all = core.reader_form(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick, None).unwrap();
        assert!(all.iter().all(|s| !s.rows.is_empty()), "no gap where nothing can be reset");
        // Custom zones can only be opened in the settings for all series. Other scopes have a note about that.
        core.change_reader(ReaderScope::All, "pageTaps".into(), FormValue::Text { text: "own".into() }).unwrap();
        let below = |scope| core.reader_form(scope, ReaderMode::LeftToRight, ReaderSettingsPage::Taps, None).unwrap()[0].footer.clone();
        assert_eq!((below(ReaderScope::All), below(one()).as_deref()), (None, Some(t::settings::OWN_ZONES_ARE_IN_SETTINGS.get())));
    }
    #[test]
    fn settings_that_eink_replaces_are_hidden() {
        let core = Fixture::new().open();
        let shown = || ReaderSettingsPage::PAGES.iter().flat_map(|p| rows(&core.reader_form(ReaderScope::All, ReaderMode::Automatic, *p, None).unwrap())).map(|r| r.id).collect::<Vec<_>>();
        let changes = |id: &str| {
            let usual = ReaderOptions::default();
            let other = |value| with_changed_setting(&usual, id, value).ok().filter(|o| *o != usual);
            let values = [FormValue::Number { number: 0.6 }, FormValue::Toggle { is_on: !usual.animates_turns }, FormValue::Text { text: "gray".into() }, FormValue::Text { text: "all".into() }];
            values.into_iter().find_map(other).unwrap_or_else(|| panic!("{id}")).on_eink(1.2) == usual.on_eink(1.2)
        };
        let before = shown();
        assert!(SET_BY_EINK.iter().all(|id| before.iter().any(|r| r == id) && changes(id)));
        core.set_app_options(crate::AppOptions { uses_eink: Some(true), ..Default::default() }).unwrap();
        assert_eq!(before.into_iter().filter(|id| !shown().contains(id)).collect::<Vec<_>>().len(), SET_BY_EINK.len());
    }
    #[test]
    fn settings_for_all_say_where_the_series_on_the_screen_differs() {
        let core = Fixture::new().open();
        let one = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let note = |id: &str, part| rows(&core.reader_form(ReaderScope::All, ReaderMode::LongStrip, part, Some(one())).unwrap()).into_iter().find(|r| r.id == id).unwrap().note;
        assert_eq!(note("padding", ReaderSettingsPage::Quick), None);
        core.change_reader(one(), "padding".into(), FormValue::Number { number: 0.2 }).unwrap();
        core.change_reader(one(), "cropsStrips".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(note("padding", ReaderSettingsPage::Quick), Some(t::reader::this_series_uses("20%")));
        assert_eq!(note("cropsStrips", ReaderSettingsPage::LongStrip), Some(t::reader::this_series_uses(t::settings::ON.get())));
        assert_eq!(note("cutsGaps", ReaderSettingsPage::LongStrip), None);
        let own = rows(&core.reader_form(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick, Some(one())).unwrap());
        assert!(own.iter().all(|r| r.note.is_none()), "it says so itself");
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
    fn series_read_differently() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let named = |tracker: &str, id: &str| ReaderScope::Series { tracker: tracker.to_owned(), id: id.to_owned() };
        let one = |series: &str| named("test", series);
        let of = |series: &str| core.reader_options(one(series)).unwrap();
        let change = |series: Option<&str>, id: &str, value| core.change_reader(series.map_or(ReaderScope::All, one), id.to_owned(), value).unwrap();
        core.set_reader_mode(one("a"), Some(ReaderMode::LongStrip)).unwrap();
        assert_eq!((of("a").mode, of("b").mode), (ReaderMode::LongStrip, ReaderMode::Automatic));
        let mode_in = |tracker: &str, id: &str| core.reader_options(named(tracker, id)).unwrap().mode;
        assert_eq!(mode_in("other", "a"), ReaderMode::Automatic, "another series that has the same id");
        assert_eq!(mode_in(BUILT_IN, "@test/a"), ReaderMode::LongStrip, "the same one in the list of all");
        change(None, "dim", FormValue::Number { number: 0.5 });
        assert_eq!(of("a").dimming, 0.5);
        change(Some("a"), "dim", FormValue::Number { number: 0.0 });
        assert_eq!((of("a").dimming, of("b").dimming), (0.0, 0.5));
        let own = || every_row(&core, one("a"), ReaderMode::Vertical).into_iter().filter(|r| r.is_overridden).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(own(), ["mode", "dim"]);
        change(Some("a"), "dim", FormValue::Default);
        assert_eq!((of("a").dimming, own()), (0.5, vec!["mode".to_owned()]));
        assert!(core.change_reader(one("a"), "dim".to_owned(), FormValue::Text { text: "x".to_owned() }).is_err());
        change(Some("a"), "reset", FormValue::Toggle { is_on: true });
        assert_eq!(of("a").mode, ReaderMode::Automatic);
        assert_eq!(of("a").dimming, 0.5);
    }

    #[test]
    fn kinds_of_series_read_differently() {
        let core = Fixture::new().open();
        let t = || "test".to_owned();
        for (id, country) in [("a", "KR"), ("b", "KR"), ("c", "JP")] {
            core.cache_response("test", "series", (id,), &json!({ "id": id, "title": id, "country": country })).unwrap();
        }
        let item = crate::SeriesItem { id: "saved".into(), title: "x".into(), country: Some("HK".into()), ..Default::default() };
        core.set_tracking(t(), item, Some(crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() })).unwrap();
        assert_eq!(["a", "c", "saved", "x"].map(|id| core.series_kind(t(), id.into()).unwrap()), [Some(SeriesKind::Manhwa), Some(SeriesKind::Manga), Some(SeriesKind::Manhua), None]);

        let one = |id: &str| ReaderScope::Series { tracker: t(), id: id.into() };
        let manhwa = || ReaderScope::Kind { kind: SeriesKind::Manhwa };
        let dims = || ["a", "b", "c"].map(|id| core.reader_options(one(id)).unwrap().dimming);
        let set = |scope, dim| core.change_reader(scope, "dim".into(), FormValue::Number { number: dim }).unwrap();
        set(one("b"), 0.3);
        set(manhwa(), 0.5);
        set(ReaderScope::All, 0.1);
        assert_eq!(dims(), [0.5, 0.3, 0.1]);
        let own = |scope| every_row(&core, scope, ReaderMode::LongStrip).into_iter().filter(|r| r.is_overridden).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!((own(manhwa()), own(one("a")), own(one("b"))), (vec!["dim".to_owned()], vec![], vec!["dim".to_owned()]));

        // The button in the reader deletes an override with the inherited value.
        core.change_reader(manhwa(), "cropsStrips".into(), FormValue::Toggle { is_on: true }).unwrap();
        core.set_reader_crop(one("a"), ReaderMode::LongStrip, false).unwrap();
        assert!(!core.reader_options(one("a")).unwrap().crops_long_strips);
        core.set_reader_crop(one("a"), ReaderMode::LongStrip, true).unwrap();
        assert_eq!(own(one("a")), [""; 0]);

        core.change_reader(manhwa(), "reset".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(dims(), [0.1, 0.3, 0.1]);
    }

    #[test]
    fn reader_settings_have_symbols_and_drawings() {
        let fixture = Fixture::new();
        let all = every_row(&fixture.open(), ReaderScope::All, ReaderMode::Automatic);
        assert!(all.iter().all(|r| r.symbol.is_some()), "{:?}", all.iter().find(|r| r.symbol.is_none()));
        for row in all {
            if let FormControl::Choice { options, .. } = row.control {
                assert!(options.iter().all(|o| o.illustration.is_some() == options[0].illustration.is_some()), "{}", row.id);
            }
        }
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
