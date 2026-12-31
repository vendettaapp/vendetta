//! Maps touches and keys to actions of the reader.

use serde::{Deserialize, Serialize};

use crate::settings::layers::ReaderScope;
use crate::settings::options::choices;
use crate::settings::illustrations::{self, Illustration, IllustrationColor};
use crate::settings::reader::{ReaderOptions, from_former_switch};
use crate::t;
use crate::{CoreError, ReaderMode, Result, TapSize, TapInversion, TapZones, Vendetta, VolumeKeys};

choices! {
    InputAction {
        #[default] #[serde(rename = "controls")] ToggleControls = t::input_action::CONTROLS,
        Forward = t::input_action::FORWARD,
        Back = t::input_action::BACK,
        NextChapter = t::reader::NEXT_CHAPTER,
        PreviousChapter = t::reader::PREVIOUS_CHAPTER,
        /// Opens the menu of the page under the finger.
        Menu = t::input_action::MENU,
        /// Adds the page under the finger to the favorites, or removes it.
        #[serde(rename = "favoritePage")]
        ToggleFavoritePage = t::reader_button::FAVORITE_PAGE,
        /// Zooms in at the finger, or out again.
        Zoom = t::input_action::ZOOM,
        /// Shows a magnifier at the finger until it is lifted.
        #[serde(rename = "closer")]
        Magnify = t::input_action::CLOSER,
        /// Starts or pauses automatic reading.
        #[serde(rename = "automatic")]
        ToggleAutomaticReading = t::reader_button::AUTOMATIC,
        Close = t::common::CLOSE,
        Nothing = t::input_action::NOTHING,
    }
}
impl InputAction {
    /// The actions for tap zones. Zooming is missing, as the double tap is for that.
    const TAP_ZONE_ACTIONS: &[Self] = &[Self::Forward, Self::Back, Self::ToggleControls, Self::NextChapter, Self::PreviousChapter, Self::Menu, Self::ToggleAutomaticReading, Self::Nothing];
    /// The actions for a double tap and a tap with two fingers.
    pub(crate) const TAP_ACTIONS: &[Self] = &[Self::Menu, Self::Zoom, Self::ToggleFavoritePage, Self::ToggleControls, Self::ToggleAutomaticReading, Self::NextChapter, Self::PreviousChapter, Self::Close, Self::Nothing];
    /// The actions for a long press. Only a finger that stays on the screen can move the magnifier.
    pub(crate) const LONG_PRESS_ACTIONS: &[Self] = &[Self::Menu, Self::Magnify, Self::Zoom, Self::ToggleFavoritePage, Self::ToggleControls, Self::ToggleAutomaticReading, Self::NextChapter, Self::PreviousChapter, Self::Close, Self::Nothing];
}

/// The keys of keyboards, remote controls and phones that the reader handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReaderKey {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Space,
    Enter,
    Escape,
    /// The letter N.
    Next,
    /// The letter P.
    Previous,
    VolumeUp,
    VolumeDown,
}

/// A touch or a key press. Positions go from 0 to 1 across the screen.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ReaderInput {
    Tap { x: f64, y: f64 },
    DoubleTap,
    LongPress,
    TwoFingerTap,
    /// `is_repeat` is true while the key is held down.
    Key { key: ReaderKey, is_repeat: bool },
}

/// For how long a tap can still be meant for a button that was just hidden.
const HIDDEN_BUTTON_SECONDS: f64 = 0.8;

/// The state of the reader that decides what an input does.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ReaderState {
    pub mode: ReaderMode,
    pub shows_controls: bool,
    pub is_automatic: bool,
    /// The page is enlarged by a pinch or a double tap.
    pub is_zoomed: bool,
    /// The time since the controls were hidden automatically.
    pub seconds_since_controls_hid: f64,
}
impl ReaderState {
    /// Whether a tap at `y` was meant for a button that was just hidden.
    fn is_tap_on_hidden_button(&self, y: f64) -> bool {
        self.seconds_since_controls_hid < HIDDEN_BUTTON_SECONDS && !self.shows_controls && !(0.15..=0.72).contains(&y)
    }
}

