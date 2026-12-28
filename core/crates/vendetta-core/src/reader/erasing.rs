//! Removes hidden patterns from pages, and finds the area that the user means by rubbing over a page.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use sha2::{Digest, Sha256};

use super::grayscale::Gray;
use super::hidden_pages::{HiddenPage, ImageHash};
use super::spreads::PageRegion;
use super::page_edges::{GrayscaleImage, PixelRect, RowRange, rows_without_gaps};
use super::page_analysis::PageProcessing;
use super::patterns::{MAX_HEIGHT_RATIO, ImagePyramid, Pattern, Match};
use super::rub_gesture::EraseArea;
use super::keypoints::KeypointIndex;
use crate::store::now;
use crate::{Result, Vendetta};

/// The setting that says that the hint about the gesture was shown.
const HINT_SHOWN_KEY: &str = "rubbingTold";

/// How to draw a page without its hidden parts.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ErasedPage {
    /// The rows that remain. All of them if parts are only filled.
    pub kept_rows: Vec<RowRange>,
    /// The areas to fill with `smooth_fill`. They are next to a drawing, but their direct surroundings are empty, as a smudge over a drawing
    /// or a word would look worse than the logo.
    pub filled_rects: Vec<PixelRect>,
    /// The areas that cover a drawing or a word, which only an `Inpainter` can restore. Empty without one.
    pub inpainted_rects: Vec<PixelRect>,
    /// Whether anything is removed or filled, apart from `inpainted_rects`.
    pub has_removals: bool,
    /// Whether nearly nothing of the page remains.
    pub is_empty: bool,
    /// The hidden patterns that were found on the page.
    pub matches: Vec<ImageHash>,
    pub partial_matches: Vec<PartialMatch>,
    /// Identifies the result without inpainting: equal for the same page with the same parts removed.
    pub cache_key: String,
    /// Identifies the result including the inpainting.
    pub inpainted_cache_key: String,
}

/// A hidden pattern that is cut off by the edge of a page. The rest of it is on the neighboring page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PartialMatch {
    pub hash: ImageHash,
    /// Whether the rest is on the previous page, otherwise on the next one.
    pub is_on_previous_page: bool,
    /// The height of the missing part, as a fraction of the width of the page.
    pub height: f64,
}

/// Finds and removes all hidden patterns. A new one has to be created after a change of the hidden patterns.
#[derive(uniffi::Object)]
pub struct PageEraser {
    patterns: Vec<(ImageHash, Option<Pattern>)>,
    keypoints: KeypointIndex,
    /// Whether an `Inpainter` is available for the areas below logos.
    can_inpaint: bool,
}

#[uniffi::export]
impl PageEraser {
    /// None if nothing is removed from the page. `neighbor_partial_matches` are the partial matches of the neighboring pages.
    pub fn erase(&self, copy: GrayscaleImage, neighbor_partial_matches: Vec<PartialMatch>) -> Option<ErasedPage> {
        if self.patterns.is_empty() {
            return None;
        }
        let (full_width, full_height) = (copy.original_width, copy.original_height);
        // An image longer than any chapter would need too much memory.
        let gray = copy.to_gray().filter(|g| g.height <= g.width * MAX_HEIGHT_RATIO)?;
        let hash = ImageHash::from_page(&gray, f64::from(full_width) / f64::from(full_height.max(1)));
        let pyramid = ImagePyramid::new(gray.clone(), full_width);
        let hints = self.keypoints.find_hints(pyramid.full());
        let matches_of = |i: usize, (known, pattern): &(ImageHash, Option<Pattern>)| match pattern {
            Some(pattern) => pattern.find_matches(&pyramid, &hints.iter().filter(|h| h.pattern == i).copied().collect::<Vec<_>>(), self.keypoints.has_enough_keypoints(i)),
            // Old versions could only hide whole pages, without a pattern.
            None if hash.as_ref().is_some_and(|l| l.is_similar_to(known)) => vec![Match { left: 0.0, top: 0.0, right: 1.0, bottom: gray.height as f64 / gray.width as f64, has_extra_content: false, is_exact: true }],
            None => vec![],
        };
        // There may be many patterns, so the search uses several cores. One stays free for the user interface.
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 4)).min(self.patterns.len().div_ceil(2));
        let next = AtomicUsize::new(0);
        let work = || {
            let mut results = vec![];
            while let Some((i, known)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, self.patterns.get(i)?))) {
                results.extend(matches_of(i, known).into_iter().map(|p| (i, p)));
            }
            results
        };
        let mut matches = std::thread::scope(|scope| {
            let threads: Vec<_> = (1..cores).map(|_| scope.spawn(work)).collect();
            let mut results = work();
            results.extend(threads.into_iter().flat_map(|o| o.join().unwrap_or_default()));
            results
        });
        // The order must not depend on the threads.
        matches.sort_by_key(|(i, _)| *i);
        for rest in neighbor_partial_matches {
            let known = self.patterns.iter().enumerate().find(|(_, (hash, _))| *hash == rest.hash);
            matches.extend(known.and_then(|(i, (_, pattern))| Some((i, pattern.as_ref()?.find_remainder(&pyramid, rest.is_on_previous_page, rest.height)?))));
        }
        let (mut found_hashes, mut partial_matches) = (vec![], vec![]);
        let page_height = gray.height as f64 / gray.width as f64;
        let mut plan = ErasePlan { inpainted_rects: self.can_inpaint.then(Vec::new), ..ErasePlan::new(&gray, (full_width, full_height)) };
        for (i, found_match) in matches {
            let known = &self.patterns[i].0;
            if !plan.remove(found_match) {
                continue;
            }
            if !found_hashes.contains(known) {
                found_hashes.push(known.clone());
            }
            let is_enough = |height: f64| height > 0.02 && height > (found_match.bottom - found_match.top) * 0.03;
            for (is_before, height) in [(true, -found_match.top), (false, found_match.bottom - page_height)] {
                if is_enough(height) {
                    partial_matches.push(PartialMatch { hash: known.clone(), is_on_previous_page: is_before, height });
                }
            }
        }
        if found_hashes.is_empty() {
            return None;
        }
        let inpainted_rects = plan.inpainted_rects.take().unwrap_or_default();
        let has_removals = plan.removed_rows.contains(&true) || !plan.filled_rects.is_empty();
        let (rows, filled_rects, is_empty) = plan.into_result();
        let hash_name = |results: String| Sha256::digest(results).iter().take(6).map(|b| format!("{b:02x}")).collect();
        let cache_key = hash_name(format!("{rows:?}{filled_rects:?}"));
        let inpainted_cache_key = hash_name(format!("{rows:?}{filled_rects:?}{inpainted_rects:?}"));
        Some(ErasedPage { kept_rows: rows, filled_rects, inpainted_rects, has_removals, is_empty, matches: found_hashes, partial_matches, cache_key, inpainted_cache_key })
    }
}

impl PageEraser {
    fn from_patterns(patterns: Vec<(ImageHash, Option<Pattern>)>, can_inpaint: bool) -> Self {
        let pieces: Vec<_> = patterns.iter().map(|(_, pattern)| pattern.as_ref().map(Pattern::at_full_size)).collect();
        let keypoints = KeypointIndex::new(&pieces);
        Self { patterns, keypoints, can_inpaint }
    }
}

struct ErasePlan<'a> {
    page: &'a Gray,
    original_size: (u32, u32),
    /// Whether each row of the copy is removed.
    removed_rows: Vec<bool>,
    filled_rects: Vec<PixelRect>,
    inpainted_rects: Option<Vec<PixelRect>>,
}

impl<'a> ErasePlan<'a> {
    fn new(page: &'a Gray, original_size: (u32, u32)) -> Self {
        Self { page, original_size, removed_rows: vec![false; page.height], filled_rects: vec![], inpainted_rects: None }
    }

