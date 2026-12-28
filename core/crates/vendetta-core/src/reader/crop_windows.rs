//! Chooses the part of a long page that is saved, cropped or searched, where the whole page would be too much.

use crate::reader::cropping::{CropRect, CropSheet};
use crate::reader::page_edges::RowRange;
use crate::reader::rub_gesture::EraseArea;

/// Pages with a higher height ratio are parts of a long strip, of which only the visible part is saved.
const LONG_PAGE_RATIO: f64 = 2.5;
pub(crate) fn is_long_page(height_ratio: f64) -> bool {
    height_ratio > LONG_PAGE_RATIO
}

/// What a part of a page is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PageCropPurpose {
    Cover,
    /// Saving or sharing it, or recognizing its text.
    Saving,
}

/// The rows of an image to use. For a long page only those around `center_y`, a fraction of its height.
#[uniffi::export]
pub fn page_crop_rows(width: u32, height: u32, center_y: f64, purpose: PageCropPurpose) -> RowRange {
    let (across, down) = (f64::from(width.max(1)), f64::from(height));
    let size = match purpose {
        PageCropPurpose::Cover if down > across * 2.0 => across * 1.5,
        PageCropPurpose::Saving if is_long_page(down / across) => across * 2.25,
        PageCropPurpose::Cover | PageCropPurpose::Saving => down,
    };
    let start = centered_start(center_y, size, down) as u32;
    RowRange { start, end: (start + size as u32).min(height) }
}

/// The start of a range of `size` that is centered around the fraction `middle` as far as the bounds of `total` allow.
fn centered_start(middle: f64, size: f64, total: f64) -> f64 {
    (total * middle - size / 2.0).clamp(0.0, (total - size).max(0.0))
}

/// The initial selection for cropping: about one screen of `page` in a long strip, otherwise the whole sheet.
#[uniffi::export]
pub fn initial_crop(sheet: &CropSheet, page: u32, center_y: f64, is_stacked: bool) -> CropRect {
    match sheet.page_rects.get(page as usize).filter(|_| is_stacked) {
        Some(rect) => {
            let height = rect.height.min(rect.width * 1.3);
            CropRect { y: rect.y + centered_start(center_y, height, rect.height), height, ..*rect }
        }
        None => CropRect { x: 0.0, y: 0.0, width: sheet.width, height: sheet.height },
    }
}

/// The area to erase when the user didn't mark one: the visible part of a long page, or none, which means the whole page.
#[uniffi::export]
pub fn default_erase_area(height_ratio: Option<f64>, center_y: f64) -> Option<EraseArea> {
    height_ratio.filter(|s| *s > 2.2).map(|_| EraseArea { left: 0.3, top: center_y, right: 0.7, bottom: center_y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_pages_are_reduced_to_the_visible_part() {
        let rows = |height, middle, wanted| { let r = page_crop_rows(1000, height, middle, wanted); (r.start, r.end) };
        assert_eq!([PageCropPurpose::Cover, PageCropPurpose::Saving].map(|w| rows(1500, 0.9, w)), [(0, 1500); 2]);
        assert_eq!([PageCropPurpose::Cover, PageCropPurpose::Saving].map(|w| rows(2400, 0.5, w)), [(450, 1950), (0, 2400)]);
        assert_eq!([0.0, 0.5, 1.0].map(|middle| rows(10_000, middle, PageCropPurpose::Saving)), [(0, 2250), (3875, 6125), (7750, 10_000)]);
        assert_eq!([0.0, 1.0].map(|middle| rows(10_000, middle, PageCropPurpose::Cover)), [(0, 1500), (8500, 10_000)]);
        assert!(page_crop_rows(0, 0, 0.5, PageCropPurpose::Cover).end == 0, "an empty image has no rows");
        assert_eq!((default_erase_area(Some(1.5), 0.4), default_erase_area(None, 0.4), default_erase_area(Some(3.0), 0.4).map(|a| a.top)), (None, None, Some(0.4)));
    }
    #[test]
    fn cropping_starts_with_the_visible_part() {
        let rect = |y, height| CropRect { x: 0.0, y, width: 800.0, height };
        let sheet = CropSheet { width: 800.0, height: 5000.0, page_rects: vec![rect(0.0, 1000.0), rect(1000.0, 4000.0)] };
        assert_eq!([0.0, 0.5, 1.0].map(|middle| initial_crop(&sheet, 1, middle, true)), [rect(1000.0, 1040.0), rect(2480.0, 1040.0), rect(3960.0, 1040.0)]);
        assert_eq!(initial_crop(&sheet, 0, 0.5, true), rect(0.0, 1000.0));
        assert_eq!((initial_crop(&sheet, 1, 0.5, false), initial_crop(&sheet, 7, 0.5, true)), (rect(0.0, 5000.0), rect(0.0, 5000.0)));
    }
}
