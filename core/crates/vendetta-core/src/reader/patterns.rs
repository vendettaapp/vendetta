//! Finds a hidden pattern, such as a banner, on other pages, even if it is compressed differently, scaled, brighter or cut off by the edge
//! of the page.

use std::io::{Read, Write};
use std::sync::OnceLock;

use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};

use super::grayscale::Gray;
use super::keypoints::Hint;

/// The widths at which pages are compared, from coarse to fine.
const LEVEL_WIDTHS: [usize; 5] = [25, 50, 100, 200, 400];
/// The maximum height ratio of a page. A chapter in a single image has a ratio of about 100.
pub(super) const MAX_HEIGHT_RATIO: usize = 200;
/// Larger patterns are scaled down to this number of pixels.
const MAX_PATTERN_PIXELS: f64 = 40_000.0;

/// A pattern to search for: a small grayscale copy of what the user has hidden.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pattern {
    image: Gray,
    /// The width of the pattern as a fraction of that of its original page.
    relative_width: f64,
    /// The width of the original page in pixels.
    page_width: u32,
}

/// The position of a pattern on a page. All values are fractions of the width of the page, and it may extend beyond the top and bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Match {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    /// The area contains something that isn't part of the pattern, such as a word that ends below a logo.
    pub has_extra_content: bool,
    /// Details such as letters match, too, and not only a line that many images contain.
    pub is_exact: bool,
}

/// A page at all widths of `LEVEL_WIDTHS`, scaled when needed.
pub(super) struct ImagePyramid {
    page: Gray,
    page_width: u32,
    levels: [OnceLock<Gray>; LEVEL_WIDTHS.len()],
    integral_image: OnceLock<IntegralImage>,
    contrast: [OnceLock<Gray>; LEVEL_WIDTHS.len()],
}

/// The summed-area table of a page, for quick sums over any rectangle. The sums overflow in a very long image, but the differences between
/// them are still correct.
struct IntegralImage {
    page: Gray,
    sums: Vec<u32>,
    squares: Vec<u64>,
}

impl IntegralImage {
    fn new(page: Gray) -> Self {
        let line = page.width + 1;
        let (mut sums, mut squares) = (vec![0u32; line * (page.height + 1)], vec![0u64; line * (page.height + 1)]);
        for y in 0..page.height {
            let (mut sum, mut square) = (0u32, 0u64);
            for (x, v) in page.row(y).iter().enumerate() {
                sum = sum.wrapping_add(u32::from(*v));
                square += u64::from(*v) * u64::from(*v);
                sums[(y + 1) * line + x + 1] = sums[y * line + x + 1].wrapping_add(sum);
                squares[(y + 1) * line + x + 1] = squares[y * line + x + 1] + square;
            }
        }
        Self { page, sums, squares }
    }
}