    /// Removes a match. Returns false if it has to stay, because the removal would damage its surroundings.
    fn remove(&mut self, found: Match) -> bool {
        let (width, height) = (self.page.width, self.page.height);
        let at = |v: f64, limit: usize| (v * width as f64).clamp(0.0, limit as f64);
        // The area is slightly enlarged, as a remaining line of the pattern looks worse than a missing one of the image.
        let (left, right) = ((at(found.left, width) - 1.0).max(0.0) as usize, ((at(found.right, width) + 1.0).ceil() as usize).min(width));
        let (top, bottom) = ((at(found.top, height) - 0.75).max(0.0).round() as usize, ((at(found.bottom, height) + 0.75).round() as usize).min(height));
        if top >= bottom || left >= right {
            return false;
        }
        let is_empty_beside = |from: usize, to: usize| to <= from + width / 50 || is_uniform(&self.page.cropped(from, top, to - from, bottom - top).pixels);
        let is_empty_beside = is_empty_beside(0, left) && is_empty_beside(right, width);
        // A banner ends where the drawings begin, while a logo may cover the end of a drawing.
        let is_banner = (right - left) * 100 > width * 65;
        let background = (0..3).find_map(|by| self.expand_over_background((left, top, right, bottom), by));
        // If nothing sticks out, the extra content may only be the background of the pattern on its original page.
        if found.has_extra_content && (background.is_none() || self.inpainted_rects.is_none()) {
            return found.is_exact && self.plan_inpainting((left, top, right, bottom));
        }
        if background.is_none() && !(is_empty_beside && is_banner) {
            return found.is_exact && self.plan_inpainting((left, top, right, bottom));
        }
        if is_empty_beside {
            self.removed_rows[top..bottom].fill(true);
            return true;
        }
        let rect = self.to_page_rect(background.unwrap_or((left, top, right, bottom)));
        self.filled_rects.push(rect);
        true
    }

    /// Plans the inpainting of an area. Returns false if it is too large for a good result.
    fn plan_inpainting(&mut self, (left, top, right, bottom): (usize, usize, usize, usize)) -> bool {
        // The shadow and outline have to be included, as the inpainting would continue them.
        const MARGIN: usize = 4;
        let (width, height) = (self.page.width, self.page.height);
        let rect = self.to_page_rect((left.saturating_sub(MARGIN), top.saturating_sub(MARGIN), (right + MARGIN).min(width), (bottom + MARGIN).min(height)));
        let Some(inpainted_rects) = self.inpainted_rects.as_mut().filter(|_| (bottom - top) * 5 <= width * 2) else { return false };
        // The user may have hidden the same logo several times.
        let is_same = |a: &PixelRect| rect.x.abs_diff(a.x) + rect.y.abs_diff(a.y) < (a.width + a.height) / 10;
        if !inpainted_rects.iter().any(is_same) {
            inpainted_rects.push(rect);
        }
        true
    }
    fn to_page_rect(&self, (left, top, right, bottom): (usize, usize, usize, usize)) -> PixelRect {
        let scale = f64::from(self.original_size.0) / self.page.width as f64;
        let pixel = |v: usize, limit: u32| ((v as f64 * scale).round() as u32).min(limit);
        let (x, y) = (pixel(left, self.original_size.0), pixel(top, self.original_size.1));
        PixelRect { x, y, width: pixel(right, self.original_size.0) - x, height: pixel(bottom, self.original_size.1) - y }
    }

    /// The area enlarged by `by` on every side, if its surroundings are empty. The blurred edge of the pattern may reach a little beyond the
    /// match, but only along most of a side. Anything shorter belongs to a drawing that continues below the pattern.
    fn expand_over_background(&self, (left, top, right, bottom): (usize, usize, usize, usize), margin: usize) -> Option<(usize, usize, usize, usize)> {
        let page = self.page;
        let expanded = (left.saturating_sub(margin), top.saturating_sub(margin), (right + margin).min(page.width), (bottom + margin).min(page.height));
        if !self.has_plain_surroundings(expanded) {
            return None;
        }
        let at = |x: usize, y: usize| page.pixels[y * page.width + x];
        let is_edge = |line: &[(u8, u8)]| {
            let different = line.iter().filter(|(a, b)| a.abs_diff(*b) > 7).count();
            different == 0 || different * 100 > line.len() * 80
        };
        // Each added line is compared with the first one outside.
        let is_row_background = |y: usize, clear: usize| is_edge(&(left..right).map(|x| (at(x, y), at(x, clear))).collect::<Vec<_>>());
        let is_column_background = |x: usize, clear: usize| is_edge(&(top..bottom).map(|y| (at(x, y), at(clear, y))).collect::<Vec<_>>());
        let is_background = (expanded.1 == 0 || (expanded.1..top).all(|y| is_row_background(y, expanded.1 - 1)))
            && (expanded.3 == page.height || (bottom..expanded.3).all(|y| is_row_background(y, expanded.3)))
            && (expanded.0 == 0 || (expanded.0..left).all(|x| is_column_background(x, expanded.0 - 1)))
            && (expanded.2 == page.width || (right..expanded.2).all(|x| is_column_background(x, expanded.2)));
        is_background.then_some(expanded)
    }
    /// Whether the direct surroundings of the area are uniform or a smooth gradient.
    fn has_plain_surroundings(&self, (left, top, right, bottom): (usize, usize, usize, usize)) -> bool {
        const MARGIN: usize = 4;
        let page = self.page;
        let (from_x, from_y, to_x, to_y) = (left.saturating_sub(MARGIN), top.saturating_sub(MARGIN), (right + MARGIN).min(page.width), (bottom + MARGIN).min(page.height));
        let is_inside = |x: usize, y: usize| (left..right).contains(&x) && (top..bottom).contains(&y);
        let at = |x: usize, y: usize| page.pixels[y * page.width + x];
        // Pixels at a distance of two are compared as well, as even a thin line is spread over that distance.
        let is_step = |x: usize, y: usize, to: (usize, usize)| to.0 < to_x && to.1 < to_y && !is_inside(to.0, to.1) && at(x, y).abs_diff(at(to.0, to.1)) > 7;
        (from_y..to_y).all(|y| (from_x..to_x).all(|x| is_inside(x, y) || !(is_step(x, y, (x + 2, y)) || is_step(x, y, (x, y + 2)) || is_step(x, y, (x + 1, y)) || is_step(x, y, (x, y + 1)))))
    }

    fn into_result(self) -> (Vec<RowRange>, Vec<PixelRect>, bool) {
        let (page, removed_rows) = (self.page, &self.removed_rows);
        let scale = f64::from(self.original_size.1) / page.height as f64;
        let original_size = |y: usize| ((y as f64 * scale).round() as u32).min(self.original_size.1);
        let mut rows = vec![];
        let mut start = None;
        for y in 0..=page.height {
            let is_kept = y < page.height && !removed_rows[y];
            match start {
                None if is_kept => start = Some(y),
                Some(from) if !is_kept => {
                    rows.push(RowRange { start: original_size(from), end: original_size(y) });
                    start = None;
                }
                _ => {}
            }
        }
        rows.retain(|r| r.end > r.start);
        let remaining: Vec<_> = (0..page.height).filter(|y| !removed_rows[*y]).collect();
        // A page that consists only of margins and a few specks counts as empty.
        let is_empty = remaining.len() * 25 < page.height || remaining.iter().filter(|y| !is_uniform(page.row(**y))).count() * 50 < page.height;
        (rows, self.filled_rects, is_empty && removed_rows.contains(&true))
    }
}

