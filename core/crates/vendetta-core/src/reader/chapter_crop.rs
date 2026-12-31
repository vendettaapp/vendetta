//! Crops the pages of a chapter alike, so that they don't jump, or all pages like one that the user cropped by hand.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::reader::cropping::CropRect;
use crate::reader::page_edges::{GrayscaleImage, PixelRect, find_crop_rect};
use crate::settings::options::CropStrength;
use crate::settings::reader::ReaderOptions;

/// Pages with a smaller border count as pages without one.
const MIN_MARGIN: u32 = 5;
/// Less than this isn't left of a page, whatever the margins are.
const MIN_REMAINDER: u32 = 200;

/// The border of a page that is cut off, in thousandths of its size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct CropMargins {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl CropMargins {
    /// The margins around the part of a page that stays. The page is `width` by `height`.
    pub(crate) fn around(area: CropRect, width: f64, height: f64) -> Self {
        let share = |distance: f64, length: f64| (distance / length.max(1.0) * 1000.0).floor().clamp(0.0, 1000.0) as u32;
        Self { left: share(area.x, width), top: share(area.y, height), right: share(width - area.x - area.width, width), bottom: share(height - area.y - area.height, height) }
    }
    /// For a page with two pages in one image, whose left and right border belong to one of them each.
    pub(crate) fn for_double_page(self) -> Self {
        Self { left: self.left / 2, right: self.right / 2, ..self }
    }
    /// The part that stays of a page of this size in pixels.
    pub(crate) fn rect(self, width: u32, height: u32) -> PixelRect {
        let range = |start: u32, end: u32, length: u32| {
            if start.saturating_add(end) > 1000 - MIN_REMAINDER {
                return (0, length);
            }
            let pixels = |margin: u32| (u64::from(length) * u64::from(margin) / 1000) as u32;
            (pixels(start), length - pixels(start) - pixels(end))
        };
        let ((x, width), (y, height)) = (range(self.left, self.right, width), range(self.top, self.bottom, height));
        PixelRect { x, y, width, height }
    }
    /// The smaller one of each margin, which cuts off nothing that one of the two keeps.
    fn min(self, other: Self) -> Self {
        Self { left: self.left.min(other.left), top: self.top.min(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) }
    }
}

struct MeasuredPage {
    margins: CropMargins,
    is_wide: bool,
}

#[derive(Default)]
struct State {
    pages: BTreeMap<u32, MeasuredPage>,
    /// The results by page and the page next to it. They stay as they are, because a page must not change while it is visible.
    results: BTreeMap<(u32, Option<u32>), CropMargins>,
}

/// The borders of the pages of a chapter. Pages are measured as they are downloaded, at any time and from any thread.
#[derive(uniffi::Object)]
pub struct ChapterCrop {
    strength: CropStrength,
    state: Mutex<State>,
}

#[uniffi::export]
impl ChapterCrop {
    #[uniffi::constructor]
    pub fn new(strength: CropStrength) -> Self {
        Self { strength, state: Mutex::default() }
    }
    pub fn is_measured(&self, page: u32) -> bool {
        self.state().pages.contains_key(&page)
    }
    pub fn measure(&self, page: u32, copy: GrayscaleImage) {
        let (width, height) = (copy.original_width, copy.original_height);
        let area = find_crop_rect(&copy, self.strength).map(|r| CropRect { x: r.x.into(), y: r.y.into(), width: r.width.into(), height: r.height.into() });
        let margins = area.map_or_else(CropMargins::default, |area| CropMargins::around(area, width.into(), height.into()));
        self.state().pages.insert(page, MeasuredPage { margins, is_wide: width > height });
    }
    /// The margins to cut off a page. It is cropped like the other pages, or less where it has something in their border. `neighbor` is the page
    /// next to it on the screen, which gets the same upper and lower edge.
    pub fn margins(&self, page: u32, neighbor: Option<u32>) -> CropMargins {
        let mut state = self.state();
        if let Some(result) = state.results.get(&(page, neighbor)) {
            return *result;
        }
        let Some(measured) = state.pages.get(&page) else { return CropMargins::default() };
        if measured.is_wide {
            let margins = measured.margins;
            state.results.insert((page, neighbor), margins);
            return margins;
        }
        let common = common_margins(&state.pages);
        let own = |margins: CropMargins| margins.min(common.unwrap_or(margins));
        let mut result = own(measured.margins);
        if let Some((id, next)) = neighbor.and_then(|n| Some((n, state.pages.get(&n)?))).filter(|(_, next)| !next.is_wide) {
            let mut other = own(next.margins);
            (result.top, result.bottom) = (result.top.min(other.top), result.bottom.min(other.bottom));
            (other.top, other.bottom) = (result.top, result.bottom);
            // At the same time, as more pages can be measured before the other one asks.
            state.results.entry((id, Some(page))).or_insert(other);
        }
        state.results.insert((page, neighbor), result);
        result
    }
}

