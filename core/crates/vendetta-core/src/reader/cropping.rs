//! Crops a part of the pages. It may span several pages, because sources often split a long strip in the middle of a drawing.

use crate::reader::page_edges::PixelRect;
use crate::reader::rebuilt_pages::PagePiece;

/// Larger images don't fit into the memory of many phones or can't be opened by other apps.
const MAX_CROP_PIXELS: f64 = 24_000_000.0;
const MAX_CROP_SIDE: f64 = 30_000.0;

/// The size of a page in pixels.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct CropPage {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Pages next to or below each other, all scaled to the width or height of the largest one.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CropSheet {
    pub width: f64,
    pub height: f64,
    pub page_rects: Vec<CropRect>,
}

/// A part of a page. `source_rect` is in pixels of the page, `target_rect` in those of the cropped image.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CropPiece {
    pub page: u32,
    pub source_rect: PixelRect,
    pub target_rect: PixelRect,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CropPlan {
    pub width: u32,
    pub height: u32,
    pub pieces: Vec<CropPiece>,
}

/// Lays out pages from top to bottom if `is_stacked`, otherwise from left to right.
#[uniffi::export]
pub fn lay_out_pages(pages: Vec<CropPage>, is_stacked: bool) -> CropSheet {
    let shared_size = pages.iter().map(|p| if is_stacked { p.width } else { p.height }).max().unwrap_or(0).max(1).into();
    let mut end = 0.0;
    let mut page_rects = vec![];
    for page in pages {
        let (width, height) = (f64::from(page.width.max(1)), f64::from(page.height.max(1)));
        let (x, y) = if is_stacked { (0.0, end) } else { (end, 0.0) };
        let rect = if is_stacked { CropRect { x, y, width: shared_size, height: height * shared_size / width } } else { CropRect { x, y, width: width * shared_size / height, height: shared_size } };
        end += if is_stacked { rect.height } else { rect.width };
        page_rects.push(rect);
    }
    if is_stacked { CropSheet { width: shared_size, height: end, page_rects } } else { CropSheet { width: end, height: shared_size, page_rects } }
}

/// Plans how to draw `area` of the sheet of `pages`. The resolution is that of the page with the highest one.
#[uniffi::export]
pub fn plan_crop(pages: Vec<CropPage>, is_stacked: bool, area: CropRect) -> CropPlan {
    let sheet = lay_out_pages(pages.clone(), is_stacked);
    let (left, top) = (area.x.max(0.0), area.y.max(0.0));
    let (right, bottom) = ((area.x + area.width).min(sheet.width), (area.y + area.height).min(sheet.height));
    let visible_pages: Vec<_> = sheet.page_rects.iter().zip(&pages).enumerate()
        .filter(|(_, (p, _))| p.x < right && p.x + p.width > left && p.y < bottom && p.y + p.height > top)
        .collect();
    let (width, height) = ((right - left).max(1.0), (bottom - top).max(1.0));
    let max_scale = visible_pages.iter().map(|(_, (rect, page))| f64::from(page.width) / rect.width).fold(0.0, f64::max);
    let scale = max_scale.min((MAX_CROP_PIXELS / (width * height)).sqrt()).min(MAX_CROP_SIDE / width.max(height));
    // The edges are rounded and not the sizes, so that there is no empty line between two pages.
    let to_pixels = |value: f64, start: f64| ((value - start) * scale).round().max(0.0) as u32;
    let pieces = visible_pages.into_iter().filter_map(|(index, (rect, page))| {
        let page_scale = f64::from(page.width) / rect.width;
        let (x0, y0, x1, y1) = (left.max(rect.x), top.max(rect.y), right.min(rect.x + rect.width), bottom.min(rect.y + rect.height));
        let source_rect = rect_from_edges(((x0 - rect.x) * page_scale).round() as u32, ((y0 - rect.y) * page_scale).round() as u32, (((x1 - rect.x) * page_scale).round() as u32).min(page.width), (((y1 - rect.y) * page_scale).round() as u32).min(page.height))?;
        let target_rect = rect_from_edges(to_pixels(x0, left), to_pixels(y0, top), to_pixels(x1, left), to_pixels(y1, top))?;
        Some(CropPiece { page: index as u32, source_rect, target_rect })
    }).collect();
    CropPlan { width: to_pixels(right, left).max(1), height: to_pixels(bottom, top).max(1), pieces }
}

