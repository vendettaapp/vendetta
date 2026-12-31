//! Pages and parts of pages that are hidden everywhere, such as the same advertisement at the end of every chapter.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::grayscale::Gray;
use crate::library::undo::Undo;
use crate::{Result, Vendetta};

/// Pages are scaled down to this size in grayscale before they are compared.
const HASH_WIDTH: usize = 17;
const HASH_HEIGHT: usize = 16;
/// The maximum number of different bits, out of 256. An image that was compressed again differs in a few of them.
const MAX_HASH_DISTANCE: u32 = 14;

/// A perceptual hash. Copies of an image with different compression have nearly the same hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ImageHash {
    pub bits: Vec<u8>,
    /// Width divided by height.
    #[serde(rename = "aspect")]
    pub aspect_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct HiddenPage {
    #[serde(rename = "look")]
    pub hash: ImageHash,
    /// A small JPEG to show in the list of hidden pages.
    #[serde(with = "base64_images")]
    #[serde(rename = "picture")]
    pub thumbnail: Vec<u8>,
    /// The pattern to search for on pages. Empty for pages that were hidden by versions without patterns.
    #[serde(with = "base64_images", default)]
    #[serde(rename = "piece")]
    pub pattern: Vec<u8>,
}

/// Serializes images as base64 in a backup.
mod base64_images {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        STANDARD.decode(String::deserialize(from)?).map_err(D::Error::custom)
    }
}

impl ImageHash {
    pub(super) fn is_similar_to(&self, other: &Self) -> bool {
        let distance: u32 = self.bits.iter().zip(&other.bits).map(|(a, b)| (a ^ b).count_ones()).sum();
        self.bits.len() == other.bits.len() && distance <= MAX_HASH_DISTANCE && (self.aspect_ratio / other.aspect_ratio - 1.0).abs() < 0.04
    }
}

impl ImageHash {
    pub(super) fn from_gray(image: &Gray, aspect_ratio: f64) -> Self {
        let pixels = image.resized(HASH_WIDTH, HASH_HEIGHT).pixels;
        // Small differences are noise.
        let bits: Vec<bool> = pixels.chunks(HASH_WIDTH).flat_map(|row| row.windows(2).map(|p| p[1] > p[0].saturating_add(2))).collect();
        Self { bits: bits.chunks(8).map(|c| c.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect(), aspect_ratio }
    }
    /// The hash of a whole page. None for a nearly empty one, as those all have the same hash.
    pub(super) fn from_page(page: &Gray, aspect_ratio: f64) -> Option<Self> {
        let pixels = page.resized(HASH_WIDTH, HASH_HEIGHT).pixels;
        let edge_count = pixels.chunks(HASH_WIDTH).flat_map(|row| row.windows(2)).filter(|p| p[0].abs_diff(p[1]) > 6).count();
        (edge_count >= 24).then(|| Self::from_gray(page, aspect_ratio))
    }
}

#[uniffi::export]
impl Vendetta {
    /// All hidden pages, the last added first.
    pub fn hidden_pages(&self) -> Result<Vec<HiddenPage>> {
        self.store.hidden_pages()
    }
    /// Shows pages or parts of them again in all chapters. Returns `None` if none of them were hidden.
    pub fn unhide_pages(&self, hashes: Vec<ImageHash>) -> Result<Option<Arc<Undo>>> {
        let removed = self.store.remove_hidden_pages(&hashes)?;
        Ok((!removed.is_empty()).then(|| Undo::for_unhidden_pages(removed)))
    }
}

