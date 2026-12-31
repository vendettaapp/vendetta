//! Finds borders, gaps and the paper color in a small copy of a page. The apps create the copy and crop the image.

use super::page_analysis::PageGap;
use crate::settings::options::CropStrength;

/// A small copy of an image with one gray value per pixel, row by row.
#[derive(uniffi::Record)]
pub struct GrayscaleImage {
    pub pixels: Vec<u8>,
    /// The width of the copy.
    pub width: u32,
    /// The size of the original image in pixels.
    pub original_width: u32,
    pub original_height: u32,
}

/// Rows of an image. `end` is exclusive.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct RowRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl GrayscaleImage {
    fn width(&self) -> usize {
        self.width.max(1) as usize
    }
    fn height(&self) -> usize {
        self.pixels.len() / self.width()
    }
    /// The factor from pixels of the copy to those of the original image.
    fn scale(&self) -> f64 {
        f64::from(self.original_width) / self.width() as f64
    }

    /// The rows to remove from long empty areas, so that only a short gap is left of each.
    fn long_empty_rows(&self) -> Vec<std::ops::Range<usize>> {
        // A gap of a sixth of the width still looks like a pause.
        let (max_length, remaining) = (self.width() / 3, self.width() / 6);
        let mut gaps = vec![];
        let (mut start, mut first_value) = (0, None::<u8>);
        for y in 0..=self.height() {
            let value = if y < self.height() { self.uniform_value(y) } else { None };
            if let (Some(first_value), Some(value)) = (first_value, value)
                && first_value.abs_diff(value) <= 6
            {
                continue;
            }
            if first_value.is_some() && y - start > max_length {
                gaps.push(start + remaining / 2..y - (remaining - remaining / 2));
            }
            (start, first_value) = (y, value);
        }
        gaps
    }
    /// The empty rows of the page, as fractions of its height. Specks from scanning are ignored.
    pub(crate) fn page_gaps(&self) -> Vec<PageGap> {
        let (width, height) = (self.width(), self.height());
        let is_empty = |y: usize| {
            let row = |x: usize| self.pixels[y * width + x];
            non_paper_pixels(width, row, median_value(width, row), 12).0 * 200 < width
        };
        let (mut gaps, mut y) = (vec![], 0);
        while y < height {
            let count = (y..height).take_while(|y| is_empty(*y)).count();
            // Smaller gaps are part of a drawing.
            if count * 100 >= width && count > 1 {
                gaps.push(PageGap { start: y as f64 / height as f64, end: (y + count) as f64 / height as f64 });
            }
            y += count.max(1);
        }
        gaps
    }
    /// The gray value of a row with a uniform color.
    fn uniform_value(&self, y: usize) -> Option<u8> {
        let (mut low, mut high) = (u8::MAX, u8::MIN);
        for &value in &self.pixels[y * self.width()..(y + 1) * self.width()] {
            (low, high) = (low.min(value), high.max(value));
            if high - low > 10 {
                return None;
            }
        }
        Some(low)
    }

    /// The first and last column and row of the content without the border. None for an empty page.
    fn content_bounds(&self, rule: &CropRule) -> Option<[usize; 4]> {
        let (width, height) = (self.width(), self.height());
        let pixel = |x: usize, y: usize| self.pixels[y * width + x];
        // The edge of the scanned sheet may be visible around the paper.
        let (l, r) = (stripe_width(width, height, pixel), stripe_width(width, height, |x, y| pixel(width - 1 - x, y)));
        let (t, b) = (stripe_width(height, width, |y, x| pixel(x, y)), stripe_width(height, width, |y, x| pixel(x, height - 1 - y)));
        let (inner_width, inner_height) = (width - l - r, height - t - b);
        let (max_mark_width, max_mark_height) = ((width * rule.mark_size.0).div_ceil(100), (height * rule.mark_size.1).div_ceil(100));
        let top = t + first_content_line(rule, inner_height, inner_width, |y, x| pixel(l + x, t + y), (max_mark_height, max_mark_width))?;
        let bottom = height - 1 - b - first_content_line(rule, inner_height, inner_width, |y, x| pixel(l + x, height - 1 - b - y), (max_mark_height, max_mark_width))?;
        if bottom < top {
            return None;
        }
        let content_height = bottom - top + 1;
        let left = l + first_content_line(rule, inner_width, content_height, |x, y| pixel(l + x, top + y), (max_mark_width, max_mark_height))?;
        let right = width - 1 - r - first_content_line(rule, inner_width, content_height, |x, y| pixel(width - 1 - r - x, top + y), (max_mark_width, max_mark_height))?;
        (left <= right).then_some([left, right, top, bottom])
    }
}