/// Plans how to draw the pieces of a page below each other, in the width of the widest one. `sizes` are those of their images.
#[uniffi::export]
pub fn plan_joined_page(pieces: Vec<PagePiece>, sizes: Vec<CropPage>) -> CropPlan {
    let width = sizes.iter().map(|size| size.width).max().unwrap_or(0).max(1);
    let heights: Vec<f64> = pieces.iter().zip(&sizes).map(|(piece, size)| f64::from(piece.rows.end.saturating_sub(piece.rows.start)) * f64::from(width) / f64::from(size.width.max(1))).collect();
    let height = heights.iter().sum::<f64>().max(1.0);
    let scale = (MAX_CROP_PIXELS / (f64::from(width) * height)).sqrt().min(MAX_CROP_SIDE / height).min(1.0);
    let target_width = ((f64::from(width) * scale).round() as u32).max(1);
    let mut end = 0.0;
    let drawn = pieces.iter().zip(&sizes).zip(heights).enumerate().filter_map(|(index, ((piece, size), height))| {
        let top = (end * scale).round() as u32;
        end += height;
        let source_rect = rect_from_edges(0, piece.rows.start.min(size.height), size.width, piece.rows.end.min(size.height))?;
        Some(CropPiece { page: index as u32, source_rect, target_rect: rect_from_edges(0, top, target_width, (end * scale).round() as u32)? })
    });
    let pieces = drawn.collect();
    CropPlan { width: target_width, height: ((height * scale).round() as u32).max(1), pieces }
}

fn rect_from_edges(left: u32, top: u32, right: u32, bottom: u32) -> Option<PixelRect> {
    (right > left && bottom > top).then(|| PixelRect { x: left, y: top, width: right - left, height: bottom - top })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn page(width: u32, height: u32) -> CropPage { CropPage { width, height } }
    const fn area(x: f64, y: f64, width: f64, height: f64) -> CropRect { CropRect { x, y, width, height } }
    const fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect { PixelRect { x, y, width, height } }

    #[test]
    fn pieces_of_a_page_are_joined_in_one_width() {
        let size = |width, height| CropPage { width, height };
        let plan = plan_joined_page(vec![PagePiece::new(3, 900, 1000), PagePiece::new(4, 0, 300)], vec![size(400, 1000), size(800, 2000)]);
        let rects: Vec<_> = plan.pieces.iter().map(|p| (p.page, p.source_rect.y, p.source_rect.height, p.target_rect.y, p.target_rect.height, p.target_rect.width)).collect();
        assert_eq!((plan.width, plan.height, rects), (800, 500, vec![(0, 900, 100, 0, 200, 800), (1, 0, 300, 200, 300, 800)]));
        let large = plan_joined_page(vec![PagePiece::new(0, 0, 20_000); 2], vec![size(2000, 20_000); 2]);
        assert!(large.width * large.height <= 24_100_000, "it has to fit into the memory");
    }
    #[test]
    fn crops_span_several_pages() {
        // The second page has half the resolution and is scaled to the same width.
        let pages = vec![page(800, 1000), page(400, 500), page(800, 1000)];
        assert_eq!(lay_out_pages(pages.clone(), true), CropSheet { width: 800.0, height: 3000.0, page_rects: vec![area(0.0, 0.0, 800.0, 1000.0), area(0.0, 1000.0, 800.0, 1000.0), area(0.0, 2000.0, 800.0, 1000.0)] });
        let plan = plan_crop(pages.clone(), true, area(100.0, 900.0, 600.0, 300.0));
        assert_eq!((plan.width, plan.height), (600, 300));
        assert_eq!(plan.pieces, [CropPiece { page: 0, source_rect: rect(100, 900, 600, 100), target_rect: rect(0, 0, 600, 100) }, CropPiece { page: 1, source_rect: rect(50, 0, 300, 100), target_rect: rect(0, 100, 600, 200) }]);
        let small = plan_crop(pages, true, area(0.0, 1000.0, 800.0, 1000.0));
        assert_eq!((small.width, small.height, small.pieces.len()), (400, 500, 1), "only the visible page determines the resolution");
    }

    #[test]
    fn two_pages_are_combined_into_one_image() {
        let pages = vec![page(700, 1000), page(1500, 2000)];
        let sheet = lay_out_pages(pages.clone(), false);
        assert_eq!((sheet.width, sheet.height), (2900.0, 2000.0));
        let plan = plan_crop(pages, false, area(0.0, 0.0, sheet.width, sheet.height));
        assert_eq!((plan.width, plan.height), (2900, 2000));
        assert_eq!(plan.pieces[1], CropPiece { page: 1, source_rect: rect(0, 0, 1500, 2000), target_rect: rect(1400, 0, 1500, 2000) });
    }

    #[test]
    fn crops_stay_below_the_size_limits() {
        let plan = plan_crop(vec![page(2000, 60_000)], true, area(-50.0, 0.0, 9000.0, 90_000.0));
        assert!(f64::from(plan.width) * f64::from(plan.height) <= MAX_CROP_PIXELS * 1.01 && plan.height <= 30_000);
        assert_eq!(plan.pieces[0].source_rect, rect(0, 0, 2000, 60_000));
        assert_eq!(plan_crop(vec![], true, area(0.0, 0.0, 1.0, 1.0)).pieces, []);
    }
}