/// For reading from left to right. The left and right arrow keys are swapped in `RightToLeft`.
const KEY_BINDINGS: &[(ReaderKey, InputAction)] = &[
    (ReaderKey::Right, InputAction::Forward),
    (ReaderKey::Left, InputAction::Back),
    (ReaderKey::Down, InputAction::Forward),
    (ReaderKey::Up, InputAction::Back),
    (ReaderKey::PageDown, InputAction::Forward),
    (ReaderKey::PageUp, InputAction::Back),
    (ReaderKey::Space, InputAction::Forward),
    (ReaderKey::Enter, InputAction::ToggleControls),
    (ReaderKey::Escape, InputAction::Close),
    (ReaderKey::Next, InputAction::NextChapter),
    (ReaderKey::Previous, InputAction::PreviousChapter),
    (ReaderKey::VolumeDown, InputAction::Forward),
    (ReaderKey::VolumeUp, InputAction::Back),
];

impl InputAction {
    /// The color of the zone in illustrations. None for the zone that shows the controls.
    pub(crate) fn zone_color(self) -> Option<IllustrationColor> {
        match self {
            Self::Forward | Self::NextChapter => Some(IllustrationColor::Forward),
            Self::Back | Self::PreviousChapter => Some(IllustrationColor::Back),
            Self::ToggleControls => None,
            Self::Menu | Self::ToggleFavoritePage | Self::Zoom | Self::Magnify | Self::ToggleAutomaticReading | Self::Close | Self::Nothing => Some(IllustrationColor::Muted),
        }
    }
}
impl InputAction {
    fn mirrored(self, is_mirrored: bool) -> Self {
        match self {
            Self::Forward if is_mirrored => Self::Back,
            Self::Back if is_mirrored => Self::Forward,
            other => other,
        }
    }
}

/// The number of rows and columns of custom tap zones.
const GRID_SIZE: usize = 3;

impl TapZones {
    /// Replaces `Automatic` with the zones that it stands for.
    pub(crate) fn resolve_automatic(self, mode: ReaderMode) -> Self {
        match self {
            Self::Automatic if mode.is_long_strip() || mode == ReaderMode::Vertical => Self::LShape,
            Self::Automatic => Self::Sides,
            zones => zones,
        }
    }
}

/// The action of a tap at `x` and `y`. `custom` are the custom zones. All zones are defined for reading from left to right and mirrored in `RightToLeft`.
pub(crate) fn zone(zones: TapZones, custom: &[InputAction], mode: ReaderMode, inversion: TapInversion, size: TapSize, x: f64, y: f64) -> InputAction {
    let inversion = if zones == TapZones::Custom { TapInversion::None } else { inversion };
    let is_mirrored = (mode == ReaderMode::RightToLeft) != matches!(inversion, TapInversion::Horizontal | TapInversion::Both);
    let x = if is_mirrored { 1.0 - x } else { x };
    let y = if matches!(inversion, TapInversion::Vertical | TapInversion::Both) { 1.0 - y } else { y };
    let edge_size = size.reach();
    let (left, right, top, bottom) = (x < edge_size, x > 1.0 - edge_size, y < edge_size, y > 1.0 - edge_size);
    let pick = |back: bool, forward: bool| match (back, forward) {
        (true, _) => InputAction::Back,
        (_, true) => InputAction::Forward,
        _ => InputAction::ToggleControls,
    };
    match zones {
        TapZones::Automatic if zones.resolve_automatic(mode) == TapZones::LShape => zone(TapZones::LShape, custom, ReaderMode::Vertical, TapInversion::None, size, x, y),
        TapZones::Automatic | TapZones::Sides => pick(left, right),
        TapZones::LShape => pick(top || (left && !bottom), bottom || right),
        TapZones::Kindle if y < 0.2 => InputAction::ToggleControls,
        TapZones::Kindle => pick(left, true),
        TapZones::Edges if left || right => InputAction::Forward,
        TapZones::Edges => pick(bottom, false),
        TapZones::Off => InputAction::ToggleControls,
        TapZones::Custom => {
            let third = |low: bool, high: bool| if low { 0 } else { 1 + usize::from(high) };
            custom.get(third(top, bottom) * GRID_SIZE + third(left, right)).copied().unwrap_or_default()
        }
    }
}

/// Reads the setting of old versions, where the double tap could only be on (zoom) or off.
pub(crate) fn deserialize_double_tap<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<InputAction, D::Error> {
    from_former_switch(from, |on| if on { InputAction::Zoom } else { InputAction::Nothing })
}