/// What counts as border.
struct CropRule {
    /// A line of the border may have one mark in this many pixels.
    pixels_per_mark: usize,
    /// How much its gray value may vary.
    tolerance: u8,
    /// The maximum width and height of marks such as page numbers, in percent of the page.
    mark_size: (usize, usize),
    /// The part of the width that stays around the content.
    margin: f64,
}
impl CropStrength {
    fn rule(self) -> CropRule {
        let medium = CropRule { pixels_per_mark: 200, tolerance: PAPER_TOLERANCE, mark_size: (12, 3), margin: 0.0 };
        match self {
            Self::Light => CropRule { pixels_per_mark: 400, mark_size: (0, 0), margin: 0.015, ..medium },
            // A crop by hand needs no rule. This is only for settings without its margins.
            Self::Medium | Self::Custom => medium,
            // More than this cuts off thin text and pale drawings.
            Self::Strong => CropRule { pixels_per_mark: 130, tolerance: 34, mark_size: (20, 4), margin: 0.0 },
        }
    }
}

/// How much the gray value of paper may vary, as scans are never uniform.
const PAPER_TOLERANCE: u8 = 30;

/// The width of a thin dark or light stripe at an edge that has a border of another color behind it, otherwise 0.
fn stripe_width(lines: usize, length: usize, pixel: impl Fn(usize, usize) -> u8) -> usize {
    let stripe_paper = median_value(length, |i| pixel(0, i));
    let is_paper = |line: usize, paper: u8, parts: usize| non_paper_pixels(length, |i| pixel(line, i), paper, PAPER_TOLERANCE).0 * parts < length;
    let count = (0..lines).take_while(|at| is_paper(*at, stripe_paper, 10)).count();
    let behind = count + lines / 100;
    if count == 0 || count > (lines / 70).max(1) || behind + lines / 50 >= lines {
        return 0;
    }
    let paper = median_value(length, |i| pixel(behind, i));
    let is_border = (behind..=behind + lines / 50).all(|at| is_paper(at, paper, 20));
    if is_border && paper.abs_diff(stripe_paper) > 60 { count } else { 0 }
}

/// The first line with a part of the drawing, counted from an edge. `pixel` takes a line and an offset. Isolated marks on the border such as
/// page numbers are ignored up to the size `max_mark`, in lines and pixels of a line. None if there is only border.
fn first_content_line(rule: &CropRule, lines: usize, length: usize, pixel: impl Fn(usize, usize) -> u8, max_mark: (usize, usize)) -> Option<usize> {
    let paper = median_value(length, |i| pixel(0, i));
    // Paper is light, even if it is old and has become yellow or gray, or it is black.
    if (55..175).contains(&paper) {
        return Some(0);
    }
    let content_of = |at: usize| non_paper_pixels(length, |i| pixel(at, i), paper, rule.tolerance);
    let is_empty = |at: usize| content_of(at).0 * rule.pixels_per_mark < length;
    let min_distance = (lines / 120).max(2);
    let mut line = (0..lines).find(|at| !is_empty(*at))?;
    while line > 0 {
        let end = line + (line..lines).take_while(|at| !is_empty(*at)).count();
        let (first, last) = (line..end).map(content_of).fold((length, 0), |(first, last), (_, from, to)| (first.min(from), last.max(to)));
        let is_alone = end - line <= max_mark.0 && last - first < max_mark.1 && (end..end + min_distance).all(|at| at < lines && is_empty(at));
        if !is_alone {
            break;
        }
        line = end + (end..lines).position(|at| !is_empty(at))?;
    }
    Some(line)
}

/// Whether a wide page is a single drawing across both halves. Two pages in one image have an empty line between them, close to the middle.
#[uniffi::export]
pub fn is_double_spread(copy: GrayscaleImage) -> bool {
    let (width, height) = (copy.width(), copy.height());
    let is_empty = |x: usize| {
        let column = |y: usize| copy.pixels[y * width + x];
        let paper = median_value(height, column);
        // The line has to be as light as paper or black. Most scans contain a little dust.
        !(55..175).contains(&paper) && non_paper_pixels(height, column, paper, PAPER_TOLERANCE).0 * 100 < height
    };
    let min_run = (width / 130).max(2);
    let mut run = 0;
    !(width * 45 / 100..width * 55 / 100).any(|x| {
        run = if is_empty(x) { run + 1 } else { 0 };
        run >= min_run
    })
}

/// The most common gray value of a line, approximated by its median.
fn median_value(length: usize, pixel: impl Fn(usize) -> u8) -> u8 {
    let mut values: Vec<u8> = (0..length).map(pixel).collect();
    let middle = values.len() / 2;
    *values.select_nth_unstable(middle).1
}