/// Fills `inside` with a smooth gradient between the colors around it. `pixels` is an image in RGBA. `inside` has to leave a border on every
/// side at which the image continues.
#[uniffi::export]
pub fn smooth_fill(mut pixels: Vec<u8>, width: u32, inside: PixelRect) -> Vec<u8> {
    let width = width as usize;
    let height = pixels.len() / 4 / width.max(1);
    let (left, top) = (inside.x as usize, inside.y as usize);
    let (right, bottom) = (left + inside.width as usize, top + inside.height as usize);
    if right > width || bottom > height || left >= right || top >= bottom {
        return pixels;
    }
    // The prefix sums of the colors along one side, for the mean of any range.
    let prefix_sums = |at: &dyn Fn(usize) -> usize, count: usize| {
        let mut sums = vec![[0u32; 3]; count + 1];
        for i in 0..count {
            sums[i + 1] = std::array::from_fn(|c| sums[i][c] + u32::from(pixels[at(i) * 4 + c]));
        }
        sums
    };
    let (columns, rows) = (right - left, bottom - top);
    let above = (top > 0).then(|| prefix_sums(&|i| (top - 1) * width + left + i, columns));
    let below = (bottom < height).then(|| prefix_sums(&|i| bottom * width + left + i, columns));
    let before = (left > 0).then(|| prefix_sums(&|i| (top + i) * width + left - 1, rows));
    let after = (right < width).then(|| prefix_sums(&|i| (top + i) * width + right, rows));
    for y in 0..rows {
        for x in 0..columns {
            let sides = [(&above, y + 1, x), (&below, rows - y, x), (&before, x + 1, y), (&after, columns - x, y)];
            let (mut color, mut weights) = ([0.0f32; 3], 0.0f32);
            for (sums, distance, at) in sides.into_iter().filter_map(|(sums, distance, at)| Some((sums.as_ref()?, distance, at))) {
                let (from, to) = (at.saturating_sub(distance / 2), (at + distance / 2 + 1).min(sums.len() - 1));
                let weight = 1.0 / (distance * distance) as f32;
                for c in 0..3 {
                    color[c] += weight * (sums[to][c] - sums[from][c]) as f32 / (to - from) as f32;
                }
                weights += weight;
            }
            if weights > 0.0 {
                let index = ((top + y) * width + left + x) * 4;
                for c in 0..3 {
                    pixels[index + c] = (color[c] / weights).round() as u8;
                }
            }
        }
    }
    pixels
}

/// Whether the pixels have a uniform color, apart from noise and small specks.
fn is_uniform(pixels: &[u8]) -> bool {
    let mut counts = [0usize; 256];
    pixels.iter().for_each(|v| counts[usize::from(*v)] += 1);
    let mut half = pixels.len() / 2;
    let median = counts.iter().position(|c| {
        let is_median = half < *c;
        half = half.saturating_sub(*c);
        is_median
    });
    let Some(median) = median else { return true };
    let close_count: usize = counts[median.saturating_sub(12)..(median + 13).min(256)].iter().sum();
    (pixels.len() - close_count) * 100 < pixels.len()
}

impl GrayscaleImage {
    fn to_gray(self) -> Option<Gray> {
        Gray::new(self.pixels, self.width as usize)
    }
    /// The copy of a part of the image. `rect` is in pixels of the original.
    pub(crate) fn cropped(&self, rect: PixelRect) -> Self {
        let width = self.width.max(1) as usize;
        let height = self.pixels.len() / width;
        let scale = f64::from(self.original_width.max(1)) / width as f64;
        let scaled = |v: u32, limit: usize| ((f64::from(v) / scale).round() as usize).min(limit);
        let (left, right) = (scaled(rect.x, width - 1), scaled(rect.x + rect.width, width));
        let (top, bottom) = (scaled(rect.y, height), scaled(rect.y + rect.height, height));
        let right = right.max(left + 1);
        let pixels = (top..bottom).flat_map(|y| &self.pixels[y * width + left..y * width + right]).copied().collect();
        Self { pixels, width: (right - left) as u32, original_width: rect.width, original_height: rect.height }
    }
}

/// Converts an area on the screen to one on the original page, which may be shown cropped, without gaps, rotated or split. Both are fractions from 0 to 1.
#[uniffi::export]
pub fn map_area_to_page(copy: GrayscaleImage, area: EraseArea, region: PageRegion, processing: PageProcessing) -> EraseArea {
    let EraseArea { left, top, right, bottom } = area;
    let mut area = match region {
        PageRegion::Whole => area,
        PageRegion::Left => EraseArea { left: left / 2.0, right: right / 2.0, ..area },
        PageRegion::Right => EraseArea { left: 0.5 + left / 2.0, right: 0.5 + right / 2.0, ..area },
        PageRegion::Rotated => EraseArea { left: top, top: 1.0 - right, right: bottom, bottom: 1.0 - left },
        PageRegion::StackedRightFirst | PageRegion::StackedLeftFirst => {
            let is_below = top + bottom > 1.0;
            let side = if is_below == (region == PageRegion::StackedRightFirst) { 0.0 } else { 0.5 };
            let down = |v: f64| (v * 2.0 - f64::from(u8::from(is_below))).clamp(0.0, 1.0);
            EraseArea { left: side + left / 2.0, top: down(top), right: side + right / 2.0, bottom: down(bottom) }
        }
    };
    let (full_width, full_height) = (copy.original_width, copy.original_height);
    let full_rect = PixelRect { x: 0, y: 0, width: full_width, height: full_height };
    let crop_rect = processing.crop_rect(&copy.cropped(full_rect)).unwrap_or(full_rect);
    if processing.shortens_gaps {
        let rows = rows_without_gaps(&copy.cropped(crop_rect));
        let total: u32 = rows.iter().map(|r| r.end - r.start).sum();
        let with_gaps = |v: f64| {
            let mut left = v * f64::from(total);
            for row in &rows {
                let height = f64::from(row.end - row.start);
                if left <= height {
                    return (f64::from(row.start) + left) / f64::from(crop_rect.height);
                }
                left -= height;
            }
            1.0
        };
        if total > 0 {
            (area.top, area.bottom) = (with_gaps(area.top), with_gaps(area.bottom));
        }
    }
    let to_page_rect = |v: f64, start: u32, size: u32, full: u32| (f64::from(start) + v * f64::from(size)) / f64::from(full.max(1));
    EraseArea {
        left: to_page_rect(area.left, crop_rect.x, crop_rect.width, full_width),
        top: to_page_rect(area.top, crop_rect.y, crop_rect.height, full_height),
        right: to_page_rect(area.right, crop_rect.x, crop_rect.width, full_width),
        bottom: to_page_rect(area.bottom, crop_rect.y, crop_rect.height, full_height),
    }
}

