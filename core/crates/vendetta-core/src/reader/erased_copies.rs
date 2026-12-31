//! Where the parts of an `ErasedPage` are in an image of the page, and the names of the copies without hidden parts.

use crate::reader::erasing::ErasedPage;
use crate::reader::page_edges::{PixelRect, RowRange};
use crate::trackers::install::sha256;

/// The longest side of the picture of a hidden part, in pixels.
const THUMBNAIL_SIZE: f64 = 480.0;

/// What to draw for an `ErasedPage`, in pixels of an image of the page. Nothing in it is empty, or outside of the image.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EraseLayout {
    pub kept_rows: Vec<RowRange>,
    /// The height of all kept rows together.
    pub height: u32,
    pub filled_areas: Vec<FilledArea>,
    pub inpainted_rects: Vec<PixelRect>,
}

/// An area to fill with `smooth_fill`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FilledArea {
    /// The area with the pixels around it, whose colors fill it.
    pub surroundings: PixelRect,
    /// The area itself, from the corner of `surroundings`.
    pub inside: PixelRect,
}

/// The picture of a hidden part in lists.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PartThumbnail {
    /// The part, in pixels of the image.
    pub area: PixelRect,
    /// The size of the picture.
    pub width: u32,
    pub height: u32,
}

/// An image of a page. Very large files are decoded at a lower resolution.
#[derive(Clone, Copy)]
struct PageImageSize {
    width: u32,
    height: u32,
    /// The width of the file.
    original_width: u32,
}

impl PageImageSize {
    /// Converts pixels of the file.
    fn scaled(self, value: u32, limit: u32) -> u32 {
        ((f64::from(value) * f64::from(self.width) / f64::from(self.original_width.max(1))).round() as u32).min(limit)
    }
    /// Rounds the edges and not the size, so that areas next to each other stay so.
    fn scaled_rect(self, rect: PixelRect) -> PixelRect {
        let (x, y) = (self.scaled(rect.x, self.width), self.scaled(rect.y, self.height));
        PixelRect { x, y, width: self.scaled(rect.x + rect.width, self.width) - x, height: self.scaled(rect.y + rect.height, self.height) - y }
    }
    fn visible_rects(self, rects: &[PixelRect]) -> impl Iterator<Item = PixelRect> {
        rects.iter().map(move |r| self.scaled_rect(*r)).filter(|r| r.width > 0 && r.height > 0)
    }
}

#[uniffi::export]
impl ErasedPage {
    /// The layout for an image of this size. `original_width` is the width of the file. `None` if no rows remain.
    pub fn layout(&self, width: u32, height: u32, original_width: u32) -> Option<EraseLayout> {
        let image = PageImageSize { width, height, original_width };
        let kept_rows: Vec<_> = self.kept_rows.iter().map(|r| RowRange { start: image.scaled(r.start, height), end: image.scaled(r.end, height) }).filter(|r| r.end > r.start).collect();
        let filled_areas = image.visible_rects(&self.filled_rects).map(|area| {
            let (x, y) = (area.x.saturating_sub(1), area.y.saturating_sub(1));
            let (right, bottom) = ((area.x + area.width + 1).min(width), (area.y + area.height + 1).min(height));
            FilledArea { surroundings: PixelRect { x, y, width: right - x, height: bottom - y }, inside: PixelRect { x: area.x - x, y: area.y - y, ..area } }
        });
        let total_height = kept_rows.iter().map(|r| r.end - r.start).sum();
        (total_height > 0).then(|| EraseLayout { height: total_height, filled_areas: filled_areas.collect(), inpainted_rects: image.visible_rects(&self.inpainted_rects).collect(), kept_rows })
    }
}

/// The picture of a part, from an image of this size. `area` is in pixels of the file, whose width is `original_width`.
#[uniffi::export]
pub fn part_thumbnail(area: PixelRect, width: u32, height: u32, original_width: u32) -> PartThumbnail {
    let rect = PageImageSize { width, height, original_width }.scaled_rect(area);
    // At least one pixel remains of every part.
    let (x, y) = (rect.x.min(width.saturating_sub(1)), rect.y.min(height.saturating_sub(1)));
    let area = PixelRect { x, y, width: rect.width.max(1), height: rect.height.max(1) };
    let scale = (THUMBNAIL_SIZE / f64::from(area.width.max(area.height))).min(1.0);
    let size = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
    PartThumbnail { area, width: size(area.width), height: size(area.height) }
}

