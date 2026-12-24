//! Pages that shouldn't come up again, such as the same advertisement at the end of every chapter.

use serde::{Deserialize, Serialize};

use crate::store::now;
use crate::{Result, Vendetta};

/// A page is made this small, in grey, before it's compared.
const WIDE: usize = 17;
const HIGH: usize = 16;
/// Of 256. The same picture that was saved again differs by a few.
const CLOSE: u32 = 14;

/// What a picture looks like, roughly. Two that are saved differently still have nearly the same one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct PageLook {
    pub bits: Vec<u8>,
    /// Width divided by height.
    pub aspect: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct HiddenPage {
    pub look: PageLook,
    /// A small JPEG, to recognise it by.
    #[serde(with = "packed")]
    pub picture: Vec<u8>,
}

/// Pictures in a backup.
mod packed {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        STANDARD.decode(String::deserialize(from)?).map_err(D::Error::custom)
    }
}

impl PageLook {
    fn is_like(&self, other: &Self) -> bool {
        let differ: u32 = self.bits.iter().zip(&other.bits).map(|(a, b)| (a ^ b).count_ones()).sum();
        self.bits.len() == other.bits.len() && differ <= CLOSE && (self.aspect / other.aspect - 1.0).abs() < 0.04
    }
}

/// From the picture at 17 by 16 pixels, in grey, row by row. Nothing for one that is nearly empty: those all look the same.
#[uniffi::export]
pub fn page_look(grey: Vec<u8>, aspect: f64) -> Option<PageLook> {
    if grey.len() != WIDE * HIGH || !aspect.is_finite() || aspect <= 0.0 {
        return None;
    }
    let pairs = grey.chunks(WIDE).flat_map(|row| row.windows(2).map(|p| (p[0], p[1])));
    if pairs.clone().filter(|(a, b)| a.abs_diff(*b) > 6).count() < 24 {
        return None;
    }
    // Small differences are noise, and count as none.
    let bits: Vec<bool> = pairs.map(|(a, b)| b > a.saturating_add(2)).collect();
    Some(PageLook { bits: bits.chunks(8).map(|c| c.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect(), aspect })
}

/// Whether one of the hidden pages looks like this. Asked for every page, so it doesn't go to the database.
#[uniffi::export]
pub fn is_hidden_page(look: PageLook, hidden: Vec<PageLook>) -> bool {
    hidden.iter().any(|h| h.is_like(&look))
}

#[uniffi::export]
impl Vendetta {
    /// The last one first.
    pub fn hidden_pages(&self) -> Result<Vec<HiddenPage>> {
        self.store.hidden_pages()
    }
    pub fn hide_page(&self, page: HiddenPage) -> Result<()> {
        if self.hidden_pages()?.iter().any(|h| h.look.is_like(&page.look)) {
            return Ok(());
        }
        self.store.add_hidden_page(&page, now())
    }
    pub fn show_page_again(&self, look: PageLook) -> Result<()> {
        self.store.remove_hidden_page(&look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    fn picture(seed: u32) -> Vec<u8> {
        (0..(WIDE * HIGH) as u32).map(|i| ((i * 7919 + seed * 104_729) % 251) as u8).collect()
    }

    #[test]
    fn the_same_picture_saved_again_is_known() {
        let (a, b) = (page_look(picture(1), 0.7).unwrap(), page_look(picture(40), 0.7).unwrap());
        let noisy: Vec<u8> = picture(1).iter().enumerate().map(|(i, v)| if i % 2 == 0 { v.saturating_add(1) } else { *v }).collect();
        let again = page_look(noisy, 0.705).unwrap();
        assert!(is_hidden_page(again.clone(), vec![b.clone(), a.clone()]));
        assert!(!is_hidden_page(again.clone(), vec![b]));
        assert!(!is_hidden_page(PageLook { aspect: 1.4, ..again }, vec![a]));
        assert_eq!(page_look(vec![255; WIDE * HIGH], 0.7), None, "white pages");
        assert_eq!(page_look(vec![1, 2], 0.7), None);
    }

    #[test]
    fn hidden_pages_are_kept() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let page = |seed| HiddenPage { look: page_look(picture(seed), 0.7).unwrap(), picture: vec![1, 2, 3] };
        for seed in [1, 40, 1] {
            core.hide_page(page(seed)).unwrap();
        }
        assert_eq!(core.hidden_pages().unwrap().len(), 2);
        let tables = core.store.tables().unwrap();
        core.show_page_again(page(1).look).unwrap();
        assert_eq!(core.hidden_pages().unwrap(), [page(40)]);
        core.store.merge(&tables, |_| true).unwrap();
        assert_eq!(core.hidden_pages().unwrap().len(), 2);
    }
}
