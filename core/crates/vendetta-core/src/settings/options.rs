//! The settings with a fixed set of choices.


use serde::{Deserialize, Serialize};

use crate::t;

/// Defines enums whose cases have a label.
macro_rules! choices {
    ($($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident = $label:expr),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, uniffi::Enum)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { $($(#[$variant_doc])* $variant),+ }
        #[uniffi::export]
        impl $name {
            pub fn label(&self) -> String {
                match self { $(Self::$variant => $label),+ }.into()
            }
        }
        impl $name {
            #[allow(dead_code)]
            pub(crate) const ALL: &[Self] = &[$(Self::$variant),+];
        }
    )+};
}
pub(crate) use choices;

#[uniffi::export]
impl ChapterTitles {
    /// Whether the title of a chapter is shown. Titles can contain spoilers.
    pub fn shows_title(&self, is_read: bool) -> bool {
        match self {
            Self::Shown => true,
            Self::Unread => is_read,
            Self::Hidden => false,
        }
    }
}

choices! {
    /// The tab that the app opens with.
    StartTab { #[default] First = t::start_tab::FIRST, Library = t::start_tab::LIBRARY, Search = t::start_tab::SEARCH }
    CornerStyle { #[default] Tracker = t::corners::TRACKER, Square = t::corners::SQUARE, Small = t::corners::SMALL, Large = t::corners::LARGE }
    ChapterTitles { #[default] Shown = t::chapter_titles::SHOWN, Unread = t::chapter_titles::UNREAD, Hidden = t::chapter_titles::HIDDEN }
    /// The action of a swipe over a chapter.
    ChapterSwipe { #[default] Off = t::chapter_swipe::OFF, Read = t::chapter_swipe::READ, Bookmark = t::chapter_swipe::BOOKMARK, Download = t::chapter_swipe::DOWNLOAD }
    /// Which series of the library are hidden from lists and search.
    LibraryInLists { #[default] Shown = t::library_in_lists::SHOWN, NotDropped = t::library_in_lists::NOT_DROPPED, #[serde(rename = "notDone")] NotFinished = t::library_in_lists::NOT_DONE, Hidden = t::library_in_lists::HIDDEN }
    /// The action of a tap on a series in the library.
    LibraryTap { #[default] Page = t::library_tap::PAGE, Reading = t::library_tap::READING }
    /// When a long strip has side margins.
    MarginUsage { #[default] Always = t::margin_use::ALWAYS, #[serde(rename = "upright")] Portrait = t::margin_use::UPRIGHT, #[serde(rename = "sideways")] Landscape = t::margin_use::SIDEWAYS }
    /// Whether notifications contain the title of the series.
    NotificationNames { #[default] Always = t::notification_names::ALWAYS, NotMature = t::notification_names::NOT_MATURE, Never = t::notification_names::NEVER }
    /// When notifications come.
    NotificationTime { #[default] Always = t::notification_time::ALWAYS, Quiet = t::notification_time::QUIET, Daily = t::notification_time::DAILY }
    BackupInterval { Never = t::backup_every::NEVER, Day = t::backup_every::DAY, #[default] Week = t::backup_every::WEEK }
    /// What happens to a downloaded chapter after it was read.
    AfterReading { #[default] Keep = t::after_reading::KEEP, Remove = t::after_reading::REMOVE, Keep1 = t::after_reading::KEEP1, Keep3 = t::after_reading::KEEP3, Keep5 = t::after_reading::KEEP5 }
    /// The mark for unread chapters on covers.
    UnreadMark { #[default] Number = t::unread_mark::NUMBER, Dot = t::unread_mark::DOT, Off = t::unread_mark::OFF }
    /// The groups that the library is divided into.
    LibraryGrouping { #[default] Off = t::library_grouping::OFF, Status = t::library_grouping::STATUS, Category = t::library_grouping::CATEGORY, Type = t::library_grouping::TYPE, Source = t::library_grouping::SOURCE }
    /// The function of the volume keys in the reader.
    VolumeKeys { #[default] On = t::volume_keys::ON, Reversed = t::volume_keys::REVERSED, Off = t::volume_keys::OFF }
    /// How long the screen stays on after the last touch.
    ScreenTimeout { #[default] Always = t::stays_on::ALWAYS, Minutes5 = t::stays_on::MINUTES5, Minutes15 = t::stays_on::MINUTES15, Minutes30 = t::stays_on::MINUTES30, #[serde(rename = "off")] System = t::stays_on::OFF }
    /// When a chapter counts as read.
    ReadThreshold {
        #[default] LastPage = t::read_point::LAST_PAGE,
        #[serde(rename = "threeBefore")]
        ThreePagesBeforeEnd = t::read_point::THREE_BEFORE,
        #[serde(rename = "mostOfIt")]
        MostPages = t::read_point::MOST_OF_IT,
    }
    ColorInversion {
        #[default] Off = t::inversion::OFF,
        All = t::inversion::ALL,
        /// Colored pages and those with a dark background aren't inverted.
        #[serde(rename = "white")]
        LightPages = t::inversion::WHITE,
    }
    /// When dimming, warmth and inversion apply.
    DimmingSchedule { #[default] Always = t::darken_when::ALWAYS, DarkMode = t::darken_when::DARK_MODE, Night = t::darken_when::NIGHT }
    /// When automatic page turning and scrolling stops.
    AutoStopDelay { #[default] Never = t::stop_after::NEVER, #[serde(rename = "quarter")] Minutes15 = t::stop_after::QUARTER, #[serde(rename = "half")] Minutes30 = t::stop_after::HALF, #[serde(rename = "hour")] OneHour = t::stop_after::HOUR, TwoHours = t::stop_after::TWO_HOURS }
    /// The app icon on the home screen. The system stores the choice.
    AppIcon { #[default] V = t::app_icon::V, Fu = t::app_icon::FU, Fuku = t::app_icon::FUKU }
    /// The DNS server. All except the system's are used over HTTPS.
    DnsProvider { #[default] #[serde(rename = "usual")] System = t::name_lookup::USUAL, Cloudflare = t::name_lookup::CLOUDFLARE, Google = t::name_lookup::GOOGLE, Quad9 = t::name_lookup::QUAD9 }
    TitleLanguage { #[default] Site = t::title_language::SITE, English = t::title_language::ENGLISH, Romanized = t::title_language::ROMANIZED, Original = t::title_language::ORIGINAL }
    DateStyle { #[default] Relative = t::date_style::RELATIVE, Date = t::date_style::DATE }
    ReaderMode {
        /// Depends on the kind and the reading direction of the series.
        #[default] Automatic = t::reader_mode::AUTOMATIC,
        RightToLeft = t::reader_mode::RIGHT_TO_LEFT,
        LeftToRight = t::reader_mode::LEFT_TO_RIGHT,
        Vertical = t::reader_mode::VERTICAL,
        #[serde(rename = "strip")]
        LongStrip = t::reader_mode::STRIP,
        #[serde(rename = "stripWithGaps")]
        LongStripWithGaps = t::reader_mode::STRIP_WITH_GAPS,
    }
    TapZones {
        #[default] Automatic = t::tap_zones::AUTOMATIC,
        Sides = t::tap_zones::SIDES,
        LShape = t::tap_zones::LSHAPE,
        Kindle = t::tap_zones::KINDLE,
        Edges = t::tap_zones::EDGES,
        /// Zones that the user arranged.
        #[serde(rename = "own")]
        Custom = t::tap_zones::OWN,
        Off = t::tap_zones::OFF,
    }
    /// Where the status line of the reader is.
    StatusLinePosition { #[default] Bottom = t::line_place::BOTTOM, BottomLeft = t::line_place::BOTTOM_LEFT, BottomRight = t::line_place::BOTTOM_RIGHT, Top = t::line_place::TOP, TopLeft = t::line_place::TOP_LEFT, TopRight = t::line_place::TOP_RIGHT }
    StatusLineSize { #[default] Small = t::line_size::SMALL, Medium = t::line_size::MEDIUM, Large = t::line_size::LARGE }
    /// The size of the tap zones.
    TapSize { Small = t::tap_size::SMALL, #[default] Medium = t::tap_size::MEDIUM, Large = t::tap_size::LARGE }
    TapInversion { #[default] None = t::tap_swap::NONE, Horizontal = t::tap_swap::HORIZONTAL, Vertical = t::tap_swap::VERTICAL, Both = t::tap_swap::BOTH }
    PageTurn {
        #[default] Slide = t::page_turn::SLIDE,
        /// The next page slides over the current one, which doesn't move.
        Cover = t::page_turn::COVER,
        Fade = t::page_turn::FADE,
    }
    /// The page fit on a screen that is wider than high.
    LandscapeFit { #[default] Same = t::landscape_fit::SAME, Screen = t::page_fit::SCREEN, Width = t::page_fit::WIDTH, Height = t::page_fit::HEIGHT }
    /// How much counts as border when pages are cropped.
    CropStrength {
        Light = t::crop_strength::LIGHT,
        #[default] Medium = t::crop_strength::MEDIUM,
        Strong = t::crop_strength::STRONG,
        /// The user cropped a page, and all others are cropped like it.
        #[serde(rename = "own")]
        Custom = t::crop_strength::OWN,
    }
    PageFit { #[default] Screen = t::page_fit::SCREEN, Width = t::page_fit::WIDTH, Height = t::page_fit::HEIGHT, Original = t::page_fit::ORIGINAL }
    /// A page of the reader's settings.
    ReaderSettingsPage {
        /// The reading mode and links to the other pages.
        #[default] Main = t::settings_screen::READER,
        /// The settings that are often changed while reading.
        Quick = t::settings_screen::READER,
        Pages = t::settings::PAGE_LAYOUT,
        #[serde(rename = "strips")]
        LongStrip = t::settings::STRIPS,
        Taps = t::settings::TAPS_AND_BUTTONS,
        Screen = t::settings::SCREEN,
        #[serde(rename = "colours")]
        Colors = t::settings::BRIGHTNESS_AND_COLORS,
        Chapters = t::settings::CHAPTERS,
        Erasing = t::settings::ADVERTISEMENTS_AND_BANNERS,
    }
    WidePages { #[default] Whole = t::wide_pages::WHOLE, Halves = t::wide_pages::HALVES, Zoom = t::wide_pages::ZOOM, Split = t::wide_pages::SPLIT, Rotate = t::wide_pages::ROTATE, RotateLeft = t::wide_pages::ROTATE_LEFT }
    LongStripWidePages { #[default] Whole = t::wide_pages::WHOLE, RightFirst = t::wide_pages::RIGHT_HALF_FIRST, LeftFirst = t::wide_pages::LEFT_HALF_FIRST, Rotate = t::wide_pages::ROTATE, RotateLeft = t::wide_pages::ROTATE_LEFT }
    TwoPageMode {
        Never = t::two_pages::NEVER,
        #[default] Landscape = t::two_pages::LANDSCAPE,
        /// On the large screen of a phone that folds.
        Unfolded = t::two_pages::UNFOLDED,
        Always = t::two_pages::ALWAYS,
    }
    ReaderBackground { #[default] Black = t::reader_backdrop::BLACK, Gray = t::reader_backdrop::GRAY, White = t::reader_backdrop::WHITE, System = t::reader_backdrop::SYSTEM, Page = t::reader_backdrop::PAGE }
    ReaderRotation { #[default] Free = t::reader_rotation::FREE, Portrait = t::reader_rotation::PORTRAIT, Landscape = t::reader_rotation::LANDSCAPE }
}