#[uniffi::export]
impl ReaderOptions {
    /// The action of an input. None if the system should handle it, such as the volume keys while the controls are visible.
    pub fn input_action(&self, input: ReaderInput, state: ReaderState) -> Option<InputAction> {
        Some(match input {
            ReaderInput::Tap { .. } if state.is_automatic => InputAction::ToggleAutomaticReading,
            ReaderInput::Tap { .. } if state.shows_controls => InputAction::ToggleControls,
            ReaderInput::Tap { y, .. } if state.is_tap_on_hidden_button(y) => InputAction::ToggleControls,
            ReaderInput::Tap { x, y } => self.zone(state.mode, x, y),
            // Zooming out always works, whatever the double tap is set to.
            ReaderInput::DoubleTap if state.is_zoomed => InputAction::Zoom,
            ReaderInput::DoubleTap => self.double_tap,
            ReaderInput::LongPress => self.long_press,
            ReaderInput::TwoFingerTap => self.two_finger_tap,
            ReaderInput::Key { key, is_repeat } => {
                let is_volume = matches!(key, ReaderKey::VolumeUp | ReaderKey::VolumeDown);
                let volume = if cfg!(target_os = "ios") { self.iphone_volume_keys } else { self.volume_keys };
                if is_volume && (state.shows_controls || volume == VolumeKeys::Off) {
                    return None;
                }
                let is_mirrored = match key {
                    ReaderKey::Left | ReaderKey::Right => state.mode == ReaderMode::RightToLeft,
                    _ => is_volume && volume == VolumeKeys::Reversed,
                };
                let (_, action) = KEY_BINDINGS.iter().find(|(k, _)| *k == key)?;
                // A key that is held down would flip through the chapter.
                if is_repeat { InputAction::Nothing } else { action.mirrored(is_mirrored) }
            }
        })
    }
    /// Whether a tap at `x` and `y` has to wait for a possible double tap. Taps that turn pages don't, as a delay of a third of a second would
    /// feel slow at every page. So a double tap only works in zones that don't turn pages, usually the middle, while a pinch works everywhere.
    /// On a zoomed page all taps wait, so that a double tap zooms out anywhere, unless the zoom is kept while turning pages.
    pub fn should_wait_for_double_tap(&self, x: f64, y: f64, state: ReaderState) -> bool {
        match self.input_action(ReaderInput::Tap { x, y }, state) {
            Some(InputAction::Forward | InputAction::Back) => state.is_zoomed && !self.keeps_zoom,
            _ => state.is_zoomed || self.double_tap != InputAction::Nothing,
        }
    }
}
impl ReaderOptions {
    fn zone(&self, mode: ReaderMode, x: f64, y: f64) -> InputAction {
        if mode.is_long_strip() {
            zone(self.long_strip_tap_zones, &self.custom_long_strip_tap_zones, mode, self.long_strip_tap_inversion, self.long_strip_tap_size, x, y)
        } else {
            zone(self.page_tap_zones, &self.custom_page_tap_zones, mode, self.page_tap_inversion, self.page_tap_size, x, y)
        }
    }
}

/// The initial custom tap zones for the paged modes.
pub(crate) const DEFAULT_PAGE_ZONES: [InputAction; GRID_SIZE * GRID_SIZE] = {
    use InputAction::*;
    [Back, ToggleControls, Forward, Back, ToggleControls, Forward, Back, ToggleControls, Forward]
};
pub(crate) const DEFAULT_LONG_STRIP_ZONES: [InputAction; GRID_SIZE * GRID_SIZE] = {
    use InputAction::*;
    [Back, Back, Back, Back, ToggleControls, Forward, Forward, Forward, Forward]
};

/// The data of the screen for custom tap zones.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TapZoneGrid {
    /// Row by row from the top left, three zones in each.
    pub zones: Vec<InputAction>,
    /// The size of the outer zones as a fraction of the screen.
    pub edge_size: f64,
    pub choices: Vec<InputAction>,
    pub illustration: Illustration,
}