/// Whether a row has one color, apart from a few specks.
pub(super) fn is_nearly_uniform(row: &[u8]) -> bool {
    let pixel = |x: usize| row[x];
    non_paper_pixels(row.len(), pixel, median_value(row.len(), pixel), 24).0 <= (row.len() / 100).max(1)
}

/// The number of pixels that differ from `paper` by more than `tolerance`, and the first and last of them.
fn non_paper_pixels(length: usize, pixel: impl Fn(usize) -> u8, paper: u8, tolerance: u8) -> (usize, usize, usize) {
    let mut found = (0, length, 0);
    for i in 0..length {
        if pixel(i).abs_diff(paper) > tolerance {
            found = (found.0 + 1, found.1.min(i), i);
        }
    }
    found
}

/// The rows of an image that remain without its long empty areas. Empty if there are none.
pub(crate) fn rows_without_gaps(copy: &GrayscaleImage) -> Vec<RowRange> {
    let gaps = copy.long_empty_rows();
    if gaps.is_empty() {
        return vec![];
    }
    let to_original = |y: usize| ((y as f64 * copy.scale()) as u32).min(copy.original_height);
    let starts = std::iter::once(0).chain(gaps.iter().map(|g| to_original(g.end)));
    let ends = gaps.iter().map(|g| to_original(g.start)).chain([copy.original_height]);
    starts.zip(ends).filter(|(start, end)| start < end).map(|(start, end)| RowRange { start, end }).collect()
}

/// The rect of an image without its border. None if there is no relevant border.
pub(crate) fn find_crop_rect(copy: &GrayscaleImage, strength: CropStrength) -> Option<PixelRect> {
    let rule = strength.rule();
    let [left, right, top, bottom] = copy.content_bounds(&rule)?;
    let (width, height) = (f64::from(copy.original_width), f64::from(copy.original_height));
    let margin = 2.0 + width * rule.margin;
    let low = |v: usize| (v as f64 * copy.scale() - margin).floor().max(0.0);
    let high = |v: usize, limit: f64| ((v + 1) as f64 * copy.scale() + margin).ceil().min(limit);
    let (x, y) = (low(left), low(top));
    let (w, h) = (high(right, width) - x, high(bottom, height) - y);
    // On an almost empty page a small mark would be enlarged.
    let is_worth_it = w > width * 0.3 && h > height * 0.2 && (w, h) != (width, height);
    is_worth_it.then_some(PixelRect { x: x as u32, y: y as u32, width: w as u32, height: h as u32 })
}

