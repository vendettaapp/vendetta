//! The buttons in the bottom bar of the reader. Actions without a button are in the menu at the top.

use serde::{Deserialize, Serialize};

use crate::settings::form::stored_name;
use crate::settings::options::choices;
use crate::t;
use crate::{CoreError, FormValue, ReaderMode, ReaderRotation, ReaderScope, Result, Vendetta};

/// No more fit on a small phone.
const MAX_BUTTONS: usize = 5;

choices! {
    ReaderButton {
        #[default] Chapters = t::reader_button::CHAPTERS,
        Pages = t::reader_button::PAGES,
        Automatic = t::reader_button::AUTOMATIC,
        Settings = t::reader_button::SETTINGS,
        Mode = t::reader_button::MODE,
        Rotation = t::reader_button::ROTATION,
        Crop = t::reader_button::CROP,
        Source = t::reader_button::SOURCE,
        Bookmark = t::reader_button::BOOKMARK,
        /// Adds the current page to the favorite pages.
        FavoritePage = t::reader_button::FAVORITE_PAGE,
        Comments = t::reader_button::COMMENTS,
        Share = t::reader_button::SHARE,
        #[serde(rename = "shiftPairs")]
        ShiftPagePairs = t::reader::SHIFT_PAIRS_BY_ONE,
    }
}

pub(crate) const DEFAULT_BUTTONS: &[ReaderButton] = &[ReaderButton::Chapters, ReaderButton::Pages, ReaderButton::Automatic, ReaderButton::Settings];

#[uniffi::export]
impl ReaderButton {
    /// The name of an SF Symbol.
    pub fn symbol(&self) -> String {
        match self {
            Self::Chapters => "list.bullet",
            Self::Pages => "square.grid.3x3",
            Self::Automatic => "play.fill",
            Self::Settings => "slider.horizontal.3",
            Self::Mode => "book",
            Self::Rotation => "rotate.right",
            Self::Crop => "crop",
            Self::Source => "book.pages",
            Self::Bookmark => "bookmark",
            Self::FavoritePage => "heart",
            Self::Comments => "bubble",
            Self::Share => "square.and.arrow.up",
            Self::ShiftPagePairs => "rectangle.righthalf.inset.filled.arrow.right",
        }
        .to_owned()
    }
}

/// The state of the reader that decides which buttons are available.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReaderContext {
    /// Whether a page is visible, and not only a card.
    pub has_pages: bool,
    pub source_count: u32,
    pub release_count: u32,
    pub has_comments: bool,
    pub has_url: bool,
    pub has_pairs: bool,
    pub mode: ReaderMode,
    /// Whether the card between two chapters is visible.
    pub is_at_transition: bool,
}

/// The available buttons. Others stay visible but disabled in the bar, and are left out of the menu.
#[uniffi::export]
pub fn available_reader_buttons(context: &ReaderContext) -> Vec<ReaderButton> {
    ReaderButton::ALL.iter().copied().filter(|button| match button {
        ReaderButton::Pages | ReaderButton::Automatic | ReaderButton::FavoritePage => context.has_pages,
        ReaderButton::Source => context.source_count > 1 || context.release_count > 0,
        ReaderButton::Comments => context.has_comments,
        ReaderButton::Share => context.has_url,
        ReaderButton::ShiftPagePairs => context.has_pairs && !context.mode.is_long_strip() && !context.is_at_transition,
        ReaderButton::Chapters | ReaderButton::Settings | ReaderButton::Mode | ReaderButton::Rotation | ReaderButton::Crop | ReaderButton::Bookmark => true,
    }).collect()
}

