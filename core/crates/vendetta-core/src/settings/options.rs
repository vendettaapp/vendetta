//! Every setting of the app: its usual value, its name and where it stands. Both apps draw the forms from here.


use serde::{Deserialize, Serialize};

use crate::t;

/// Settings with a few choices, and what they're called.
macro_rules! choices {
    ($($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident = $label:expr),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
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

choices! {
    /// Where the app opens.
    StartTab { #[default] First = t::start_tab::FIRST, Library = t::start_tab::LIBRARY, Search = t::start_tab::SEARCH }
    Corners { #[default] Tracker = t::corners::TRACKER, Square = t::corners::SQUARE, Small = t::corners::SMALL, Large = t::corners::LARGE }
    ChapterTitles { #[default] Shown = t::chapter_titles::SHOWN, Unread = t::chapter_titles::UNREAD, Hidden = t::chapter_titles::HIDDEN }
    /// When strips have margins.
    MarginUse { #[default] Always = t::margin_use::ALWAYS, Upright = t::margin_use::UPRIGHT, Sideways = t::margin_use::SIDEWAYS }
    BackupEvery { Never = t::backup_every::NEVER, Day = t::backup_every::DAY, #[default] Week = t::backup_every::WEEK }
    /// What happens to a chapter on this device once it was read.
    AfterReading { #[default] Keep = t::after_reading::KEEP, Remove = t::after_reading::REMOVE, Keep1 = t::after_reading::KEEP1, Keep3 = t::after_reading::KEEP3, Keep5 = t::after_reading::KEEP5 }
    /// How covers show that there is something to read.
    UnreadMark { #[default] Number = t::unread_mark::NUMBER, Dot = t::unread_mark::DOT, Off = t::unread_mark::OFF }
    /// What the library is divided by.
    LibraryGrouping { #[default] Off = t::library_grouping::OFF, Status = t::library_grouping::STATUS, Category = t::library_grouping::CATEGORY, Type = t::library_grouping::TYPE, Source = t::library_grouping::SOURCE }
    /// Those of an Android phone.
    VolumeKeys { #[default] On = t::volume_keys::ON, Reversed = t::volume_keys::REVERSED, Off = t::volume_keys::OFF }
    /// How long pages turn and strips move by themselves.
    StopAfter { #[default] Never = t::stop_after::NEVER, Quarter = t::stop_after::QUARTER, Half = t::stop_after::HALF, Hour = t::stop_after::HOUR, TwoHours = t::stop_after::TWO_HOURS }
    /// The app's icon on the home screen. The system keeps which one it is. They are called what they show.
    AppIcon { #[default] V = "V", Fu = "ふ", Fuku = "復" } // not translated
    DateStyle { #[default] Relative = t::date_style::RELATIVE, Date = t::date_style::DATE }
    ReaderMode {
        /// Goes by what the tracker says about a series.
        #[default] Automatic = t::reader_mode::AUTOMATIC,
        RightToLeft = t::reader_mode::RIGHT_TO_LEFT,
        LeftToRight = t::reader_mode::LEFT_TO_RIGHT,
        Vertical = t::reader_mode::VERTICAL,
        Strip = t::reader_mode::STRIP,
        StripWithGaps = t::reader_mode::STRIP_WITH_GAPS,
    }
    TapZones {
        #[default] Automatic = t::tap_zones::AUTOMATIC,
        Sides = t::tap_zones::SIDES,
        LShape = t::tap_zones::LSHAPE,
        Kindle = t::tap_zones::KINDLE,
        Edges = t::tap_zones::EDGES,
        Off = t::tap_zones::OFF,
    }
    /// How much of the screen the zones take.
    TapSize { Small = t::tap_size::SMALL, #[default] Medium = t::tap_size::MEDIUM, Large = t::tap_size::LARGE }
    TapSwap { #[default] None = t::tap_swap::NONE, Horizontal = t::tap_swap::HORIZONTAL, Vertical = t::tap_swap::VERTICAL, Both = t::tap_swap::BOTH }
    PageFit { #[default] Screen = t::page_fit::SCREEN, Width = t::page_fit::WIDTH, Height = t::page_fit::HEIGHT, Original = t::page_fit::ORIGINAL }
    PageStart { #[default] Automatic = t::page_start::AUTOMATIC, Left = t::page_start::LEFT, Center = t::page_start::CENTER, Right = t::page_start::RIGHT }
    WidePages { #[default] Whole = t::wide_pages::WHOLE, Zoom = t::wide_pages::ZOOM, Split = t::wide_pages::SPLIT, Rotate = t::wide_pages::ROTATE }
    TwoPages { Never = t::two_pages::NEVER, #[default] Landscape = t::two_pages::LANDSCAPE, Always = t::two_pages::ALWAYS }
    ReaderBackdrop { #[default] Black = t::reader_backdrop::BLACK, Gray = t::reader_backdrop::GRAY, White = t::reader_backdrop::WHITE, System = t::reader_backdrop::SYSTEM, Page = t::reader_backdrop::PAGE }
    ReaderRotation { #[default] Free = t::reader_rotation::FREE, Portrait = t::reader_rotation::PORTRAIT, Landscape = t::reader_rotation::LANDSCAPE }
}