#[uniffi::export]
impl ReaderOptions {
    /// The part of a page that stays, for the user to change it: the last crop by hand, or what an automatic crop would leave.
    pub fn crop_to_adjust(&self, copy: GrayscaleImage) -> CropRect {
        let (width, height) = (copy.original_width, copy.original_height);
        let area = self.custom_crop.map(|margins| margins.rect(width, height)).or_else(|| find_crop_rect(&copy, CropStrength::Medium));
        let area = area.unwrap_or(PixelRect { x: 0, y: 0, width, height });
        CropRect { x: area.x.into(), y: area.y.into(), width: area.width.into(), height: area.height.into() }
    }
}

impl ChapterCrop {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The margins that most pages have at least. None if no page has a border.
fn common_margins(pages: &BTreeMap<u32, MeasuredPage>) -> Option<CropMargins> {
    // The first page usually is a cover, which has other borders.
    let has_others = pages.keys().any(|page| *page > 0);
    let is_typical = |(page, measured): &(&u32, &MeasuredPage)| !measured.is_wide && (**page > 0 || !has_others) && measured.margins != CropMargins::default();
    let side = |margin: fn(&CropMargins) -> u32| {
        // In a printed book, left and right pages have their wide margin on different sides.
        let of_every_second = |first: u32| {
            let mut margins: Vec<_> = pages.iter().filter(is_typical).filter(|(page, _)| *page % 2 == first).map(|(_, m)| margin(&m.margins)).filter(|m| *m >= MIN_MARGIN).collect();
            margins.sort_unstable();
            margins.get(margins.len() / 4).copied()
        };
        [of_every_second(0), of_every_second(1)].into_iter().flatten().min().unwrap_or(0)
    };
    pages.iter().any(|page| is_typical(&page)).then(|| CropMargins { left: side(|m| m.left), top: side(|m| m.top), right: side(|m| m.right), bottom: side(|m| m.bottom) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white page of 200 by 300 with a drawing that leaves these margins, in thousandths.
    fn page(left: usize, top: usize, right: usize, bottom: usize) -> GrayscaleImage {
        let is_drawn = |x: usize, y: usize| x >= left / 5 && x < 200 - right / 5 && y >= top * 3 / 10 && y < 300 - bottom * 3 / 10;
        let pixels = (0..200 * 300).map(|i| if is_drawn(i % 200, i / 200) && (i % 200 + i / 200) % 3 == 0 { 0 } else { 255 }).collect();
        GrayscaleImage { pixels, width: 200, original_width: 1000, original_height: 1500 }
    }
    fn close(margins: CropMargins, expected: [u32; 4]) -> bool {
        [margins.left, margins.top, margins.right, margins.bottom].iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 10)
    }

    #[test]
    fn pages_of_a_chapter_are_cropped_alike() {
        let crop = ChapterCrop::new(CropStrength::Medium);
        // A cover without a border, usual pages, one with a small panel only, and one whose drawing goes over the right edge.
        let pages = [page(0, 0, 0, 0), page(100, 60, 100, 80), page(110, 60, 100, 80), page(100, 60, 100, 80), page(300, 400, 300, 300), page(100, 60, 0, 80)];
        for (i, copy) in (0..).zip(pages) {
            crop.measure(i, copy);
        }
        assert!(crop.is_measured(5) && !crop.is_measured(6));
        assert_eq!(crop.margins(0, None), CropMargins::default());
        for i in 1..=4 {
            assert!(close(crop.margins(i, None), [100, 60, 100, 80]), "{i}: {:?}", crop.margins(i, None));
        }
        assert!(close(crop.margins(5, None), [100, 60, 0, 80]), "nothing of the drawing is cut off: {:?}", crop.margins(5, None));
        assert_eq!(crop.margins(6, None), CropMargins::default(), "not measured");
    }
    #[test]
    fn cropping_by_hand_starts_at_the_last_crop() {
        let edges = |options: &ReaderOptions, copy| {
            let area = options.crop_to_adjust(copy);
            [area.x, area.y, area.width, area.height].map(|edge| edge as i64)
        };
        let mut options = ReaderOptions::default();
        assert_eq!(edges(&options, page(0, 0, 0, 0)), [0, 0, 1000, 1500], "no border");
        let automatic = edges(&options, page(100, 100, 100, 100));
        assert!(automatic.iter().zip([100, 150, 800, 1200]).all(|(a, b)| a.abs_diff(b) <= 20), "{automatic:?}");
        options.custom_crop = Some(CropMargins { left: 200, top: 100, right: 0, bottom: 0 });
        assert_eq!(edges(&options, page(100, 100, 100, 100)), [200, 150, 800, 1350]);
    }
    #[test]
    fn a_pair_has_the_same_upper_and_lower_edge() {
        let crop = ChapterCrop::new(CropStrength::Medium);
        for i in 1..10 {
            crop.measure(i, page(100, 100, 100, 100));
        }
        crop.measure(6, page(100, 0, 100, 40));
        let (left, right) = (crop.margins(5, Some(6)), crop.margins(6, Some(5)));
        assert_eq!((left.top, left.bottom), (right.top, right.bottom));
        assert!(close(left, [100, 0, 100, 40]) && close(crop.margins(5, None), [100, 100, 100, 100]), "{left:?}");

        // More pages are measured between the two questions.
        let crop = ChapterCrop::new(CropStrength::Medium);
        (1..3).for_each(|i| crop.measure(i, page(100, 100, 100, 100)));
        let left = crop.margins(1, Some(2));
        (3..12).for_each(|i| crop.measure(i, page(100, 40, 100, 40)));
        let right = crop.margins(2, Some(1));
        assert_eq!((left.top, left.bottom), (right.top, right.bottom));
    }
    #[test]
    fn a_visible_page_keeps_its_crop() {
        let crop = ChapterCrop::new(CropStrength::Medium);
        crop.measure(1, page(200, 200, 200, 200));
        let before = crop.margins(1, None);
        for i in 2..8 {
            crop.measure(i, page(50, 50, 50, 50));
        }
        assert_eq!(crop.margins(1, None), before);
        crop.measure(9, page(200, 200, 200, 200));
        assert!(close(crop.margins(9, None), [50, 50, 50, 50]));
    }
    #[test]
    fn margins_become_pixels() {
        let margins = CropMargins::around(CropRect { x: 100.0, y: 150.0, width: 700.0, height: 1200.0 }, 1000.0, 1500.0);
        assert_eq!(margins, CropMargins { left: 100, top: 100, right: 200, bottom: 100 });
        assert_eq!(margins.rect(500, 600), PixelRect { x: 50, y: 60, width: 350, height: 480 });
        assert_eq!(margins.for_double_page().rect(2000, 600), PixelRect { x: 100, y: 60, width: 1700, height: 480 });
        assert_eq!(CropMargins { left: 600, right: 600, ..margins }.rect(500, 600).width, 500, "margins from a backup that leave nothing");
        assert_eq!(CropMargins { left: u32::MAX, right: 1, top: 1, bottom: u32::MAX }.rect(500, 600), PixelRect { x: 0, y: 0, width: 500, height: 600 });
    }
}