/// Finds the area that the user means by rubbing over `area`, which is in fractions of the page. The whole page if no part is separated from the rest.
#[uniffi::export]
pub fn find_erase_target(copy: GrayscaleImage, area: EraseArea) -> PixelRect {
    let full_rect = PixelRect { x: 0, y: 0, width: copy.original_width, height: copy.original_height };
    let (full_width, full_height) = (copy.original_width, copy.original_height);
    let Some(page) = copy.to_gray().filter(|p| p.width >= 8 && p.height >= 8) else { return full_rect };
    let (height, width) = (page.height, page.width);
    let uniform_rows: Vec<bool> = (0..height).map(|y| is_uniform(page.row(y))).collect();
    let row = |v: f64| ((v * height as f64) as usize).min(height - 1);
    let (first, last) = (row(area.top.min(area.bottom)), row(area.top.max(area.bottom)));
    let scale = f64::from(full_width) / width as f64;
    let to_rect = |(left, top, right, bottom): (usize, usize, usize, usize)| {
        let x = (left as f64 * scale) as u32;
        let y = ((top as f64 * scale) as u32).min(full_height.saturating_sub(1));
        PixelRect { x, y, width: ((right as f64 * scale).ceil() as u32).min(full_width) - x, height: ((bottom as f64 * scale).ceil() as u32).min(full_height) - y }
    };
    let column = |v: f64| ((v * width as f64) as usize).min(width - 1);
    let (left, right) = (column(area.left.min(area.right)), column(area.left.max(area.right)));
    if let Some(overlay) = bordered_overlay(&page, (left, first, right, last)) {
        return to_rect(overlay);
    }
    // The closest content counts if the finger was next to it.
    let closest_content = |y: usize| (0..height).filter(|o| !uniform_rows[*o]).min_by_key(|o| o.abs_diff(y));
    let (Some(first), Some(last)) = (closest_content(first), closest_content(last)) else { return full_rect };

    // At the edge of a box most pixels of a row differ from the next one. Compression blurs the edge, so it may be spread over two rows.
    let row_difference = |y: usize| -> (u32, usize) {
        let (above, below) = (page.row(y - 1), page.row((y + 1).min(height - 1)));
        above.iter().zip(below).fold((0, 0), |(sum, changed_pixels), (a, b)| (sum + u32::from(a.abs_diff(*b)), changed_pixels + usize::from(a.abs_diff(*b) > 14)))
    };
    let differences: Vec<(u32, usize)> = (0..height).map(|y| if y == 0 { (0, 0) } else { row_difference(y) }).collect();
    let is_seam = |y: usize| {
        let (sum, changed_pixels) = differences[y];
        let mut nearby: Vec<u32> = (y.saturating_sub(12)..(y + 13).min(height)).filter(|o| o.abs_diff(y) > 2).map(|o| differences[o].0).collect();
        nearby.sort_unstable();
        let typical = nearby.get(nearby.len() * 3 / 4).copied().unwrap_or(0);
        changed_pixels * 100 > width * 60 && sum > typical * 5 / 2 && sum >= differences[y - 1].0
    };
    let gap = (width / 18).max(8);
    let up_seam = (1..=first).rev().take(width * 3 / 2).find(|y| is_seam(*y));
    let down_seam = (last + 1..height).take(width * 3 / 2).find(|y| is_seam(*y));
    let up_gap = (0..first).rev().find(|y| uniform_rows[y.saturating_sub(gap - 1)..=*y].iter().all(|p| *p)).map(|y| y + 1);
    let down_gap = (last..height).find(|y| uniform_rows[*y..(*y + gap).min(height)].iter().all(|p| *p));
    let edge = |y: usize| page.row(y)[width / 40 + 1];
    // A box has a uniform background up to its edges, so gaps between its lines of text don't end it.
    let box_rows = match (up_seam.unwrap_or(0), down_seam.unwrap_or(height)) {
        (a, b) if (up_seam.is_some() || down_seam.is_some()) && b > a + 4 && edge(a + 2).abs_diff(edge(b - 3)) < 16 && b - a < width * 3 / 2 => Some((a, b)),
        _ => None,
    };
    // If there is something next to the box, it isn't a banner, and the user probably means an isolated logo.
    let is_banner = box_rows.is_some_and(|(a, b)| page.row(a + 2)[width - width / 40 - 2].abs_diff(edge(a + 2)) < 16 && page.row(b - 3)[width - width / 40 - 2].abs_diff(edge(b - 3)) < 16);
    let isolated = if is_banner { None } else { isolated_shape(&page, (left, first, right, last)) };
    let (top, bottom) = box_rows.unwrap_or_else(|| {
        let top = up_gap.unwrap_or(0).max(up_seam.unwrap_or(0));
        let bottom = down_gap.unwrap_or(height).min(down_seam.unwrap_or(height));
        (top, bottom)
    });
    if bottom <= top || (bottom - top) * 10 > height * 9 {
        return isolated.map_or(full_rect, to_rect);
    }
    let is_blank = |x: usize| is_uniform(&(top..bottom).map(|y| page.row(y)[x]).collect::<Vec<_>>());
    let (mut left, mut right) = (0, width);
    if box_rows.is_none() {
        let margin = width / 60 + 1;
        left = (0..width).find(|x| !is_blank(*x)).unwrap_or(0).saturating_sub(margin);
        right = ((0..width).rfind(|x| !is_blank(*x)).unwrap_or(width - 1) + 1 + margin).min(width);
        if (right - left) * 100 > width * 85 {
            (left, right) = (0, width);
        }
    }
    if (left, right) == (0, width)
        && let Some(isolated) = isolated
    {
        return to_rect(isolated);
    }
    to_rect((left, top, right, bottom))
}