/// The name of a copy without hidden parts. `cache_key` is from the `ErasedPage`. The name includes the size of the file, as a new download of a
/// chapter can have other pages with the same names.
#[uniffi::export]
pub fn erased_copy_name(cache_key: String, file_size: u64) -> String {
    format!("{cache_key}-{file_size}")
}

/// The file name of a copy in the page cache. `page` is the name of the page in the cache, or the path of a downloaded one.
#[uniffi::export]
pub fn erased_copy_file_name(page: String, copy_name: String) -> String {
    if !page.starts_with('/') {
        return format!("{page}-{copy_name}");
    }
    // The folder of the app can move with an update, so only the end of the path counts: the series, the chapter and the page.
    let parts: Vec<_> = page.split('/').filter(|p| !p.is_empty()).collect();
    format!("{}-{copy_name}", sha256(parts[parts.len().saturating_sub(4)..].join("/").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
        PixelRect { x, y, width, height }
    }
    fn page(kept_rows: &[(u32, u32)], filled_rects: Vec<PixelRect>, inpainted_rects: Vec<PixelRect>) -> ErasedPage {
        ErasedPage {
            kept_rows: kept_rows.iter().map(|(start, end)| RowRange { start: *start, end: *end }).collect(),
            filled_rects, inpainted_rects, has_removals: true, is_empty: false, matches: vec![], partial_matches: vec![], cache_key: String::new(), inpainted_cache_key: String::new(),
        }
    }

    #[test]
    fn a_smaller_image_has_smaller_parts_without_gaps() {
        // The image has half the size of the file.
        let layout = page(&[(0, 101), (201, 201), (301, 900)], vec![rect(0, 11, 20, 10), rect(20, 11, 21, 10)], vec![rect(780, 390, 40, 40)]).layout(400, 400, 800).unwrap();
        assert_eq!(layout.kept_rows, [RowRange { start: 0, end: 51 }, RowRange { start: 151, end: 400 }], "the last row ends with the image");
        assert_eq!(layout.height, 51 + 249);
        assert_eq!(layout.filled_areas, [
            FilledArea { surroundings: rect(0, 5, 11, 7), inside: rect(0, 1, 10, 5) },
            FilledArea { surroundings: rect(9, 5, 13, 7), inside: rect(1, 1, 11, 5) },
        ]);
        assert_eq!(layout.inpainted_rects, [rect(390, 195, 10, 20)]);
    }

    #[test]
    fn nothing_is_drawn_for_parts_that_vanish() {
        let layout = page(&[(0, 100)], vec![rect(4, 4, 1, 1), rect(900, 0, 50, 5)], vec![rect(4, 4, 1, 1)]).layout(100, 100, 800).unwrap();
        assert_eq!((layout.filled_areas, layout.inpainted_rects), (vec![], vec![]));
        assert_eq!(page(&[(1, 2)], vec![], vec![]).layout(100, 100, 800), None);
        assert_eq!(page(&[], vec![], vec![]).layout(100, 100, 100), None);
    }

    #[test]
    fn the_picture_of_a_part_fits_into_its_size() {
        assert_eq!(part_thumbnail(rect(40, 200, 1920, 960), 1000, 4000, 2000), PartThumbnail { area: rect(20, 100, 960, 480), width: 480, height: 240 }, "it shrinks");
        assert_eq!(part_thumbnail(rect(10, 20, 100, 1), 500, 500, 500), PartThumbnail { area: rect(10, 20, 100, 1), width: 100, height: 1 }, "it never grows");
        assert_eq!(part_thumbnail(rect(799, 799, 1, 1), 100, 100, 800).area, rect(99, 99, 1, 1), "it stays inside");
    }

    #[test]
    fn a_copy_of_a_downloaded_page_is_found_after_the_app_moved() {
        assert_eq!(erased_copy_name("abc".into(), 12), "abc-12");
        assert_eq!(erased_copy_file_name("page".into(), "abc-12".into()), "page-abc-12");
        let name = |path: &str| erased_copy_file_name(path.into(), "abc-12".into());
        assert_eq!(name("/data/one/Downloads/series/chapter/1.jpg"), name("/data/two/Downloads/series/chapter/1.jpg"));
        assert_ne!(name("/data/one/Downloads/series/chapter/1.jpg"), name("/data/one/Downloads/series/other/1.jpg"));
        assert!(!name("/a/b.jpg").contains('/'));
    }
}
