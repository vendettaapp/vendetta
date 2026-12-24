//! Which buttons stand at the bottom of the reader. What isn't one of them is in the menu at the top.

use serde::{Deserialize, Serialize};

use crate::settings::form::stored;
use crate::settings::options::choices;
use crate::t;
use crate::{CoreError, FormValue, ReaderMode, ReaderRotation, Result, Vendetta};

/// More don't fit next to each other on a small phone.
const MOST: usize = 5;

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
        Comments = t::reader_button::COMMENTS,
        Share = t::reader_button::SHARE,
    }
}

pub(crate) const USUAL: &[ReaderButton] = &[ReaderButton::Chapters, ReaderButton::Pages, ReaderButton::Automatic, ReaderButton::Settings];

#[uniffi::export]
impl ReaderButton {
    /// One of Apple's own.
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
            Self::Comments => "bubble",
            Self::Share => "square.and.arrow.up",
        }
        .to_owned()
    }
}

#[uniffi::export]
impl Vendetta {
    /// The ones at the bottom, in order.
    pub fn reader_buttons(&self) -> Result<Vec<ReaderButton>> {
        Ok(self.reader_options(None)?.buttons)
    }
    /// Nothing goes back to the usual ones.
    pub fn set_reader_buttons(&self, shown: Option<Vec<ReaderButton>>) -> Result<()> {
        let shown = shown.unwrap_or_else(|| USUAL.to_vec());
        if shown.len() > MOST {
            return Err(CoreError::internal(t::reader_button::no_room(MOST as u64)));
        }
        if shown.iter().enumerate().any(|(index, button)| shown[..index].contains(button)) {
            return Err(CoreError::internal(t::reader_button::EACH_BUTTON_CAN_ONLY_BE_THERE.get()));
        }
        self.change_reading(|all| all.buttons = shown)
    }
    /// For one series, as with the reading mode. What all series use anyway isn't kept as its own.
    pub fn set_reader_rotation(&self, series: String, rotation: ReaderRotation) -> Result<()> {
        let usual = self.reader_options(None)?.rotation == rotation;
        self.change_reader(Some(series), "rotation".to_owned(), if usual { FormValue::Usual } else { FormValue::Text { text: stored(&rotation) } })
    }
    /// The same for the borders in this kind of mode.
    pub fn set_reader_crop(&self, series: String, mode: ReaderMode, on: bool) -> Result<()> {
        let all = self.reader_options(None)?;
        let (id, usual) = if mode.is_strip() { ("cropsStrips", all.crops_strips) } else { ("cropsPages", all.crops_pages) };
        self.change_reader(Some(series), id.to_owned(), if usual == on { FormValue::Usual } else { FormValue::On { on } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn buttons_are_chosen() {
        let fixture = Fixture::new();
        let core = fixture.open();
        assert_eq!(core.reader_buttons().unwrap(), USUAL);
        let mine = vec![ReaderButton::Crop, ReaderButton::Settings];
        core.set_reader_buttons(Some(mine.clone())).unwrap();
        assert_eq!(core.reader_buttons().unwrap(), mine);
        // They count for every series, also for those with settings of their own.
        core.set_reader_rotation("a".into(), ReaderRotation::Landscape).unwrap();
        let options = core.reader_options(Some("a".into())).unwrap();
        assert_eq!((options.buttons, options.rotation), (mine, ReaderRotation::Landscape));
        core.set_reader_crop("b".into(), ReaderMode::Strip, true).unwrap();
        let crops = || core.reader_options(Some("b".into())).unwrap();
        assert_eq!((crops().crops_strips, crops().crops_pages), (true, false));
        core.set_reader_crop("b".into(), ReaderMode::Strip, false).unwrap();
        assert_eq!(crops(), core.reader_options(None).unwrap());
        assert!(core.set_reader_buttons(Some(ReaderButton::ALL.to_vec())).is_err());
        assert!(core.set_reader_buttons(Some(vec![ReaderButton::Crop; 2])).is_err());
        // The menu has everything then.
        core.set_reader_buttons(Some(vec![])).unwrap();
        assert!(core.reader_buttons().unwrap().is_empty());
        core.set_reader_buttons(None).unwrap();
        assert_eq!(core.reader_buttons().unwrap(), USUAL);
    }
}