#[uniffi::export]
impl Vendetta {
    pub fn tap_zone_grid(&self, is_long_strip: bool) -> Result<TapZoneGrid> {
        let options = self.reader_options(ReaderScope::All)?;
        let illustration = illustrations::tap_zones(TapZones::Custom, None, &options, if is_long_strip { ReaderMode::LongStrip } else { ReaderMode::LeftToRight });
        let (zones, size) = if is_long_strip { (options.custom_long_strip_tap_zones, options.long_strip_tap_size) } else { (options.custom_page_tap_zones, options.page_tap_size) };
        Ok(TapZoneGrid { illustration, zones, edge_size: size.reach(), choices: InputAction::TAP_ZONE_ACTIONS.to_vec() })
    }
    /// Saves custom tap zones. None restores the default ones.
    pub fn set_tap_zone_grid(&self, is_long_strip: bool, zones: Option<Vec<InputAction>>) -> Result<()> {
        let zones = zones.unwrap_or_else(|| if is_long_strip { DEFAULT_LONG_STRIP_ZONES.to_vec() } else { DEFAULT_PAGE_ZONES.to_vec() });
        if zones.len() != GRID_SIZE * GRID_SIZE || !zones.contains(&InputAction::ToggleControls) {
            return Err(CoreError::plugin(t::settings::ONE_HAS_TO_SHOW_CONTROLS.get()));
        }
        self.update_reader_options(|all| if is_long_strip { all.custom_long_strip_tap_zones = zones } else { all.custom_page_tap_zones = zones })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::layers::OLD_READER_KEY;
    use crate::tests::Fixture;
    use InputAction::*;

    fn state(mode: ReaderMode) -> ReaderState {
        ReaderState { mode, shows_controls: false, is_automatic: false, is_zoomed: false, seconds_since_controls_hid: 100.0 }
    }
    const LTR: ReaderMode = ReaderMode::LeftToRight;
    const RTL: ReaderMode = ReaderMode::RightToLeft;

    #[test]
    fn tap_zones_follow_the_mode_and_settings() {
        let action = |zones: TapZones, mode, inversion, x, y| zone(zones, &[], mode, inversion, TapSize::Medium, x, y);
        assert_eq!([0.1, 0.5, 0.9].map(|x| action(TapZones::Automatic, LTR, TapInversion::None, x, 0.5)), [Back, ToggleControls, Forward]);
        assert_eq!([0.1, 0.5, 0.9].map(|x| action(TapZones::Automatic, RTL, TapInversion::None, x, 0.5)), [Forward, ToggleControls, Back]);
        assert_eq!(action(TapZones::Automatic, RTL, TapInversion::Horizontal, 0.1, 0.5), Back);
        assert_eq!([0.1, 0.5, 0.9].map(|y| action(TapZones::Automatic, ReaderMode::LongStrip, TapInversion::None, 0.5, y)), [Back, ToggleControls, Forward]);
        assert_eq!(action(TapZones::Automatic, ReaderMode::LongStrip, TapInversion::Vertical, 0.5, 0.1), Forward);
        let sized = |size, x| ReaderOptions { page_tap_size: size, ..Default::default() }.input_action(ReaderInput::Tap { x, y: 0.5 }, state(LTR)).unwrap();
        assert_eq!([TapSize::Small, TapSize::Medium, TapSize::Large].map(|size| sized(size, 0.7)), [ToggleControls, Forward, Forward]);
        assert_eq!([TapSize::Small, TapSize::Medium, TapSize::Large].map(|size| sized(size, 0.4)), [ToggleControls, ToggleControls, Back]);
    }

    #[test]
    fn open_controls_and_zoom_change_what_taps_do() {
        let (o, tap) = (ReaderOptions::default(), ReaderInput::Tap { x: 0.9, y: 0.5 });
        assert_eq!(o.input_action(tap, ReaderState { shows_controls: true, ..state(LTR) }), Some(ToggleControls));
        assert_eq!(o.input_action(tap, ReaderState { shows_controls: true, is_automatic: true, ..state(LTR) }), Some(ToggleAutomaticReading));
        assert!(!o.should_wait_for_double_tap(0.9, 0.5, state(LTR)), "turning pages has no delay");
        assert!(o.should_wait_for_double_tap(0.5, 0.5, state(LTR)));
        assert!(o.should_wait_for_double_tap(0.9, 0.5, ReaderState { shows_controls: true, ..state(LTR) }));
        let none = ReaderOptions { double_tap: Nothing, ..o };
        assert!(!none.should_wait_for_double_tap(0.5, 0.5, state(LTR)));
        let zoomed = ReaderState { is_zoomed: true, ..state(LTR) };
        assert!(none.should_wait_for_double_tap(0.9, 0.5, zoomed), "zooming out works anywhere");
        let kept = ReaderOptions { keeps_zoom: true, ..none.clone() };
        assert_eq!([0.9, 0.5].map(|x| kept.should_wait_for_double_tap(x, 0.5, zoomed)), [false, true], "with kept zoom turning pages has no delay");
        assert_eq!((none.input_action(ReaderInput::DoubleTap, zoomed), none.input_action(ReaderInput::DoubleTap, state(LTR))), (Some(Zoom), Some(Nothing)));
    }
    #[test]
    fn taps_on_just_hidden_buttons_show_the_controls() {
        let o = ReaderOptions::default();
        let tap = |y, seconds| o.input_action(ReaderInput::Tap { x: 0.9, y }, ReaderState { seconds_since_controls_hid: seconds, ..state(LTR) });
        assert_eq!([0.05, 0.5, 0.9].map(|y| tap(y, 0.7)), [Some(ToggleControls), Some(Forward), Some(ToggleControls)]);
        assert_eq!(tap(0.9, 0.9), Some(Forward));
    }

    #[test]
    fn keys_follow_the_mode_and_settings() {
        let o = ReaderOptions::default();
        let press = |o: &ReaderOptions, key, now| o.input_action(ReaderInput::Key { key, is_repeat: false }, now);
        assert_eq!([LTR, RTL, ReaderMode::LongStrip].map(|m| press(&o, ReaderKey::Left, state(m)).unwrap()), [Back, Forward, Back]);
        assert_eq!([ReaderKey::Down, ReaderKey::Next].map(|k| press(&o, k, state(RTL))), [Some(Forward), Some(NextChapter)]);
        assert_eq!(o.input_action(ReaderInput::Key { key: ReaderKey::VolumeDown, is_repeat: true }, state(LTR)), Some(Nothing), "a held key turns one page and doesn't change the volume");
        assert_eq!(press(&o, ReaderKey::VolumeDown, ReaderState { shows_controls: true, ..state(LTR) }), None);
        let reversed = ReaderOptions { volume_keys: VolumeKeys::Reversed, ..o.clone() };
        assert_eq!(press(&reversed, ReaderKey::VolumeDown, state(RTL)), Some(Back));
        assert_eq!(press(&ReaderOptions { volume_keys: VolumeKeys::Off, ..o }, ReaderKey::VolumeUp, state(LTR)), None);
    }

    #[test]
    fn custom_tap_zones_are_saved_and_mirrored() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let mut zones = core.tap_zone_grid(false).unwrap().zones;
        zones[2] = NextChapter;
        core.set_tap_zone_grid(false, Some(zones.clone())).unwrap();
        assert!(core.set_tap_zone_grid(false, Some(vec![Forward; 9])).is_err(), "one zone has to show the controls");
        assert!(core.set_tap_zone_grid(true, Some(vec![ToggleControls; 4])).is_err());
        core.update_reader_options(|all| all.page_tap_zones = TapZones::Custom).unwrap();
        let o = core.reader_options(ReaderScope::All).unwrap();
        let tap = |mode, x, y| o.input_action(ReaderInput::Tap { x, y }, state(mode)).unwrap();
        assert_eq!((tap(LTR, 0.9, 0.1), tap(LTR, 0.9, 0.5), tap(LTR, 0.5, 0.5)), (NextChapter, Forward, ToggleControls));
        assert_eq!((tap(RTL, 0.1, 0.1), tap(RTL, 0.9, 0.5)), (NextChapter, Back), "mirrored like all other zones");
        core.set_tap_zone_grid(false, None).unwrap();
        assert_eq!(core.tap_zone_grid(false).unwrap().zones, DEFAULT_PAGE_ZONES);
    }

    #[test]
    fn the_old_double_tap_switch_is_still_read() {
        let fixture = Fixture::new();
        let core = fixture.open();
        for (old, new) in [("true", Zoom), ("false", Nothing), ("\"menu\"", Menu)] {
            core.store.set_setting(OLD_READER_KEY, Some(&format!(r#"{{ "all": {{ "doubleTapZooms": {old} }} }}"#))).unwrap();
            core.migrate_settings().unwrap();
            assert_eq!(core.reader_options(ReaderScope::All).unwrap().double_tap, new);
        }
    }
}