/// The bounds of a small isolated shape, such as a logo next to a drawing or in a speech bubble, as left, top, right, bottom.
fn isolated_shape(page: &Gray, (left, top, right, bottom): (usize, usize, usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = (page.width, page.height);
    // The gaps between the letters of a logo are smaller than this.
    let gap = (width / 50).max(4);
    let max_size = width * 45 / 100;
    let pixel = |x: usize, y: usize| page.pixels[y * width + x];
    let is_drawn = |x: usize, y: usize| pixel(x, y).abs_diff(pixel((x + 1).min(width - 1), y)) > 9 || pixel(x, y).abs_diff(pixel(x, (y + 1).min(height - 1))) > 9;
    let has_content = |across: std::ops::Range<usize>, down: std::ops::Range<usize>| down.clone().any(|y| across.clone().any(|x| is_drawn(x, y)));
    let (inset_x, inset_y) = ((right - left) / 4, (bottom - top) / 4);
    let (mut left, mut top, mut right, mut bottom) = (left + inset_x, top + inset_y, (right - inset_x).max(left + inset_x + 1), (bottom - inset_y).max(top + inset_y + 1));
    loop {
        let before = (left, top, right, bottom);
        // The area grows to the outermost content within the gap, but not into the empty space around it.
        let up = top.saturating_sub(gap);
        top = (up..top).find(|y| has_content(left..right, *y..*y + 1)).unwrap_or(top);
        bottom = (bottom..(bottom + gap).min(height)).rfind(|y| has_content(left..right, *y..*y + 1)).map_or(bottom, |y| y + 1);
        let far = left.saturating_sub(gap);
        left = (far..left).find(|x| has_content(*x..*x + 1, top..bottom)).unwrap_or(left);
        right = (right..(right + gap).min(width)).rfind(|x| has_content(*x..*x + 1, top..bottom)).map_or(right, |x| x + 1);
        if right - left > max_size || bottom - top > max_size {
            return None;
        }
        if before == (left, top, right, bottom) {
            break;
        }
    }
    // The user usually rubs over more than a small shape.
    let columns = |x: &usize| has_content(*x..*x + 1, top..bottom);
    let (left, right) = ((left..right).find(columns)?, (left..right).rfind(columns)? + 1);
    let rows = |y: &usize| has_content(left..right, *y..*y + 1);
    let (top, bottom) = ((top..bottom).find(rows)?, (top..bottom).rfind(rows)? + 1);
    (right - left > width / 20 && bottom - top > width / 40).then(|| (left.saturating_sub(2), top.saturating_sub(2), (right + 3).min(width), (bottom + 3).min(height)))
}

/// The bounds of a shape with its own border that covers a drawing, such as a logo with a box, as left, top, right, bottom.
fn bordered_overlay(page: &Gray, (left, top, right, bottom): (usize, usize, usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = (page.width, page.height);
    if (right - left) * 100 > width * 60 {
        return None;
    }
    // The user usually rubs over more than a small shape.
    let (inset_x, inset_y) = ((right - left) / 4, (bottom - top) / 4);
    let (left, top, right, bottom) = (left + inset_x, top + inset_y, right - inset_x, bottom - inset_y);
    let pixel = |x: usize, y: usize| page.pixels[y * width + x];
    let is_line = |marks: usize, count: usize| marks * 100 >= count.max(1) * 85;
    let is_vertical_edge = |x: usize, (top, bottom): (usize, usize)| is_line((top..bottom).filter(|y| pixel(x, *y).abs_diff(pixel(x - 1, *y)) > 16).count(), bottom - top);
    let is_horizontal_edge = |y: usize, (left, right): (usize, usize)| is_line((left..right).filter(|x| pixel(*x, y).abs_diff(pixel(*x, y - 1)) > 16).count(), right - left);
    let max_distance = width * 2 / 5;
    // Searches from the center to the first line, and to its outer side if the line is thick.
    let edge_before = |from: usize, is_edge: &dyn Fn(usize) -> bool| {
        let first = (1..=from).rev().take(max_distance).find(|v| is_edge(*v))?;
        (first.saturating_sub(5).max(1)..=first).find(|v| is_edge(*v))
    };
    let edge_after = |from: usize, end: usize, is_edge: &dyn Fn(usize) -> bool| {
        let first = (from..end).take(max_distance).find(|v| is_edge(*v))?;
        (first..(first + 6).min(end)).rfind(|v| is_edge(*v))
    };
    // An edge close to the finger can also be a stroke of a letter. So each edge has to span the full distance between the edges next to it.
    let find_box = |middle_x: usize, middle_y: usize| {
        let (mut columns, mut rows) = ((left, right + 1), (0, 0));
        for _ in 0..4 {
            let new_rows = (edge_before(middle_y, &|y| is_horizontal_edge(y, columns))?, edge_after(middle_y + 1, height, &|y| is_horizontal_edge(y, columns))?);
            let new_columns = (edge_before(middle_x, &|x| is_vertical_edge(x, new_rows))?, edge_after(middle_x + 1, width, &|x| is_vertical_edge(x, new_rows))?);
            let is_same = (new_columns, new_rows) == (columns, rows);
            (columns, rows) = (new_columns, new_rows);
            if is_same {
                break;
            }
        }
        let ((left, right), (top, bottom)) = (columns, rows);
        (right - left > width / 20 && bottom - top > width / 40 && (right - left) * 100 < width * 85).then_some((left, top, right, bottom))
    };
    // The finger may be slightly beside its target, so the smallest shape close to it is chosen.
    let (middle_x, middle_y, reach) = ((left + right) / 2, (top + bottom) / 2, width / 40);
    let starts = [middle_y, middle_y.saturating_sub(reach), middle_y + reach, middle_y.saturating_sub(reach * 2), middle_y + reach * 2];
    starts.into_iter().filter(|y| (1..height - 1).contains(y)).filter_map(|y| find_box(middle_x, y)).min_by_key(|(left, top, right, bottom)| (right - left) * (bottom - top))
}

#[uniffi::export]
impl Vendetta {
    /// Whether to show the hint about the gesture for erasing. True only at the first call, and only if the user hasn't hidden anything yet.
    pub fn should_show_erase_hint(&self) -> Result<bool> {
        if self.demo || self.store.setting(HINT_SHOWN_KEY)?.is_some() {
            return Ok(false);
        }
        self.store.set_setting(HINT_SHOWN_KEY, Some("true"))?;
        Ok(self.store.hidden_pages()?.is_empty())
    }
    /// `can_inpaint` is true if there is an `Inpainter` for logos that cover a drawing.
    pub fn create_page_eraser(&self, can_inpaint: bool) -> Result<Arc<PageEraser>> {
        let patterns = self.store.hidden_pages()?.into_iter().map(|h| (h.hash, Pattern::from_bytes(&h.pattern))).collect();
        Ok(Arc::new(PageEraser::from_patterns(patterns, can_inpaint)))
    }
    /// Whether a hidden pattern can be removed from this page. It stays if it covers a drawing and can't be inpainted.
    pub fn can_erase(&self, hash: &ImageHash, copy: GrayscaleImage, can_inpaint: bool) -> Result<bool> {
        let patterns = self.store.hidden_pages()?.into_iter().filter(|h| h.hash == *hash).map(|h| (h.hash, Pattern::from_bytes(&h.pattern))).collect();
        Ok(PageEraser::from_patterns(patterns, can_inpaint).erase(copy, vec![]).is_some())
    }
    /// Hides a part of a page on all pages from now on. `thumbnail` is its thumbnail as JPEG. Returns its hash, or None if it contains too few
    /// details to be recognized.
    pub fn hide_page_region(&self, copy: GrayscaleImage, area: PixelRect, thumbnail: Vec<u8>) -> Result<Option<ImageHash>> {
        let page_width = copy.original_width;
        let scale = f64::from(copy.width) / f64::from(page_width.max(1));
        let Some(page) = copy.to_gray() else { return Ok(None) };
        let to_copy = |v: u32, limit: usize| ((f64::from(v) * scale).round() as usize).min(limit);
        let (x, y) = (to_copy(area.x, page.width), to_copy(area.y, page.height));
        let (width, height) = (to_copy(area.x + area.width, page.width) - x, to_copy(area.y + area.height, page.height) - y);
        if width == 0 || height == 0 {
            return Ok(None);
        }
        let Some(pattern) = Pattern::new(&page, page_width, (x, y, width, height)) else { return Ok(None) };
        let hash = ImageHash::from_gray(pattern.image(), f64::from(area.width) / f64::from(area.height));
        self.store.add_hidden_page(&HiddenPage { hash: hash.clone(), thumbnail, pattern: pattern.to_bytes() }, now())?;
        Ok(Some(hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    const WIDTH: usize = 200;

    /// A random image of rectangles that depends on `seed` and resembles a drawing.
    fn drawing(height: usize, seed: usize) -> Gray {
        let random = |i: usize, max: usize| ((i * 7919 + seed * 104_729).wrapping_mul(2_654_435_761) >> 11) % max;
        let mut pixels = vec![(90 + random(1, 80)) as u8; WIDTH * height];
        for i in 0..height / 3 {
            let (x, y, w, h, shade) = (random(i * 5 + 2, WIDTH), random(i * 5 + 3, height), 4 + random(i * 5 + 4, 40), 3 + random(i * 5 + 5, 20), random(i * 5 + 6, 256) as u8);
            for y in y..(y + h).min(height) {
                pixels[y * WIDTH + x..y * WIDTH + (x + w).min(WIDTH)].fill(shade);
            }
        }
        Gray::new(pixels, WIDTH).unwrap()
    }
    fn stacked(parts: &[&Gray]) -> Gray {
        Gray::new(parts.iter().flat_map(|p| p.pixels.clone()).collect(), WIDTH).unwrap()
    }
    /// The page is five times as large as its copy.
    fn copy(page: &Gray) -> GrayscaleImage {
        GrayscaleImage { pixels: page.pixels.clone(), width: page.width as u32, original_width: page.width as u32 * 5, original_height: page.height as u32 * 5 }
    }
    fn is_close(a: u32, b: usize) -> bool {
        a.abs_diff(b as u32) <= 12
    }

    struct Hidden {
        fixture: Fixture,
        banner: Gray,
        hash: ImageHash,
    }
    /// A fixture with a banner that was hidden on a page below a drawing.
    fn hidden() -> Hidden {
        let (fixture, banner) = (Fixture::new(), drawing(60, 1));
        let page = stacked(&[&drawing(150, 2), &banner, &drawing(100, 3)]);
        let frame = PixelRect { x: 0, y: 750, width: 1000, height: 300 };
        let hash = fixture.open().hide_page_region(copy(&page), frame, vec![1]).unwrap().unwrap();
        Hidden { fixture, banner, hash }
    }

    #[test]
    fn areas_on_the_screen_are_mapped_to_the_page() {
        // A border of 20 on every side, and a gap of 100 in the middle.
        let pixels = (0..300usize).flat_map(|y| (0..120usize).map(move |x| {
            let is_drawn = (20..100).contains(&x) && (20..280).contains(&y) && !(100..200).contains(&y);
            if is_drawn && (x + y) % 2 == 0 { 0 } else { 255 }
        })).collect::<Vec<u8>>();
        let copy = || GrayscaleImage { pixels: pixels.clone(), width: 120, original_width: 240, original_height: 600 };
        let area = |left, top, right, bottom| EraseArea { left, top, right, bottom };
        let is_near = |a: EraseArea, b: EraseArea| [(a.left, b.left), (a.top, b.top), (a.right, b.right), (a.bottom, b.bottom)].iter().all(|(a, b)| (a - b).abs() < 0.02);
        let processing = |crops, shortens_gaps| PageProcessing { crops, shortens_gaps, ..Default::default() };
        let full_area = area(0.0, 0.0, 1.0, 1.0);
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, processing(false, false)), full_area));
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, processing(true, true)), area(20.0 / 120.0, 20.0 / 300.0, 100.0 / 120.0, 280.0 / 300.0)));
        let sides = PageProcessing { crops: true, crops_sides_only: true, ..Default::default() };
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, sides), area(20.0 / 120.0, 0.0, 100.0 / 120.0, 1.0)), "only the sides were cropped");
        // An area below the removed gap.
        let mapped = map_area_to_page(copy(), area(0.0, 0.9, 1.0, 0.95), PageRegion::Whole, processing(true, true));
        assert!(mapped.top > 0.75 && mapped.bottom < 0.94, "{mapped:?}");
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::Right, processing(false, false)), area(0.6, 0.1, 0.7, 0.3)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::Rotated, processing(false, false)), area(0.1, 0.6, 0.3, 0.8)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::StackedRightFirst, processing(false, false)), area(0.6, 0.2, 0.7, 0.6)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.6, 0.4, 0.8), PageRegion::StackedRightFirst, processing(false, false)), area(0.1, 0.2, 0.2, 0.6)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::StackedLeftFirst, processing(false, false)), area(0.1, 0.2, 0.2, 0.6)));
    }

    #[test]
    fn a_hidden_banner_is_removed_from_other_pages() {
        let hidden = hidden();
        let eraser = hidden.fixture.open().create_page_eraser(false).unwrap();
        let page = stacked(&[&drawing(220, 4), &hidden.banner, &drawing(80, 5)]);
        let erased = eraser.erase(copy(&page), vec![]).unwrap();
        let [above, below] = erased.kept_rows[..] else { panic!("{:?}", erased.kept_rows) };
        assert!(above.start == 0 && is_close(above.end, 1100) && is_close(below.start, 1400) && below.end == 1800, "{:?}", erased.kept_rows);
        assert!(!erased.is_empty && erased.filled_rects.is_empty());
        assert_eq!(erased.matches, [hidden.hash]);
        assert_eq!(eraser.erase(copy(&drawing(400, 6)), vec![]), None, "pages without the banner don't change");
    }

    #[test]
    fn a_page_with_small_letters_is_hidden_completely() {
        // The stored pattern has a lower resolution, at which the letters are gray.
        let image = drawing(125, 7);
        let page = Gray { pixels: (0..400 * 600).map(|i| {
            let (x, y) = (i % 400, i / 400);
            let is_letter = (300..500).contains(&y) && (x / 2 + y / 2) % 2 == 0;
            if y < 250 { image.pixels[y / 2 * WIDTH + x / 2] } else if is_letter { 222 } else { 255 }
        }).collect(), width: 400, height: 600 };
        let fixture = Fixture::new();
        fixture.open().hide_page_region(copy(&page), PixelRect { x: 0, y: 0, width: 2000, height: 3000 }, vec![1]).unwrap().unwrap();
        assert!(fixture.open().create_page_eraser(false).unwrap().erase(copy(&page), vec![]).unwrap().is_empty);
    }

    /// Three panels at the same places on every page, with different shades and shapes.
    fn page_with_panels(seed: usize) -> Gray {
        let random = |i: usize, max: usize| ((i * 7919 + seed * 104_729).wrapping_mul(2_654_435_761) >> 11) % max;
        let mut page = Gray { pixels: vec![255; WIDTH * 300], width: WIDTH, height: 300 };
        let mut fill = |x: usize, y: usize, w: usize, h: usize, shade: usize| (y..y + h).for_each(|y| page.pixels[y * WIDTH + x..y * WIDTH + x + w].fill(shade as u8));
        for panel in 0..3 {
            let top = 5 + panel * 98;
            fill(5, top, 190, 90, 0);
            fill(7, top + 2, 186, 86, 120 + random(panel, 100));
            for i in (0..12).map(|i| 10 + (panel * 12 + i) * 5) {
                fill(10 + random(i, 160), top + 5 + random(i + 1, 60), 6 + random(i + 2, 14), 6 + random(i + 3, 14), random(i + 4, 256));
            }
        }
        page
    }

    #[test]
    fn a_page_with_the_same_panel_borders_stays() {
        let fixture = Fixture::new();
        fixture.open().hide_page_region(copy(&page_with_panels(1)), PixelRect { x: 0, y: 0, width: 1000, height: 1500 }, vec![1]).unwrap().unwrap();
        let eraser = fixture.open().create_page_eraser(false).unwrap();
        assert!(eraser.erase(copy(&page_with_panels(1)), vec![]).unwrap().is_empty);
        let hidden: Vec<_> = (2..30).filter(|seed| eraser.erase(copy(&page_with_panels(*seed)), vec![]).is_some()).collect();
        assert!(hidden.is_empty(), "{hidden:?}");
    }

    #[test]
    fn extreme_sizes_are_handled() {
        // An extremely narrow pattern from a manipulated backup.
        let narrow = Gray { pixels: vec![0; 40_000], width: 8, height: 5000 };
        let mut packed = Pattern::new(&drawing(300, 1), 1000, (0, 0, 200, 300)).unwrap().to_bytes();
        assert!(Pattern::from_bytes(&packed).is_some());
        packed.truncate(11);
        packed[1..3].copy_from_slice(&8u16.to_le_bytes());
        let mut encoder = flate2::write::DeflateEncoder::new(packed, flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &narrow.pixels).unwrap();
        assert!(Pattern::from_bytes(&encoder.finish().unwrap()).is_none());

        let hidden = hidden();
        let eraser = hidden.fixture.open().create_page_eraser(false).unwrap();
        assert_eq!(eraser.erase(GrayscaleImage { pixels: vec![9; 21 * 20_000], width: 21, original_width: 21, original_height: 20_000 }, vec![]), None);
        // A whole chapter in one image, so light that its sums overflow.
        let long = Gray { pixels: vec![255; WIDTH * 19_000], width: WIDTH, height: 19_000 };
        let erased = eraser.erase(copy(&stacked(&[&long, &hidden.banner, &drawing(100, 3)])), vec![]).unwrap();
        assert!(is_close(erased.kept_rows[1].start, 95_300), "{:?}", erased.kept_rows);
        let line = GrayscaleImage { pixels: (0..20).map(|y| if y < 10 { 0 } else { 255 }).collect(), width: 1, original_width: 1, original_height: 20 };
        assert_eq!(find_erase_target(line, EraseArea { left: 0.0, top: 0.4, right: 1.0, bottom: 0.6 }).height, 20);
    }

    #[test]
    fn a_logo_is_found_at_other_sizes() {
        // Scaled up by nearest pixels, the drawing has edges and corners like a real one.
        let sharp = |height, seed| drawing(height, seed).resized(400, height * 2);
        let page = |logo: &Gray, x: usize, seed| {
            let mut page = Gray { pixels: vec![255; 400 * 600], width: 400, height: 600 };
            page.pixels[..400 * 240].copy_from_slice(&sharp(120, seed).pixels);
            for y in 0..logo.height {
                page.pixels[(300 + y) * 400 + x..][..logo.width].copy_from_slice(logo.row(y));
            }
            page
        };
        // Random shapes that resemble letters.
        let letters = |seed: usize| Gray { pixels: (0..160 * 200).map(|i| {
            let is_dark = |x: usize, y: usize| ((x * 7919 + y * 6007 + seed * 104_729).wrapping_mul(2_654_435_761) >> 13) % 5 < 2;
            if is_dark(i % 200 / 9, i / 200 / 9) { 30 } else { 245 }
        }).collect(), width: 200, height: 160 };
        let logo = letters(1);
        let fixture = Fixture::new();
        fixture.open().hide_page_region(copy(&page(&logo, 100, 2)), PixelRect { x: 500, y: 1500, width: 1000, height: 800 }, vec![1]).unwrap().unwrap();
        let eraser = fixture.open().create_page_eraser(false).unwrap();
        for (percent, seed) in [(60, 4), (75, 5), (90, 6), (120, 7), (140, 8)] {
            let erased = eraser.erase(copy(&page(&logo.resized(200 * percent / 100, 160 * percent / 100), 60, seed)), vec![]);
            assert!(erased.is_some_and(|c| c.matches.len() == 1), "{percent} %");
        }
        for seed in 20..26 {
            assert_eq!(eraser.erase(copy(&page(&letters(seed), 60, seed)), vec![]), None, "{seed}");
        }
    }

    #[test]
    fn a_banner_is_found_if_it_is_paler_smaller_or_cut_off() {
        let hidden = hidden();
        let eraser = hidden.fixture.open().create_page_eraser(false).unwrap();
        let page = stacked(&[&drawing(220, 4), &hidden.banner, &drawing(80, 5)]);
        let paler = Gray { pixels: page.pixels.iter().map(|v| v / 2 + 100).collect(), ..page.clone() };
        assert_eq!(eraser.erase(copy(&paler), vec![]).unwrap().kept_rows.len(), 2);
        let small = GrayscaleImage { original_width: 720, original_height: 1296, ..copy(&page.resized(180, 324)) };
        let rows = eraser.erase(small, vec![]).unwrap().kept_rows;
        assert!(is_close(rows[0].end, 792) && is_close(rows[1].start, 1008), "{rows:?}");
        let half = stacked(&[&drawing(220, 4), &hidden.banner.cropped(0, 0, WIDTH, 35)]);
        let rows = eraser.erase(copy(&half), vec![]).unwrap().kept_rows;
        assert!(rows.len() == 1 && is_close(rows[0].end, 1100), "{rows:?}");
        // A narrow rest on the next page is only recognized with the partial match of the previous page.
        let PartialMatch { is_on_previous_page: false, height, .. } = eraser.erase(copy(&half), vec![]).unwrap().partial_matches[0] else { panic!() };
        assert!((height - 0.125).abs() < 0.02, "{height}");
        let page = stacked(&[&drawing(220, 4), &hidden.banner.cropped(0, 0, WIDTH, 50)]);
        let partial_matches = eraser.erase(copy(&page), vec![]).unwrap().partial_matches;
        let next_page = stacked(&[&hidden.banner.cropped(0, 50, WIDTH, 10), &drawing(220, 7)]);
        assert_eq!(eraser.erase(copy(&next_page), vec![]), None);
        let on_previous_page = |mut all: Vec<PartialMatch>| { all[0].is_on_previous_page = true; all };
        assert!(is_close(eraser.erase(copy(&next_page), partial_matches.clone()).unwrap().kept_rows[0].start, 50));
        assert_eq!(eraser.erase(copy(&drawing(230, 8)), partial_matches.clone()), None, "other content");
        assert_eq!(eraser.erase(copy(&next_page), on_previous_page(partial_matches)), None, "at the wrong edge");
        let rest = stacked(&[&hidden.banner.cropped(0, 35, WIDTH, 25), &drawing(220, 4)]);
        assert!(is_close(eraser.erase(copy(&rest), vec![]).unwrap().kept_rows[0].start, 125));
    }

    #[test]
    fn a_page_with_only_a_banner_is_empty() {
        let hidden = hidden();
        let eraser = hidden.fixture.open().create_page_eraser(false).unwrap();
        assert!(eraser.erase(copy(&hidden.banner), vec![]).unwrap().is_empty);
        let margin = Gray::new(vec![255; WIDTH * 40], WIDTH).unwrap();
        assert!(eraser.erase(copy(&stacked(&[&margin, &hidden.banner, &margin])), vec![]).unwrap().is_empty);
    }

    fn uniform(height: usize, shade: u8) -> Gray {
        Gray::new(vec![shade; WIDTH * height], WIDTH).unwrap()
    }
    /// Two drawings with an empty area of a uniform color between them.
    fn with_gap(seed: usize) -> Gray {
        let mut page = stacked(&[&drawing(120, seed), &uniform(100, 240), &drawing(80, seed + 1)]);
        for y in 120..220 {
            page.pixels[y * WIDTH..y * WIDTH + 12].fill(30);
        }
        page
    }

    #[test]
    fn a_logo_is_only_covered_on_a_plain_background() {
        let fixture = Fixture::new();
        let logo = drawing(200, 7).resized(70, 40);
        let with_logo = |mut page: Gray, x: usize, y: usize| {
            for line in 0..logo.height {
                page.pixels[(y + line) * WIDTH + x..(y + line) * WIDTH + x + logo.width].copy_from_slice(logo.row(line));
            }
            page
        };
        let core = fixture.open();
        let frame = PixelRect { x: 100, y: 200, width: 350, height: 200 };
        let first = with_logo(drawing(300, 8), 20, 40);
        let hash = core.hide_page_region(copy(&first), frame, vec![]).unwrap().unwrap();
        let eraser = core.create_page_eraser(false).unwrap();
        let erased = eraser.erase(copy(&with_logo(with_gap(9), 90, 150)), vec![]).unwrap();
        assert_eq!((erased.kept_rows, erased.matches), (vec![RowRange { start: 0, end: 1500 }], vec![hash.clone()]));
        let [filled] = erased.filled_rects[..] else { panic!("{:?}", erased.filled_rects) };
        assert!(is_close(filled.x, 450) && is_close(filled.y, 750) && is_close(filled.x + filled.width, 800), "{filled:?}");
        // Above a drawing and above its end.
        for (x, y) in [(90, 40), (90, 100), (4, 150)] {
            assert_eq!(eraser.erase(copy(&with_logo(with_gap(9), x, y)), vec![]), None, "{x} {y}");
        }
        // Above a word that sticks out of the logo by different amounts.
        for out in [2, 3, 12] {
            let mut page = with_gap(9);
            for x in (100..150).step_by(6) {
                for y in 180..190 + out {
                    page.pixels[y * WIDTH + x..y * WIDTH + x + 3].fill(0);
                }
            }
            assert_eq!(eraser.erase(copy(&with_logo(page, 90, 150)), vec![]), None, "{out}");
        }
        assert!(!core.can_erase(&hash, copy(&first), false).unwrap());
        assert!(core.can_erase(&hash, copy(&with_logo(with_gap(9), 90, 150)), false).unwrap());
        // With inpainting the logo can be removed. The rest of the page doesn't change until then.
        assert!(core.can_erase(&hash, copy(&first), true).unwrap());
        let erased = core.create_page_eraser(true).unwrap().erase(copy(&with_logo(with_gap(9), 90, 40)), vec![]).unwrap();
        let [inpainted] = erased.inpainted_rects[..] else { panic!("{:?}", erased.inpainted_rects) };
        assert!(inpainted.x < 450 && inpainted.y < 200 && inpainted.x + inpainted.width > 800 && inpainted.y + inpainted.height > 400 && inpainted.width < 420, "{inpainted:?}");
        assert!(!erased.has_removals && !erased.is_empty && erased.cache_key != erased.inpainted_cache_key, "{erased:?}");
        // The rows are removed if the logo is alone between two drawings.
        let erased = eraser.erase(copy(&with_logo(stacked(&[&drawing(120, 3), &uniform(100, 240), &drawing(80, 4)]), 90, 150)), vec![]).unwrap();
        assert!(erased.filled_rects.is_empty() && erased.kept_rows.len() == 2, "{erased:?}");
    }

    #[test]
    fn only_exact_matches_are_inpainted() {
        let page = drawing(300, 3);
        let found_match = |is_exact| Match { left: 0.2, top: 0.5, right: 0.6, bottom: 0.7, has_extra_content: false, is_exact };
        for (is_exact, count) in [(true, 1), (false, 0)] {
            let mut plan = ErasePlan { inpainted_rects: Some(vec![]), ..ErasePlan::new(&page, (1000, 1500)) };
            assert_eq!(plan.remove(found_match(is_exact)), is_exact);
            assert_eq!(plan.inpainted_rects.map(|p| p.len()), Some(count));
        }
    }

    #[test]
    fn a_transparent_logo_is_found() {
        let fixture = Fixture::new();
        // Shapes without a box and with some transparency.
        let ink = Gray::new((0..80 * 40usize).map(|i| ((i % 80 / 3 * 31 + i / 80 / 3 * 17) * 2_654_435_761 >> 9) as u8).collect(), 80).unwrap();
        let is_ink = |x: usize, y: usize| (x / 10 + y / 10) % 2 == 0;
        let with_logo = |mut page: Gray, x: usize, y: usize| {
            for line in 0..ink.height {
                for (i, shade) in ink.row(line).iter().enumerate().filter(|(i, _)| is_ink(*i, line)) {
                    let here = &mut page.pixels[(y + line) * WIDTH + x + i];
                    *here = ((u32::from(*here) * 2 + u32::from(*shade) * 8) / 10) as u8;
                }
            }
            page.resized(400, 600)
        };
        let copy = |page: &Gray| GrayscaleImage { original_width: 1000, original_height: 1500, ..copy(page) };
        let frame = PixelRect { x: 100, y: 200, width: 400, height: 200 };
        fixture.open().hide_page_region(copy(&with_logo(drawing(300, 8), 20, 40)), frame, vec![]).unwrap().unwrap();
        let patterns: Vec<_> = fixture.open().store.hidden_pages().unwrap().iter().filter_map(|h| Pattern::from_bytes(&h.pattern)).collect();
        for seed in [9, 11, 12] {
            let page = with_logo(drawing(300, seed), 90, 170);
            let matches = patterns[0].find_matches(&ImagePyramid::new(page.clone(), 1000), &[], false);
            let [found_match] = matches[..] else { panic!("{seed} {matches:?}") };
            assert!((found_match.left - 0.45).abs() < 0.02 && (found_match.top - 0.85).abs() < 0.02, "{seed} {found_match:?}");
            assert_eq!(fixture.open().create_page_eraser(false).unwrap().erase(copy(&page), vec![]), None, "the logo stays on a drawing");
        }
        for seed in 20..30 {
            assert_eq!(patterns[0].find_matches(&ImagePyramid::new(drawing(300, seed).resized(400, 600), 1000), &[], false), [], "{seed}");
        }
    }
    #[test]
    fn smooth_fill_blends_the_colors_at_both_sides() {
        // Black on the left, a color on the right, and no pixels above or below.
        let page: Vec<u8> = (0..3).flat_map(|_| [[0, 0, 0, 255], [9; 4], [9; 4], [9; 4], [200, 100, 50, 255]].concat()).collect();
        let filled = smooth_fill(page.clone(), 5, PixelRect { x: 1, y: 0, width: 3, height: 3 });
        let row = |c: usize| (0..5).map(|x| filled[20 + x * 4 + c]).collect::<Vec<_>>();
        assert_eq!((row(0), row(1), row(3)), (vec![0, 20, 100, 180, 200], vec![0, 10, 50, 90, 100], vec![255, 9, 9, 9, 255]));
        assert_eq!(smooth_fill(page.clone(), 5, PixelRect { x: 3, y: 0, width: 3, height: 3 }), page);
    }
    #[test]
    fn an_area_without_content_cannot_be_hidden() {
        let core = Fixture::new().open();
        let page = stacked(&[&drawing(100, 1), &Gray::new(vec![250; WIDTH * 80], WIDTH).unwrap()]);
        assert_eq!(core.hide_page_region(copy(&page), PixelRect { x: 0, y: 520, width: 1000, height: 300 }, vec![]).unwrap(), None);
        assert_eq!(core.hide_page_region(copy(&page), PixelRect { x: 0, y: 0, width: 0, height: 0 }, vec![]).unwrap(), None);
        assert!(core.hidden_pages().unwrap().is_empty());
    }

    #[test]
    fn the_erase_hint_is_shown_once() {
        let fixture = Fixture::new();
        assert!(fixture.open().should_show_erase_hint().unwrap());
        assert!(!fixture.open().should_show_erase_hint().unwrap());
        assert!(!hidden().fixture.open().should_show_erase_hint().unwrap(), "the user has already hidden something");
    }

    #[test]
    fn hidden_pages_of_old_versions_still_match() {
        let fixture = Fixture::new();
        let page = drawing(300, 1);
        let hash = ImageHash::from_gray(&page, 1000.0 / 1500.0);
        fixture.open().store.add_hidden_page(&HiddenPage { hash: hash.clone(), thumbnail: vec![], pattern: vec![] }, 1).unwrap();
        let eraser = fixture.open().create_page_eraser(false).unwrap();
        let erased = eraser.erase(copy(&page), vec![]).unwrap();
        assert!(erased.is_empty);
        assert_eq!(erased.matches, [hash]);
        assert_eq!(eraser.erase(copy(&drawing(300, 2)), vec![]), None);
    }

    #[test]
    fn hidden_pages_can_be_removed_and_restored_from_a_backup() {
        let hidden = hidden();
        let core = hidden.fixture.open();
        let tables = core.store.export_tables().unwrap();
        core.unhide_page(hidden.hash).unwrap();
        assert!(core.hidden_pages().unwrap().is_empty());
        assert_eq!(core.create_page_eraser(false).unwrap().erase(copy(&hidden.banner), vec![]), None);
        core.store.import_tables(&tables, |_| true).unwrap();
        assert!(core.create_page_eraser(false).unwrap().erase(copy(&hidden.banner), vec![]).unwrap().is_empty, "restored from a backup");
        let old: HiddenPage = serde_json::from_str(r#"{"look":{"bits":[1],"aspect":1.0},"picture":"AQ=="}"#).unwrap();
        assert!(old.pattern.is_empty(), "from an old version");
    }

    #[test]
    fn the_erase_target_is_the_separate_part_below_the_finger() {
        let white = |height: usize| Gray::new(vec![255; WIDTH * height], WIDTH).unwrap();
        let rubbed = |top: f64, bottom: f64| EraseArea { left: 0.2, top, right: 0.8, bottom };
        // Between two gaps.
        let page = stacked(&[&drawing(100, 1), &white(30), &drawing(50, 2), &white(30), &drawing(90, 3)]);
        let frame = find_erase_target(copy(&page), rubbed(0.47, 0.52));
        assert!(is_close(frame.y, 650) && is_close(frame.y + frame.height, 900) && frame.width == 1000, "{frame:?}");
        // Between two edges across the full width.
        let dark = Gray::new((0..WIDTH * 50).map(|i| if i % 9 == 0 && (WIDTH * 20..WIDTH * 28).contains(&i) { 250 } else { 10 }).collect(), WIDTH).unwrap();
        let light = |seed| Gray { pixels: drawing(100, seed).pixels.iter().map(|v| 128 + v / 2).collect(), width: WIDTH, height: 100 };
        let page = stacked(&[&light(4), &dark, &light(5)]);
        let frame = find_erase_target(copy(&page), rubbed(0.48, 0.5));
        assert!(is_close(frame.y, 500) && is_close(frame.y + frame.height, 750), "{frame:?}");
        // A box with a border above a drawing, also if the finger was partly below it.
        let mut page = drawing(300, 6);
        for (inset, shade) in [(0, 250), (2, 30)] {
            for y in 200 + inset..240 - inset {
                page.pixels[y * WIDTH + 110 + inset..y * WIDTH + 180 - inset].fill(shade);
            }
        }
        for y in [0.7, 0.75, 0.795] {
            let frame = find_erase_target(copy(&page), EraseArea { left: 0.6, top: y, right: 0.88, bottom: y + 0.01 });
            assert!(is_close(frame.x, 550) && is_close(frame.x + frame.width, 900) && is_close(frame.y, 1000) && is_close(frame.y + frame.height, 1200), "{y} {frame:?}");
        }
        // An isolated logo next to a drawing.
        let mut page = with_gap(9);
        for y in 160..185 {
            for x in 90..150 {
                page.pixels[y * WIDTH + x] = ((x / 3 * 31 + y / 3 * 17) * 2_654_435_761 >> 9) as u8 / 2;
            }
        }
        let frame = find_erase_target(copy(&page), EraseArea { left: 0.5, top: 0.55, right: 0.72, bottom: 0.57 });
        assert!(is_close(frame.x, 445) && is_close(frame.x + frame.width, 755) && is_close(frame.y, 795) && is_close(frame.y + frame.height, 930), "{frame:?}");
        // Nothing separates a part from the rest.
        let even = Gray::new((0..WIDTH * 90).map(|i| (i % WIDTH * 37 % 200) as u8).collect(), WIDTH).unwrap();
        let frame = find_erase_target(copy(&even), rubbed(0.4, 0.6));
        assert_eq!((frame.y, frame.width, frame.height), (0, 1000, 450));
    }
}