impl ImagePyramid {
    pub fn new(page: Gray, page_width: u32) -> Self {
        Self { page, page_width, levels: Default::default(), integral_image: OnceLock::new(), contrast: Default::default() }
    }
    /// The page at the finest level.
    pub fn full(&self) -> &Gray {
        self.level(LEVEL_WIDTHS.len() - 1)
    }
    fn local_contrast(&self, level: usize) -> &Gray {
        self.contrast[level].get_or_init(|| self.level(level).local_contrast())
    }
    fn level(&self, level: usize) -> &Gray {
        let page = &self.page;
        self.levels[level].get_or_init(|| {
            let width = LEVEL_WIDTHS[level];
            page.resized(width, (page.height * width).div_ceil(page.width))
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    /// The scale relative to the original size of the pattern.
    scale: f64,
    /// The position as a fraction of the width of the page.
    x: f64,
    y: f64,
    correlation: f64,
    /// The scale before the refinement, which must not move far away from it.
    initial_scale: f64,
}

impl Pattern {
    /// Creates a pattern from an area of `page`, a small copy of the page. None if the area has too few details to be recognized.
    pub fn new(page: &Gray, page_width: u32, (x, y, width, height): (usize, usize, usize, usize)) -> Option<Self> {
        let whole = page.cropped(x, y, width, height);
        let scale = (MAX_PATTERN_PIXELS / (width * height) as f64).sqrt().min(1.0);
        let image = whole.resized((width as f64 * scale).round() as usize, (height as f64 * scale).round() as usize);
        let pattern = Self { image, relative_width: width as f64 / page.width as f64, page_width };
        // Many pages contain one or two lines of a gradient.
        (pattern.image.width >= 8 && pattern.image.height >= 6 && pattern.image.contrast() > 6.0 && pattern.textured_parts().len() > 2).then_some(pattern)
    }

    pub fn image(&self) -> &Gray {
        &self.image
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend((self.image.width as u16).to_le_bytes());
        bytes.extend((self.relative_width as f32).to_le_bytes());
        bytes.extend(self.page_width.to_le_bytes());
        let mut encoder = DeflateEncoder::new(bytes, Compression::default());
        // Writing to memory doesn't fail.
        let _ = encoder.write_all(&self.image.pixels);
        encoder.finish().unwrap_or_default()
    }
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (head, pixels) = bytes.split_at_checked(11)?;
        if head[0] != 1 {
            return None;
        }
        let width = u16::from_le_bytes([head[1], head[2]]);
        let relative_width = f64::from(f32::from_le_bytes(head[3..7].try_into().ok()?));
        let page_width = u32::from_le_bytes(head[7..11].try_into().ok()?);
        let mut decoded = vec![];
        // The data may come from a manipulated backup, so its size is limited.
        DeflateDecoder::new(pixels).take(MAX_PATTERN_PIXELS as u64 * 2).read_to_end(&mut decoded).ok()?;
        let image = Gray::new(decoded, width.into())?;
        // An extremely narrow pattern would need too much memory when it is scaled to its width.
        let is_valid = image.width >= 8 && image.height >= 6 && image.height <= image.width * MAX_HEIGHT_RATIO && relative_width > 0.001 && relative_width <= 1.0 && page_width > 0;
        is_valid.then_some(Self { image, relative_width, page_width })
    }

    /// The parts of the pattern with details, each as x, y, width, height.
    fn textured_parts(&self) -> Vec<(usize, usize, usize, usize)> {
        let cells = |long: usize, short: usize| (long / 12).clamp(2, 8).min(short.max(2) * 8);
        let (columns, rows) = (cells(self.image.width, self.image.height), cells(self.image.height, self.image.width));
        let edge = |i: usize, of: usize, long: usize| i * long / of;
        (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                let (x, y) = (edge(column, columns, self.image.width), edge(row, rows, self.image.height));
                (x, y, edge(column + 1, columns, self.image.width) - x, edge(row + 1, rows, self.image.height) - y)
            })
            .filter(|(x, y, w, h)| *w > 1 && *h > 1 && self.image.cropped(*x, *y, *w, *h).contrast() > 7.0)
            .collect()
    }

    fn size(&self, level: usize, scale: f64) -> (usize, usize) {
        let width = self.relative_width * LEVEL_WIDTHS[level] as f64 * scale;
        let height = width * self.image.height as f64 / self.image.width as f64;
        (width.round().max(1.0) as usize, height.round().max(1.0) as usize)
    }
    /// The coarsest level at which the pattern can be recognized.
    fn coarsest_level(&self, scale: f64) -> usize {
        // A small pattern has many more possible positions, so its search starts at a coarser level.
        let (side, pixels) = if self.is_small() { (5, 110) } else { (8, 300) };
        (0..LEVEL_WIDTHS.len()).find(|l| matches!(self.size(*l, scale), (w, h) if w.min(h) >= side && w * h >= pixels)).unwrap_or(LEVEL_WIDTHS.len() - 1)
    }

    fn is_small(&self) -> bool {
        self.relative_width < 0.5
    }

    /// The scales to search for: the same fraction of the page, the same size in pixels or the full width of the page, each with small deviations.
    fn scales(&self, page_width: u32) -> Vec<f64> {
        let widest = 1.0 / self.relative_width;
        let mut found: Vec<f64> = vec![];
        let same = f64::from(self.page_width) / f64::from(page_width.max(1));
        let fills = if self.is_small() { 1.0 } else { widest };
        for around in [1.0, same, fills] {
            let off: &[f64] = if self.is_small() { &[1.0, 0.95, 1.05] } else { &[1.0, 0.97, 1.03, 0.94, 1.06, 0.91, 1.09] };
            for off in off {
                let scale = (around * off).min(widest);
                // Scales that are nearly equal find the same matches.
                if scale > 0.1 && found.iter().all(|f| (f / scale - 1.0).abs() > 0.012) {
                    found.push(scale);
                }
            }
        }
        found
    }

    /// The image of the pattern, and its size on a page at the finest level.
    pub fn at_full_size(&self) -> (&Gray, (usize, usize)) {
        (&self.image, self.size(LEVEL_WIDTHS.len() - 1, 1.0))
    }

    /// All matches on a page. `hints` come from the keypoints of the pattern.
    pub fn find_matches(&self, page: &ImagePyramid, hints: &[Hint], has_enough_keypoints: bool) -> Vec<Match> {
        let mut found = self.find_matches_near_hints(page, hints);
        // Searching the whole page is slow. It is only needed with few keypoints, or at the edges, where a part of them is cut off.
        if found.is_empty() && (!has_enough_keypoints || self.relative_width > 0.9) {
            found = self.find_by_full_scan(page, has_enough_keypoints);
        }
        if found.is_empty() && self.relative_width < 0.65 { self.find_transparent_matches(page) } else { found }
    }

    /// Finds the rest of a pattern of which the neighboring page contains only a part. `height` of it, as a fraction of the page width, is on that
    /// page. `is_before` is true if this page comes before it.
    pub fn find_remainder(&self, page: &ImagePyramid, is_before: bool, height: f64) -> Option<Match> {
        const LEVEL: usize = 3;
        let page_image = page.level(LEVEL);
        let wide = LEVEL_WIDTHS[LEVEL] as f64;
        let (width, height_in_pixels) = self.size(LEVEL, 1.0 / self.relative_width);
        let scaled = self.image.resized(width, height_in_pixels);
        // The row at which the whole pattern would start.
        let start = if is_before { page_image.height as f64 - height * wide } else { height * wide - height_in_pixels as f64 }.round() as isize;
        let (correlation, y) = (-3..=3).filter_map(|by| Some((page_image.correlation(&scaled, 0, start + by)?, start + by))).max_by(|a, b| a.0.total_cmp(&b.0))?;
        (correlation > 0.6).then_some(Match { left: 0.0, top: y as f64 / wide, right: 1.0, bottom: (y as f64 + height_in_pixels as f64) / wide, has_extra_content: false, is_exact: false })
    }

    /// Finds logos without a box or with transparency, where the image around and behind them differs on every page. The tiles of the pattern
    /// are compared separately, and enough of them have to match. Slightly rotated patterns are found, too.
    fn find_transparent_matches(&self, page: &ImagePyramid) -> Vec<Match> {
        const COARSE: usize = 3;
        const FINE: usize = 4;
        let same = f64::from(self.page_width) / f64::from(page.page_width.max(1));
        let mut scales = vec![1.0];
        if (same - 1.0).abs() > 0.03 && same > 0.2 && same * self.relative_width <= 1.0 {
            scales.push(same);
        }
        let mut found: Vec<(f64, Match)> = vec![];
        for scale in scales {
            let integral_image = page.integral_image.get_or_init(|| IntegralImage::new(page.local_contrast(COARSE).clone()));
            let (width, height) = self.size(COARSE, scale);
            let starts = PreparedTiles::new(&self.image.resized(width, height).local_contrast(), 8).best_positions(integral_image);
            let (width, height) = self.size(FINE, scale);
            let scaled = self.image.resized(width, height);
            let tiles = textured_tiles(&scaled);
            let image = page.level(FINE);
            let wide = LEVEL_WIDTHS[FINE] as f64;
            for (x, y) in starts {
                let (x, y) = ((x * LEVEL_WIDTHS[FINE] / LEVEL_WIDTHS[COARSE]) as isize, (y * LEVEL_WIDTHS[FINE] / LEVEL_WIDTHS[COARSE]) as isize);
                let best = best_tile_offset(image, &scaled, &tiles, (x, y));
                // These limits were determined with many pages. Two or three tiles match by chance.
                let Some((votes, x, y)) = best.filter(|(votes, ..)| *votes >= 5 && *votes * 100 >= tiles.len() * 15) else { continue };
                let same: Vec<_> = tiles.iter().filter(|t| tile_matches(image, &scaled, **t, (x, y))).collect();
                if distance_from_line(&same) < 4.5 {
                    continue;
                }
                let found_match = Match { left: x as f64 / wide, top: y as f64 / wide, right: (x as f64 + width as f64) / wide, bottom: (y as f64 + height as f64) / wide, has_extra_content: has_extra_content(image, &scaled, (x, y), true), is_exact: true };
                found.push((votes as f64 / tiles.len() as f64, found_match));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Matches with less than half the score of the best one are ignored.
        let min_score = found.first().map_or(0.0, |(best, _)| best / 2.0);
        let mut matches: Vec<Match> = vec![];
        for (_, found_match) in found.into_iter().filter(|(votes, _)| *votes >= min_score) {
            if !matches.iter().any(|p| p.overlaps(found_match)) {
                matches.push(found_match);
            }
        }
        // A logo is on a page once or twice. More matches are part of the drawings.
        if matches.len() > 2 { vec![] } else { matches }
    }

    /// The finest useful level, which is limited by the resolution of the page and the pattern.
    fn finest_level(&self, page: &ImagePyramid) -> usize {
        (0..LEVEL_WIDTHS.len()).find(|l| LEVEL_WIDTHS[*l] >= page.page.width || self.size(*l, 1.0).0 >= self.image.width).unwrap_or(LEVEL_WIDTHS.len() - 1)
    }

    /// Finds matches at the positions and scales of the keypoints.
    fn find_matches_near_hints(&self, page: &ImagePyramid, hints: &[Hint]) -> Vec<Match> {
        let mut found: Vec<Match> = vec![];
        for hint in hints {
            let across = LEVEL_WIDTHS[LEVEL_WIDTHS.len() - 1] as f64;
            let mut candidate = Candidate { scale: hint.scale.min(1.0 / self.relative_width), initial_scale: hint.scale, x: (hint.x / across).max(0.0), y: hint.y / across, correlation: 0.0 };
            if found.iter().any(|f| f.overlaps(self.to_match(candidate))) {
                continue;
            }
            let finest = self.finest_level(page);
            // Most hints are wrong, which the comparison at a coarse level shows quickly.
            let coarse = finest.saturating_sub(1).max(self.coarsest_level(candidate.scale)).min(finest);
            let (width, height) = self.size(coarse, candidate.scale);
            let level = |v: f64| (v * LEVEL_WIDTHS[coarse] as f64).round() as isize;
            if page.level(coarse).correlation(&self.image.resized(width, height), level(candidate.x), level(candidate.y)).is_none_or(|l| l < 0.3) {
                continue;
            }
            for level in coarse..=finest {
                candidate = self.refine(page.level(level), level, candidate);
                if candidate.correlation < 0.45 {
                    break;
                }
            }
            if candidate.correlation < 0.5 || found.iter().any(|f| f.overlaps(self.to_match(candidate))) {
                continue;
            }
            if let Some(found_match) = self.verify_candidate(page, finest, candidate).filter(|p| p.is_exact || self.relative_width * candidate.scale > 0.65) {
                found.push(found_match);
            }
        }
        found
    }

    /// Checks a candidate at the finest level. None if the pattern isn't there.
    fn verify_candidate(&self, page: &ImagePyramid, level: usize, candidate: Candidate) -> Option<Match> {
        let page_image = page.level(level);
        if !self.is_match(page_image, page.local_contrast(level), level, candidate) {
            return None;
        }
        let wide = LEVEL_WIDTHS[level] as f64;
        let (width, height) = self.size(level, candidate.scale);
        let at = ((candidate.x * wide).round() as isize, (candidate.y * wide).round() as isize);
        // Large patterns lose small letters when they are scaled down, and nothing covers a banner or a whole page.
        let is_wide = self.relative_width * candidate.scale > 0.65;
        let scaled = self.image.resized(width, height);
        // Determined with many pages: at least half of the tiles match if the pattern is there, and none on similar images.
        let tiles = textured_tiles(&scaled);
        let is_exact = tiles.len() >= 5 && best_tile_offset(page_image, &scaled, &tiles, at).is_some_and(|(same, ..)| same * 100 >= tiles.len() * 35);
        Some(Match { has_extra_content: !is_wide && has_extra_content(page_image, &scaled, at, false), is_exact, ..self.to_match(candidate) })
    }

    /// Searches the whole page from coarse to fine, or with `only_cut` only at its upper and lower edge.
    fn find_by_full_scan(&self, page: &ImagePyramid, only_cut: bool) -> Vec<Match> {
        let mut starts: [Vec<Candidate>; LEVEL_WIDTHS.len()] = Default::default();
        for scale in self.scales(page.page_width) {
            let level = self.coarsest_level(scale).min(self.finest_level(page));
            starts[level].extend(self.scan_candidates(page.level(level), level, scale, only_cut));
        }
        let mut candidates: Vec<Candidate> = vec![];
        for (level, start) in starts.into_iter().enumerate() {
            let new_count = start.len();
            candidates.extend(best_candidates(start, LEVEL_WIDTHS[level]));
            if candidates.is_empty() {
                continue;
            }
            let page_image = page.level(level);
            for candidate in &mut candidates {
                *candidate = self.refine(page_image, level, *candidate);
            }
            candidates.retain(|g| g.correlation > if new_count > 0 { 0.45 } else { 0.5 });
            candidates = best_candidates(candidates, LEVEL_WIDTHS[level]);
            // A finer level contains no more details.
            if LEVEL_WIDTHS[level] >= page.page.width || self.size(level, 1.0).0 >= self.image.width {
                break;
            }
        }
        let level = self.finest_level(page);
        let mut found: Vec<Match> = vec![];
        for candidate in candidates {
            let found_match = self.to_match(candidate);
            if !found.iter().any(|f| f.overlaps(found_match)) {
                found.extend(self.verify_candidate(page, level, candidate));
            }
        }
        found
    }

    fn to_match(&self, candidate: Candidate) -> Match {
        let width = self.relative_width * candidate.scale;
        let height = width * self.image.height as f64 / self.image.width as f64;
        Match { left: candidate.x, top: candidate.y, right: candidate.x + width, bottom: candidate.y + height, has_extra_content: false, is_exact: false }
    }

    /// All possible positions at this level and scale.
    fn scan_candidates(&self, page: &Gray, level: usize, scale: f64, only_cut: bool) -> Vec<Candidate> {
        let wide = LEVEL_WIDTHS[level] as f64;
        let (width, height) = self.size(level, scale);
        let scaled = self.image.resized(width, height);
        let positions = (page.width + 1).saturating_sub(width).max(1);
        // A pattern across the whole width may continue on the next page.
        let overhang = if width * 10 >= page.width * 9 { (height - (height / 3).max(5).min(height)) as isize } else { 0 };
        let (all, row_step) = ((0, 0, scaled.width, scaled.height), (height / 4).clamp(1, 5));
        let last = page.height as isize - height as isize;
        (-overhang..=last + overhang)
            .filter(|y| !only_cut || *y <= 1 || *y >= last - 1)
            .flat_map(|y| (0..positions).map(move |x| (x, y)))
            // Most positions are ruled out by comparing a few rows.
            .filter(|(x, y)| row_step == 1 || page.sampled_correlation(&scaled, all, (*x as isize, *y), row_step).is_some_and(|l| l > 0.15))
            .filter_map(|(x, y)| Some(Candidate { scale, initial_scale: scale, x: x as f64 / wide, y: y as f64 / wide, correlation: page.correlation(&scaled, x as isize, y)? }))
            .filter(|g| g.correlation > 0.35)
            .collect()
    }

    /// Improves the position and scale of a candidate until the correlation stops growing.
    fn refine(&self, page: &Gray, level: usize, candidate: Candidate) -> Candidate {
        let mut best = self.refine_once(page, level, candidate);
        for _ in 0..4 {
            let next = self.refine_once(page, level, best);
            if next.correlation <= best.correlation + 0.002 {
                break;
            }
            best = next;
        }
        best
    }
    /// The best position and scale close to a candidate.
    fn refine_once(&self, page: &Gray, level: usize, candidate: Candidate) -> Candidate {
        let wide = LEVEL_WIDTHS[level] as f64;
        let mut best = Candidate { correlation: -1.0, ..candidate };
        // Each step moves the far edge of the pattern by one pixel.
        let step = 1.0 / (self.relative_width * candidate.scale * wide).max(self.to_match(candidate).height() * wide);
        for step_count in -2..=2 {
            let scale = (candidate.scale * (1.0 + f64::from(step_count) * step)).min(1.0 / self.relative_width);
            if (scale / candidate.initial_scale - 1.0).abs() > 0.08 {
                continue;
            }
            let (width, height) = self.size(level, scale);
            let scaled = self.image.resized(width, height);
            // The center stays in place while scaling.
            let center_offset = (candidate.scale - scale) * self.relative_width / 2.0;
            let x = ((candidate.x + center_offset) * wide).round() as isize;
            let y = ((candidate.y + center_offset * self.image.height as f64 / self.image.width as f64) * wide).round() as isize;
            for (dx, dy) in (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (dx, dy))) {
                let (x, y) = (x + dx, y + dy);
                if x < 0 || x as usize + width > page.width + 1 {
                    continue;
                }
                if let Some(correlation) = page.correlation(&scaled, x, y)
                    && correlation > best.correlation
                {
                    best = Candidate { scale, initial_scale: candidate.initial_scale, x: x as f64 / wide, y: y as f64 / wide, correlation };
                }
            }
        }
        best
    }

    /// Whether a candidate is a real match. Its parts and lines have to match, too, as a dark panel above a light one correlates with many
    /// others as a whole.
    fn is_match(&self, page: &Gray, contrast: &Gray, level: usize, candidate: Candidate) -> bool {
        let wide = LEVEL_WIDTHS[level] as f64;
        let (width, height) = self.size(level, candidate.scale);
        let scaled = Self { image: self.image.resized(width, height), ..self.clone() };
        let (x, y) = ((candidate.x * wide).round() as isize, (candidate.y * wide).round() as isize);
        // Letters are only one or two pixels wide at this level, so the neighboring positions are tried, too.
        let best_nearby = |compare: &dyn Fn(isize, isize) -> Option<f64>| {
            (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).filter_map(|(dx, dy)| compare(x + dx, y + dy)).fold(0.0, f64::max)
        };
        let lines = scaled.image.local_contrast();
        let contrast_correlation = best_nearby(&|x, y| contrast.correlation(&lines, x, y));
        let is_cut = y < -1 || y + height as isize > page.height as isize + 1;
        // These limits were determined with many pages with and without banners. Smaller patterns need a higher correlation.
        let (min_correlation, min_contrast_correlation, min_parts) = match (self.is_small(), is_cut) {
            (true, _) => (0.8, 0.76, 8),
            (false, true) => (0.73, 0.5, if contrast_correlation > 0.91 { 5 } else { 9 }),
            (false, false) => (0.5, 0.37, 3),
        };
        if candidate.correlation < min_correlation || contrast_correlation < min_contrast_correlation {
            return false;
        }
        // The number of parts on the page, and how many percent of them match.
        let compare_parts = |mut parts: Vec<(usize, usize, usize, usize)>| {
            parts.retain(|part| y + part.1 as isize >= 0 && y + (part.1 + part.3) as isize <= page.height as isize);
            let matching = parts.iter().filter(|part| best_nearby(&|x, y| page.correlation_of_part(&scaled.image, **part, x, y)) > 0.6).count();
            (parts.len(), (matching * 100).checked_div(parts.len()).unwrap_or(100))
        };
        let (count, percent) = compare_parts(scaled.textured_parts());
        if count < min_parts || percent < if self.is_small() { 85 } else { 62 } {
            return false;
        }
        // Large parts of different pages match if their panels have the same borders, and so do small parts with only a straight line.
        // These limits were determined with pages of 70 series and with different drawings in the same panels.
        let min_percent = if is_cut { 80 } else { 65 };
        self.is_small() || [tiles(&scaled.image, 10), textured_tiles(&scaled.image)].into_iter().all(|parts| compare_parts(parts).1 >= min_percent)
    }
}

/// Splits an image into tiles of about `size` and returns those with details, each as x, y, width, height.
fn tiles(image: &Gray, size: usize) -> Vec<(usize, usize, usize, usize)> {
    let (columns, rows) = ((image.width / size).max(1), (image.height / size).max(1));
    let edge = |i: usize, of: usize, long: usize| i * long / of;
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .map(|(column, row)| {
            let (x, y) = (edge(column, columns, image.width), edge(row, rows, image.height));
            (x, y, edge(column + 1, columns, image.width) - x, edge(row + 1, rows, image.height) - y)
        })
        .filter(|(x, y, w, h)| image.cropped(*x, *y, *w, *h).contrast() > 7.0)
        .collect()
}

/// The tiles of a pattern that contain more than a straight line.
fn textured_tiles(pattern: &Gray) -> Vec<(usize, usize, usize, usize)> {
    tiles(pattern, 10).into_iter().filter(|t| pattern.corner_strength(*t) > 12.0).collect()
}
/// Whether a tile of a pattern at `x` and `y` matches the page.
fn tile_matches(page: &Gray, pattern: &Gray, (left, top, width, height): (usize, usize, usize, usize), (x, y): (isize, isize)) -> bool {
    // The edge of a panel correlates with the frame of a logo, so the page has to contain a corner there, too.
    page.correlation_of_part(pattern, (left, top, width, height), x, y).is_some_and(|l| l > 0.8)
        && page.corner_strength((x.saturating_add_unsigned(left).max(0) as usize, y.saturating_add_unsigned(top).max(0) as usize, width, height)) > 5.0
}
/// The offset near `x` and `y` at which the most tiles match, and their number.
fn best_tile_offset(page: &Gray, pattern: &Gray, tiles: &[(usize, usize, usize, usize)], (x, y): (isize, isize)) -> Option<(usize, isize, isize)> {
    let count = |at: (isize, isize)| tiles.iter().filter(|t| tile_matches(page, pattern, **t, at)).count();
    (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (x + dx, y + dy))).map(|(x, y)| (count((x, y)), x, y)).max()
}

/// Whether the page contains something where the pattern at `x` and `y` is empty. An `is_transparent` pattern includes parts of the image that
/// was behind it, so other content in these places counts as well.
fn has_extra_content(page: &Gray, pattern: &Gray, (x, y): (isize, isize), is_transparent: bool) -> bool {
    const SIZE: usize = 8;
    // The position is only accurate to one or two pixels, and the pattern may be rotated slightly.
    const TOLERANCE: usize = 3;
    let (mut different, mut total) = (0, 0);
    for top in (0..pattern.height).step_by(SIZE) {
        for left in (0..pattern.width).step_by(SIZE) {
            let (width, height) = (SIZE.min(pattern.width - left), SIZE.min(pattern.height - top));
            let (from_x, from_y) = (x + left as isize, y + top as isize);
            if from_x < 0 || from_y < 0 || from_x as usize + width > page.width || from_y as usize + height > page.height {
                continue;
            }
            if page.cropped(from_x as usize, from_y as usize, width, height).contrast() < 12.0 {
                continue;
            }
            let (a, b) = (left.saturating_sub(TOLERANCE), top.saturating_sub(TOLERANCE));
            let around = pattern.cropped(a, b, (left + width + TOLERANCE).min(pattern.width) - a, (top + height + TOLERANCE).min(pattern.height) - b);
            if around.contrast() < 7.0 {
                return true;
            }
            let near = -(TOLERANCE as isize)..=TOLERANCE as isize;
            let tile_matches = || near.clone().any(|dy| near.clone().any(|dx| page.correlation_of_part(pattern, (left, top, width, height), x + dx, y + dy).is_some_and(|l| l > 0.65)));
            total += 1;
            different += usize::from(is_transparent && !tile_matches());
        }
    }
    different * 100 > total * 5
}

/// The standard deviation of the tiles from the line that fits them best. The outline of a speech bubble matches along a line in many places.
fn distance_from_line(tiles: &[&(usize, usize, usize, usize)]) -> f64 {
    let centers = tiles.iter().map(|(x, y, w, h)| (*x as f64 + *w as f64 / 2.0, *y as f64 + *h as f64 / 2.0));
    let count = tiles.len().max(1) as f64;
    let (x, y) = centers.clone().fold((0.0, 0.0), |(a, b), (x, y)| (a + x / count, b + y / count));
    let (xx, yy, xy) = centers.fold((0.0, 0.0, 0.0), |(a, b, c), (p, q)| (a + (p - x).powi(2) / count, b + (q - y).powi(2) / count, c + (p - x) * (q - y) / count));
    (f64::midpoint(xx, yy) - (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt()).max(0.0).sqrt()
}

struct PreparedTile {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    /// The pixels minus their mean, so that the mean of the page isn't needed for the correlation.
    pixels: Vec<i32>,
    norm: f64,
}

/// The prepared tiles of a pattern, for comparing them with every position of a page.
struct PreparedTiles {
    tiles: Vec<PreparedTile>,
    width: usize,
    height: usize,
}

impl PreparedTiles {
    fn new(image: &Gray, size: usize) -> Self {
        let tiles = tiles(image, size)
            .into_iter()
            .map(|(x, y, width, height)| {
                let part = image.cropped(x, y, width, height).pixels;
                let mean = (part.iter().map(|v| i32::from(*v)).sum::<i32>() as f64 / part.len() as f64).round() as i32;
                let pixels: Vec<i32> = part.iter().map(|v| i32::from(*v) - mean).collect();
                let norm = pixels.iter().map(|v| f64::from(v * v)).sum::<f64>().sqrt();
                PreparedTile { x, y, width, height, pixels, norm }
            })
            .collect();
        Self { tiles, width: image.width, height: image.height }
    }

    /// The positions with the highest correlation of the better half of the tiles, at least a few pixels apart from each other.
    fn best_positions(&self, IntegralImage { page, sums, squares }: &IntegralImage) -> Vec<(usize, usize)> {
        if self.tiles.len() < 3 || page.width < self.width || page.height < self.height {
            return vec![];
        }
        let line = page.width + 1;
        let half = self.tiles.len().div_ceil(2);
        // A few tiles from the whole pattern are compared first and rule out most positions.
        const SAMPLE_COUNT: usize = 8;
        let step = (self.tiles.len() / SAMPLE_COUNT).max(1);
        let tiles: Vec<&PreparedTile> = self.tiles.iter().step_by(step).chain(self.tiles.iter().enumerate().filter(|(i, _)| i % step > 0).map(|(_, t)| t)).collect();
        let first = if tiles.len() > SAMPLE_COUNT + 4 { SAMPLE_COUNT } else { tiles.len() };
        let mut correlations = vec![0.0; self.tiles.len()];
        let mut all: Vec<(f64, usize, usize)> = vec![];
        for y in 0..=page.height - self.height {
            for x in 0..=page.width - self.width {
                let mut is_hopeless = false;
                for (i, tile) in tiles.iter().enumerate() {
                    if i == first {
                        let mut sample: [f64; SAMPLE_COUNT] = std::array::from_fn(|i| correlations[i]);
                        sample.sort_unstable_by(|a, b| b.total_cmp(a));
                        is_hopeless = sample[..SAMPLE_COUNT / 2].iter().sum::<f64>() < 0.2 * (SAMPLE_COUNT / 2) as f64;
                        if is_hopeless {
                            break;
                        }
                    }
                    let correlation = &mut correlations[i];
                    let (left, top) = (x + tile.x, y + tile.y);
                    let corners = [(top + tile.height) * line + left + tile.width, top * line + left, top * line + left + tile.width, (top + tile.height) * line + left];
                    let sum = f64::from(sums[corners[0]].wrapping_add(sums[corners[1]]).wrapping_sub(sums[corners[2]]).wrapping_sub(sums[corners[3]]));
                    let square = (squares[corners[0]] + squares[corners[1]] - squares[corners[2]] - squares[corners[3]]) as f64;
                    let count = tile.pixels.len() as f64;
                    let spread = square - sum * sum / count;
                    *correlation = if spread < 9.0 * count {
                        0.0
                    } else {
                        let product: i32 = tile.pixels.chunks_exact(tile.width).enumerate().map(|(row, tile_row)| {
                            let from = (top + row) * page.width + left;
                            tile_row.iter().zip(&page.pixels[from..from + tile.width]).map(|(a, b)| a * i32::from(*b)).sum::<i32>()
                        }).sum();
                        f64::from(product) / (tile.norm * spread.sqrt())
                    };
                }
                if is_hopeless {
                    continue;
                }
                correlations.select_nth_unstable_by(half - 1, |a, b| b.total_cmp(a));
                let score = correlations[..half].iter().sum::<f64>() / half as f64;
                if score > 0.3 {
                    all.push((score, x, y));
                }
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best: Vec<(usize, usize)> = vec![];
        for (_, x, y) in all {
            if best.iter().all(|(a, b)| a.abs_diff(x) > 2 || b.abs_diff(y) > 2) {
                best.push((x, y));
                if best.len() == 16 {
                    break;
                }
            }
        }
        best
    }
}

/// The best candidates, with a few scales for each position.
fn best_candidates(mut candidates: Vec<Candidate>, wide: usize) -> Vec<Candidate> {
    candidates.sort_by(|a, b| b.correlation.total_cmp(&a.correlation));
    let near = 2.5 / wide as f64;
    let mut best: Vec<Candidate> = vec![];
    for candidate in candidates {
        let mut close = best.iter().filter(|b| (b.x - candidate.x).abs() < near && (b.y - candidate.y).abs() < near);
        // The refinement of nearly equal scales gives the same result.
        if close.clone().count() < 3 && close.all(|b| (b.scale / candidate.scale - 1.0).abs() > 0.5 / wide as f64) {
            best.push(candidate);
        }
        if best.len() == 32 {
            break;
        }
    }
    best
}

impl Match {
    fn height(self) -> f64 {
        self.bottom - self.top
    }
    fn overlaps(self, other: Self) -> bool {
        let across = self.right.min(other.right) - self.left.max(other.left);
        let down = self.bottom.min(other.bottom) - self.top.max(other.top);
        across > 0.0 && down > 0.0 && across * down * 3.0 > (self.right - self.left) * self.height()
    }
}