#[uniffi::export]
impl Vendetta {
    /// The buttons in the bottom bar, in order.
    pub fn reader_buttons(&self) -> Result<Vec<ReaderButton>> {
        Ok(self.reader_options(ReaderScope::All)?.buttons)
    }
    /// `None` restores the default.
    pub fn set_reader_buttons(&self, shown: Option<Vec<ReaderButton>>) -> Result<()> {
        let shown = shown.unwrap_or_else(|| DEFAULT_BUTTONS.to_vec());
        if shown.len() > MAX_BUTTONS {
            return Err(CoreError::internal(t::reader_button::no_room(MAX_BUTTONS as u64)));
        }
        if shown.iter().enumerate().any(|(index, button)| shown[..index].contains(button)) {
            return Err(CoreError::internal(t::reader_button::EACH_BUTTON_CAN_ONLY_BE_THERE.get()));
        }
        self.update_reader_options(|all| all.buttons = shown)
    }
    /// Sets the rotation for one scope, as with the reading mode.
    pub fn set_reader_rotation(&self, scope: ReaderScope, rotation: ReaderRotation) -> Result<()> {
        self.change_reader(scope, "rotation".to_owned(), FormValue::Text { text: stored_name(&rotation) })
    }
    /// Sets whether borders are cropped, separately for paged and long strip modes.
    pub fn set_reader_crop(&self, scope: ReaderScope, mode: ReaderMode, on: bool) -> Result<()> {
        self.change_reader(scope, if mode.is_long_strip() { "cropsStrips" } else { "cropsPages" }.to_owned(), FormValue::Toggle { is_on: on })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn buttons_know_when_there_is_nothing_to_do() {
        let nothing = ReaderContext { has_pages: false, source_count: 1, release_count: 0, has_comments: false, has_url: false, has_pairs: true, mode: ReaderMode::LongStrip, is_at_transition: false };
        assert_eq!(available_reader_buttons(&nothing), [ReaderButton::Chapters, ReaderButton::Settings, ReaderButton::Mode, ReaderButton::Rotation, ReaderButton::Crop, ReaderButton::Bookmark]);
        let all = ReaderContext { has_pages: true, release_count: 2, has_comments: true, has_url: true, mode: ReaderMode::LeftToRight, ..nothing };
        assert_eq!(available_reader_buttons(&all), ReaderButton::ALL);
        assert!(!available_reader_buttons(&ReaderContext { is_at_transition: true, ..all }).contains(&ReaderButton::ShiftPagePairs));
    }
    #[test]
    fn buttons_are_chosen() {
        let fixture = Fixture::new();
        let core = fixture.open();
        assert_eq!(core.reader_buttons().unwrap(), DEFAULT_BUTTONS);
        let mine = vec![ReaderButton::Crop, ReaderButton::Settings];
        core.set_reader_buttons(Some(mine.clone())).unwrap();
        assert_eq!(core.reader_buttons().unwrap(), mine);
        // The buttons are the same for every series, including those with overrides.
        let one = |id: &str| ReaderScope::Series { tracker: "test".into(), id: id.into() };
        core.set_reader_rotation(one("a"), ReaderRotation::Landscape).unwrap();
        let options = core.reader_options(one("a")).unwrap();
        assert_eq!((options.buttons, options.rotation), (mine, ReaderRotation::Landscape));
        core.set_reader_crop(one("b"), ReaderMode::LongStrip, true).unwrap();
        let crops = || core.reader_options(one("b")).unwrap();
        assert_eq!((crops().crops_long_strips, crops().crops_pages), (true, false));
        core.set_reader_crop(one("b"), ReaderMode::LongStrip, false).unwrap();
        assert_eq!(crops(), core.reader_options(ReaderScope::All).unwrap());
        assert!(core.set_reader_buttons(Some(ReaderButton::ALL.to_vec())).is_err());
        assert!(core.set_reader_buttons(Some(vec![ReaderButton::Crop; 2])).is_err());
        // Without buttons, the menu has all actions.
        core.set_reader_buttons(Some(vec![])).unwrap();
        assert!(core.reader_buttons().unwrap().is_empty());
        core.set_reader_buttons(None).unwrap();
        assert_eq!(core.reader_buttons().unwrap(), DEFAULT_BUTTONS);
    }
}