/// The color along the edges, as `#rrggbb`. `pixels` is a square image in RGBA, of which the alpha is ignored.
pub(crate) fn paper_color(pixels: &[u8]) -> Option<String> {
    let side = (pixels.len() / 4).isqrt();
    let edge: Vec<_> = (0..side * side).filter(|i| i % side == 0 || i % side == side - 1 || *i < side || *i >= side * (side - 1)).collect();
    // The median isn't affected by drawings that reach the edge.
    let median = |channel: usize| {
        let mut values: Vec<_> = edge.iter().map(|i| pixels[i * 4 + channel]).collect();
        values.sort_unstable();
        values.get(values.len() / 2).copied()
    };
    Some(format!("#{:02x}{:02x}{:02x}", median(0)?, median(1)?, median(2)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    type Pixel = fn(usize, usize) -> u8;
    fn copy(width: usize, rows: &[(usize, Pixel)]) -> GrayscaleImage {
        let pixels: Vec<u8> = rows.iter().flat_map(|(n, pixel)| (0..*n).flat_map(move |y| (0..width).map(move |x| pixel(x, y)))).collect();
        let height = pixels.len() / width;
        GrayscaleImage { pixels, width: width as u32, original_width: width as u32 * 2, original_height: height as u32 * 2 }
    }
    const DRAWN: Pixel = |x, y| if (x + y) % 2 == 0 { 0 } else { 255 };
    const WHITE: Pixel = |_, _| 255;
    fn crop_rect(copy: &GrayscaleImage) -> Option<PixelRect> {
        find_crop_rect(copy, CropStrength::Medium)
    }

    #[test]
    fn long_empty_areas_are_shortened() {
        assert_eq!(rows_without_gaps(&copy(60, &[(10, DRAWN), (100, WHITE), (10, DRAWN)])), [RowRange { start: 0, end: 30 }, RowRange { start: 210, end: 240 }]);
        assert!(rows_without_gaps(&copy(60, &[(10, DRAWN), (15, WHITE), (10, DRAWN)])).is_empty());
    }
    #[test]
    fn borders_are_cropped_unless_the_page_is_nearly_empty() {
        let inner: Pixel = |x, y| if (10..50).contains(&x) { DRAWN(x, y) } else { 255 };
        assert_eq!(crop_rect(&copy(60, &[(10, WHITE), (60, inner), (20, WHITE)])), Some(PixelRect { x: 18, y: 18, width: 84, height: 124 }));
        assert_eq!(crop_rect(&copy(60, &[(50, DRAWN)])), None, "no border");
        assert_eq!(crop_rect(&copy(60, &[(50, WHITE)])), None, "an empty page");
        assert_eq!(crop_rect(&copy(60, &[(50, WHITE), (4, DRAWN), (50, WHITE)])), None, "only a small mark");
    }
    #[test]
    fn page_numbers_and_old_paper_are_part_of_the_border() {
        /// A drawing in the middle of a page of 200 by 300, and something else in the margin.
        fn page(paper: u8, extra: impl Fn(usize, usize) -> bool) -> GrayscaleImage {
            let pixels = (0..300).flat_map(|y| (0..200).map(move |x| (x, y))).map(|(x, y)| {
                // As much noise as in a scan.
                let paper = paper.saturating_sub(((x * 7 + y * 3) % 12) as u8);
                if (20..180).contains(&x) && (30..260).contains(&y) { DRAWN(x, y) } else if extra(x, y) { 20 } else { paper }
            });
            GrayscaleImage { pixels: pixels.collect(), width: 200, original_width: 200, original_height: 300 }
        }
        let inside = Some(PixelRect { x: 18, y: 28, width: 164, height: 234 });
        assert_eq!(crop_rect(&page(255, |_, _| false)), inside);
        assert_eq!(crop_rect(&page(205, |_, _| false)), inside, "old paper");
        assert_eq!(crop_rect(&page(255, |x, y| (95..108).contains(&x) && (280..286).contains(&y))), inside, "a page number");
        assert_eq!(crop_rect(&page(255, |x, y| (5..9).contains(&x) && (100..106).contains(&y))), inside, "a mark beside the drawing");
        assert_eq!(crop_rect(&page(255, |x, _| x == 0)), inside, "the edge of the scanner");
        let height = |page| crop_rect(&page).map(|f| f.height);
        assert_eq!(height(page(255, |x, y| (40..150).contains(&x) && (280..286).contains(&y))), Some(260), "a line of text is content");
        assert_eq!(height(page(255, |x, y| (95..108).contains(&x) && (260..266).contains(&y))), Some(240), "a mark close to the drawing belongs to it");
        assert_eq!(crop_rect(&page(120, |_, _| false)), None, "a gray page has no paper");

        let heights = |extra: fn(usize, usize) -> bool| [CropStrength::Light, CropStrength::Medium, CropStrength::Strong].map(|s| find_crop_rect(&page(255, extra), s).map(|r| r.height));
        assert_eq!(heights(|_, _| false), [Some(240), Some(234), Some(234)], "a margin stays");
        assert_eq!(heights(|x, y| (95..108).contains(&x) && (280..286).contains(&y)), [Some(266), Some(234), Some(234)], "a page number");
        assert_eq!(heights(|x, y| (80..118).contains(&x) && (280..290).contains(&y)), [Some(270), Some(264), Some(234)], "a larger mark");
    }
    #[test]
    fn double_spreads_have_no_empty_line_in_the_middle() {
        /// A page of 400 by 280 that is empty from `from` to `to`, but for `extra`.
        fn page(from: usize, to: usize, extra: impl Fn(usize, usize) -> bool) -> GrayscaleImage {
            let pixels = (0..280).flat_map(|y| (0..400).map(move |x| (x, y))).map(|(x, y)| {
                if extra(x, y) { 0 } else if (from..to).contains(&x) { 250 - ((x + y) % 7) as u8 } else { DRAWN(x, y) }
            });
            GrayscaleImage { pixels: pixels.collect(), width: 400, original_width: 1600, original_height: 1120 }
        }
        assert!(!is_double_spread(page(196, 204, |_, _| false)));
        assert!(!is_double_spread(page(210, 216, |x, y| x == 212 && y == 40)), "not quite in the middle, and dusty");
        assert!(is_double_spread(page(0, 0, |_, _| false)));
        assert!(is_double_spread(page(196, 204, |_, y| (100..130).contains(&y))), "a drawing crosses the line");
        assert!(is_double_spread(page(60, 70, |_, _| false)), "a line between two panels");
    }
    #[test]
    fn the_paper_color_is_the_median_of_the_edges() {
        let pixels: Vec<u8> = (0..24 * 24).flat_map(|i| if i % 24 == 0 { [0, 0, 0, 0] } else { [250, 240, 230, 0] }).collect();
        assert_eq!(paper_color(&pixels).as_deref(), Some("#faf0e6"));
        assert_eq!(paper_color(&[]), None);
    }
}
