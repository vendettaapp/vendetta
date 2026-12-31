//! Analyzes a small copy of a page in one pass: how to crop and adjust it, and where its gaps and panels are. The apps apply the result.

use crate::reader::chapter_crop::CropMargins;
use crate::reader::page_edges::{GrayscaleImage, PixelRect, RowRange, find_crop_rect, rows_without_gaps, paper_color};
use crate::reader::panels::{PagePanel, find_panels};
use crate::settings::options::{ColorInversion, CropStrength, ReaderBackground};
use crate::settings::reader::ReaderOptions;
use crate::ReaderMode;

/// How pages are processed according to the reader settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, uniffi::Record)]
pub struct PageProcessing {
    pub crops: bool,
    /// Crops only the left and right border.
    pub crops_sides_only: bool,
    pub crop_strength: CropStrength,
    /// What to cut off, instead of the border that is found on the page. For a page that `matches_chapter`, the app gets it from `ChapterCrop`.
    pub margins: Option<CropMargins>,
    /// Crops all pages of a chapter alike.
    pub matches_chapter: bool,
    /// Shortens long empty areas.
    pub shortens_gaps: bool,
    /// Makes gray paper white and faded ink black.
    pub whitens_paper: bool,
    /// Inverts pages with white paper.
    pub darkens_paper: bool,
    pub detects_paper_color: bool,
    /// Finds the gaps between panels, at which taps stop in a long strip.
    pub detects_gaps: bool,
    /// Finds the panels, for reading panel by panel. `is_right_to_left` is their order.
    pub detects_panels: bool,
    pub is_right_to_left: bool,
}

/// Empty rows of a page, as fractions of its height.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageGap {
    pub start: f64,
    pub end: f64,
}

/// The input values that become black and white, for red, green and blue, from 0 to 1, with linear interpolation in between. If `black` is
/// lighter than `white`, the page is inverted.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ColorLevels {
    pub black: Vec<f64>,
    pub white: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct PageAnalysis {
    /// The page without its border. None if nothing is cropped.
    pub crop_rect: Option<PixelRect>,
    /// The rows of the cropped page that are kept. Empty for all of them.
    pub kept_rows: Vec<RowRange>,
    pub levels: Option<ColorLevels>,
    /// The color along the edges, as `#rrggbb`.
    pub paper_color: Option<String>,
    /// The gaps of the processed page, from top to bottom.
    pub gaps: Vec<PageGap>,
    /// The panels of the processed page in reading order. Empty if the page should be read as a whole.
    pub panels: Vec<PagePanel>,
}

#[uniffi::export]
impl PageProcessing {
    /// Whether pages need no processing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    /// The required width of the copy. Gaps are visible in a small one, and most long strips need nothing else, but the gutters between panels are often thin.
    pub fn analysis_width(&self) -> u32 {
        if self.detects_panels { 600 } else if self.crops || self.shortens_gaps { 400 } else { 200 }
    }
    /// Whether a small copy in color is needed, too.
    pub fn needs_colors(&self) -> bool {
        self.detects_paper_color || self.whitens_paper || self.darkens_paper
    }
}

impl PageProcessing {
    /// The rect to crop the page to. None if nothing is cropped.
    pub(crate) fn crop_rect(&self, copy: &GrayscaleImage) -> Option<PixelRect> {
        let (width, height) = (copy.original_width, copy.original_height);
        if !self.crops {
            return None;
        }
        let rect = match self.margins {
            Some(margins) => (if self.crop_strength == CropStrength::Custom && width > height { margins.for_double_page() } else { margins }).rect(width, height),
            None => find_crop_rect(copy, self.crop_strength)?,
        };
        let rect = if self.crops_sides_only { PixelRect { y: 0, height, ..rect } } else { rect };
        (rect != PixelRect { x: 0, y: 0, width, height }).then_some(rect)
    }
}

#[uniffi::export]
impl ReaderOptions {
    pub fn page_processing(&self, mode: ReaderMode) -> PageProcessing {
        let is_strip = mode.is_long_strip();
        let (crops, strength) = if is_strip { (self.crops_long_strips, self.long_strip_crop_strength) } else { (self.crops_pages, self.page_crop_strength) };
        let is_by_hand = crops && !is_strip && strength == CropStrength::Custom;
        PageProcessing {
            crops,
            margins: self.custom_crop.filter(|_| is_by_hand),
            matches_chapter: crops && !is_strip && !is_by_hand && self.crops_alike,
            crop_strength: if crops { strength } else { CropStrength::default() },
            crops_sides_only: mode == ReaderMode::LongStrip && self.crops_long_strips,
            shortens_gaps: is_strip && self.shortens_gaps,
            whitens_paper: self.whitens_paper,
            darkens_paper: self.color_inversion == ColorInversion::LightPages,
            detects_paper_color: self.background == ReaderBackground::Page,
            detects_gaps: is_strip,
            detects_panels: !is_strip && self.reads_panels,
            is_right_to_left: !is_strip && self.reads_panels && mode != ReaderMode::LeftToRight,
        }
    }
}

/// `colors` is a small square copy in RGBA, of which the alpha is ignored. It may be empty if `needs_colors` is false.
#[uniffi::export]
pub fn analyze_page(copy: GrayscaleImage, colors: Vec<u8>, processing: PageProcessing) -> PageAnalysis {
    let full_rect = PixelRect { x: 0, y: 0, width: copy.original_width, height: copy.original_height };
    let crop_rect = processing.crop_rect(&copy);
    let colors = match crop_rect {
        Some(crop_rect) => cropped_colors(&colors, crop_rect, full_rect),
        None => colors,
    };
    let copy = copy.cropped(crop_rect.unwrap_or(full_rect));
    let rows = if processing.shortens_gaps { rows_without_gaps(&copy) } else { vec![] };
    let tones = if processing.whitens_paper || processing.darkens_paper { measure_paper_tones(&colors) } else { None };
    let levels = tones.as_ref().filter(|_| processing.whitens_paper).and_then(whitening_levels);
    let is_dark = processing.darkens_paper && tones.is_some_and(|t| t.is_white());
    PageAnalysis {
        crop_rect,
        levels: if is_dark { Some(inverted_levels(levels)) } else { levels },
        paper_color: if processing.detects_paper_color { paper_color(&colors).map(|c| if is_dark { inverted_color(&c) } else { c }) } else { None },
        gaps: if processing.detects_gaps { gaps_in_rows(&copy, &rows) } else { vec![] },
        panels: if processing.detects_panels { find_panels(&copy, processing.is_right_to_left) } else { vec![] },
        kept_rows: rows,
    }
}

/// The cropped part of a square copy, scaled to a square again. A small margin is left out, as the pixels at the edge are partly border.
fn cropped_colors(colors: &[u8], crop_rect: PixelRect, full_rect: PixelRect) -> Vec<u8> {
    let side = (colors.len() / 4).isqrt();
    let source_index = |i: usize, from: u32, size: u32, full_size: u32| {
        let position = (f64::from(from) + f64::from(size) * (0.02 + 0.96 * (i as f64 + 0.5) / side as f64)) / f64::from(full_size.max(1));
        ((position * side as f64) as usize).min(side - 1)
    };
    let indices = (0..side * side).map(|i| source_index(i / side, crop_rect.y, crop_rect.height, full_rect.height) * side + source_index(i % side, crop_rect.x, crop_rect.width, full_rect.width));
    indices.flat_map(|i| colors[i * 4..i * 4 + 4].iter().copied()).collect()
}

/// The gaps of a page after it is reduced to `rows`.
fn gaps_in_rows(copy: &GrayscaleImage, rows: &[RowRange]) -> Vec<PageGap> {
    let height = f64::from(copy.original_height.max(1));
    let total: f64 = rows.iter().map(|r| f64::from(r.end - r.start)).sum();
    let mut gaps = vec![];
    for PageGap { start, end } in copy.page_gaps() {
        if total == 0.0 {
            gaps.push(PageGap { start, end });
            continue;
        }
        let mut above = 0.0;
        for r in rows {
            let (from, to) = (f64::from(r.start), f64::from(r.end));
            let (first, last) = ((start * height).clamp(from, to), (end * height).clamp(from, to));
            if last > first {
                gaps.push(PageGap { start: (above + first - from) / total, end: (above + last - from) / total });
            }
            above += to - from;
        }
    }
    // Removing rows in the middle of a gap leaves two adjacent ones.
    gaps.sort_by(|a, b| a.start.total_cmp(&b.start));
    gaps.dedup_by(|b, a| {
        let meets = b.start - a.end < 0.0005;
        if meets {
            a.end = a.end.max(b.end);
        }
        meets
    });
    gaps
}

/// The paper and ink of a page.
struct PaperTones {
    /// The luminance of the paper from 0 to 1, and its color.
    paper: f64,
    mean: [f64; 3],
    ink: f64,
    /// The fraction of the page that is paper.
    share: f64,
    is_colored: bool,
}
impl PaperTones {
    fn is_white(&self) -> bool {
        self.paper > 0.75 && self.share > 0.35 && !self.is_colored
    }
}

/// None for pages with hardly any paper.
fn measure_paper_tones(colors: &[u8]) -> Option<PaperTones> {
    let pixels: Vec<[f64; 3]> = colors.chunks_exact(4).map(|p| [0, 1, 2].map(|i| f64::from(p[i]) / 255.0)).collect();
    if pixels.len() < 100 {
        return None;
    }
    let luminance = |p: &[f64; 3]| 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2];
    let mut luminances: Vec<f64> = pixels.iter().map(luminance).collect();
    luminances.sort_unstable_by(f64::total_cmp);
    // The lightest value that a sixth of the page has. Smaller light areas are dust or reflections.
    let count_near = |v: f64| luminances.partition_point(|l| *l <= v + 0.05) - luminances.partition_point(|l| *l < v - 0.05);
    let paper = (50..=100).rev().map(|v| f64::from(v) / 100.0).find(|v| count_near(*v) * 6 > luminances.len())?;
    let paper_pixels = || pixels.iter().filter(|p| (luminance(p) - paper).abs() <= 0.05);
    let count = paper_pixels().count() as f64;
    let mean = [0, 1, 2].map(|i| paper_pixels().map(|p| p[i]).sum::<f64>() / count);
    // Pixels are compared with the paper, so that yellow paper doesn't count as color.
    let is_colored = |p: &&[f64; 3]| {
        let relative = [0, 1, 2].map(|i| p[i] / mean[i].max(0.01));
        relative[0].max(relative[1]).max(relative[2]) - relative[0].min(relative[1]).min(relative[2]) > 0.22
    };
    Some(PaperTones {
        paper,
        mean,
        ink: luminances[luminances.len() / 50],
        share: count / pixels.len() as f64,
        is_colored: pixels.iter().filter(is_colored).count() * 25 > pixels.len(),
    })
}

/// The levels that restore a faded scan. None for pages with good contrast, in color or with hardly any ink.
fn whitening_levels(tones: &PaperTones) -> Option<ColorLevels> {
    let PaperTones { paper, ink, mean, .. } = *tones;
    if tones.is_colored || paper - ink < 0.3 || (paper > 0.95 && ink < 0.15) {
        return None;
    }
    // Slightly darker than the paper, which is never uniform.
    Some(ColorLevels { black: vec![ink.min(0.35); 3], white: mean.map(|v| (v - 0.03).clamp(0.4, 1.0)).to_vec() })
}

fn inverted_levels(levels: Option<ColorLevels>) -> ColorLevels {
    let ColorLevels { black, white } = levels.unwrap_or(ColorLevels { black: vec![0.0; 3], white: vec![1.0; 3] });
    ColorLevels { black: white, white: black }
}
/// Inverts a color in the form `#rrggbb`.
fn inverted_color(color: &str) -> String {
    let value = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or_default();
    format!("#{:06x}", 0xff_ffff - value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(rows: &[(usize, bool)]) -> GrayscaleImage {
        let pixels: Vec<u8> = rows.iter().flat_map(|(n, is_drawn)| (0..*n * 60).map(move |i| if *is_drawn && i % 2 == 0 { 0 } else { 255 })).collect();
        let height = (pixels.len() / 60) as u32;
        GrayscaleImage { pixels, width: 60, original_width: 120, original_height: height * 2 }
    }
    fn close(gaps: &[PageGap], expected: &[(f64, f64)]) -> bool {
        gaps.len() == expected.len() && gaps.iter().zip(expected).all(|(b, e)| (b.start - e.0).abs() < 0.005 && (b.end - e.1).abs() < 0.005)
    }

    #[test]
    fn gaps_are_the_empty_rows() {
        let rows = [(40, true), (10, false), (40, true), (1, false), (9, true)];
        let found = analyze_page(copy(&rows), vec![], PageProcessing { detects_gaps: true, ..Default::default() }).gaps;
        assert!(close(&found, &[(0.4, 0.5)]), "a single row is part of a drawing: {found:?}");
        // 200 empty rows become 10, a sixth of the width.
        let rows = [(45, true), (200, false), (45, true)];
        let analysis = analyze_page(copy(&rows), vec![], PageProcessing { detects_gaps: true, shortens_gaps: true, ..Default::default() });
        assert_eq!(analysis.kept_rows.len(), 2);
        assert!(close(&analysis.gaps, &[(0.45, 0.55)]), "{:?}", analysis.gaps);
    }

    fn pixels(shade: impl Fn(usize) -> [u8; 3]) -> Vec<u8> {
        (0..64 * 64).flat_map(|i| { let [r, g, b] = shade(i); [r, g, b, 0] }).collect()
    }
    #[test]
    fn the_paper_color_ignores_the_cropped_border() {
        // A gray page with a drawing on a black scanner.
        let is_page = |x: usize, y: usize| (10..50).contains(&x) && (10..80).contains(&y);
        let page: Vec<u8> = (0..60 * 90).map(|i| if !is_page(i % 60, i / 60) { 0 } else if (i / 60) % 9 == 0 { 40 } else { 200 }).collect();
        let copy = || GrayscaleImage { pixels: page.clone(), width: 60, original_width: 600, original_height: 900 };
        let colors = pixels(|i| if !is_page(i % 64 * 60 / 64, i / 64 * 90 / 64) { [0; 3] } else { [200, 200, 190] });
        let paper_color = |crops| analyze_page(copy(), colors.clone(), PageProcessing { crops, detects_paper_color: true, ..Default::default() }).paper_color.unwrap();
        assert_eq!((paper_color(false).as_str(), paper_color(true).as_str()), ("#000000", "#c8c8be"));
    }
    #[test]
    fn only_faded_scans_are_whitened() {
        let levels = |colors: &[u8]| measure_paper_tones(colors).as_ref().and_then(whitening_levels);
        let is_drawn = |i: usize| i % 5 == 0;
        let yellow = levels(&pixels(|i| if is_drawn(i) { [70, 66, 60] } else { [222, 210, 180] })).unwrap();
        assert!(yellow.white[2] < 0.7 && yellow.white[0] > 0.8, "yellow becomes white: {yellow:?}");
        assert!(yellow.black[0] > 0.2, "gray ink becomes black");
        assert_eq!(levels(&pixels(|i| if is_drawn(i) { [5; 3] } else { [253; 3] })), None, "good contrast");
        assert_eq!(levels(&pixels(|i| if is_drawn(i) { [200, 40, 40] } else { [222, 210, 180] })), None, "in color");
        assert_eq!(levels(&pixels(|_| [210; 3])), None, "an empty page");
        assert_eq!(levels(&pixels(|i| [(i % 256) as u8 / 2; 3])), None, "a dark page has no paper");
        assert_eq!(levels(&[]), None);
    }

    #[test]
    fn only_white_pages_are_inverted() {
        let analyze = |colors: Vec<u8>, whitens| analyze_page(copy(&[(90, true)]), colors, PageProcessing { darkens_paper: true, whitens_paper: whitens, detects_paper_color: true, ..Default::default() });
        let is_drawn = |i: usize| i % 5 == 0;
        let white = analyze(pixels(|i| if is_drawn(i) { [5; 3] } else { [255; 3] }), false);
        assert_eq!((white.levels, white.paper_color.as_deref()), (Some(ColorLevels { black: vec![1.0; 3], white: vec![0.0; 3] }), Some("#000000")));
        let gray = analyze(pixels(|i| if is_drawn(i) { [70, 66, 60] } else { [222, 210, 180] }), true).levels.unwrap();
        assert!(gray.black[2] < 0.7 && gray.white[2] > 0.2, "whitened and inverted in one step: {gray:?}");
        assert_eq!(analyze(pixels(|i| if is_drawn(i) { [200, 40, 40] } else { [250; 3] }), false).levels, None, "in color");
        assert_eq!(analyze(pixels(|i| if i % 5 != 0 { [10; 3] } else { [250; 3] }), false).levels, None, "a dark page with light areas");
    }
    #[test]
    fn long_strips_are_only_cropped_at_the_sides() {
        let pixels: Vec<u8> = (0..60 * 90).map(|i| if (10..50).contains(&(i % 60)) && (10..80).contains(&(i / 60)) && i % 2 == 0 { 0 } else { 255 }).collect();
        let copy = || GrayscaleImage { pixels: pixels.clone(), width: 60, original_width: 600, original_height: 900 };
        let crop_rect = |crops_sides_only| analyze_page(copy(), vec![], PageProcessing { crops: true, crops_sides_only, ..Default::default() }).crop_rect.unwrap();
        assert_eq!((crop_rect(true).y, crop_rect(true).height, crop_rect(true).x), (0, 900, crop_rect(false).x));
        assert!(crop_rect(false).y > 50);
    }

    #[test]
    fn a_crop_by_hand_counts_for_every_page() {
        // An empty page, on which no border would be found.
        let copy = |width, height| GrayscaleImage { pixels: vec![255; 60 * 90], width: 60, original_width: width, original_height: height };
        let margins = Some(CropMargins { left: 100, top: 50, right: 0, bottom: 0 });
        let crop = |crop_strength, width, height| analyze_page(copy(width, height), vec![], PageProcessing { crops: true, crop_strength, margins, ..Default::default() }).crop_rect.unwrap();
        assert_eq!(crop(CropStrength::Custom, 600, 900), PixelRect { x: 60, y: 45, width: 540, height: 855 });
        assert_eq!(crop(CropStrength::Custom, 1200, 900).x, 60, "the left border of the left page");
        assert_eq!(crop(CropStrength::Medium, 1200, 900).x, 120, "measured on this page");
    }

    #[test]
    fn the_settings_determine_the_processing() {
        let o = ReaderOptions { crops_pages: true, shortens_gaps: true, ..Default::default() };
        let (page, long_strip) = (o.page_processing(ReaderMode::LeftToRight), o.page_processing(ReaderMode::LongStrip));
        assert_eq!((page.crops, page.shortens_gaps, page.detects_gaps), (true, false, false));
        assert_eq!((long_strip.crops, long_strip.shortens_gaps, long_strip.detects_gaps), (false, true, true));
        let o = ReaderOptions { crops_long_strips: true, crops_pages: true, color_inversion: ColorInversion::LightPages, ..Default::default() };
        let (page, long_strip) = (o.page_processing(ReaderMode::LeftToRight), o.page_processing(ReaderMode::LongStrip));
        let panels = ReaderOptions { reads_panels: true, ..Default::default() };
        let panel_settings = |mode| (panels.page_processing(mode).detects_panels, panels.page_processing(mode).is_right_to_left, panels.page_processing(mode).analysis_width());
        assert_eq!([ReaderMode::RightToLeft, ReaderMode::LeftToRight, ReaderMode::LongStrip].map(panel_settings), [(true, true, 600), (true, false, 600), (false, false, 200)]);
        // Empty rows above and below an image are part of the story, except in the mode that adds gaps anyway.
        assert!(!o.page_processing(ReaderMode::LongStripWithGaps).crops_sides_only);
        assert_eq!((page.crops_sides_only, long_strip.crops_sides_only, page.darkens_paper, long_strip.needs_colors()), (false, true, true, true));
        let strengths = |crops| {
            let o = ReaderOptions { crops_pages: crops, crops_long_strips: crops, page_crop_strength: CropStrength::Strong, long_strip_crop_strength: CropStrength::Light, ..Default::default() };
            [ReaderMode::LeftToRight, ReaderMode::LongStrip].map(|mode| o.page_processing(mode).crop_strength)
        };
        assert_eq!((strengths(true), strengths(false)), ([CropStrength::Strong, CropStrength::Light], [CropStrength::Medium; 2]));
        let by_hand = ReaderOptions { page_crop_strength: CropStrength::Custom, custom_crop: Some(CropMargins { left: 100, ..Default::default() }), crops_alike: true, ..o };
        let (page, long_strip) = (by_hand.page_processing(ReaderMode::LeftToRight), by_hand.page_processing(ReaderMode::LongStrip));
        assert_eq!((page.margins, page.matches_chapter, long_strip.margins, long_strip.matches_chapter), (by_hand.custom_crop, false, None, false));
        let alike = ReaderOptions { page_crop_strength: CropStrength::Light, ..by_hand };
        assert_eq!([true, false].map(|crops| ReaderOptions { crops_pages: crops, ..alike.clone() }.page_processing(ReaderMode::LeftToRight).matches_chapter), [true, false]);
        assert_eq!(alike.page_processing(ReaderMode::LeftToRight).margins, None);
        assert!(ReaderOptions::default().page_processing(ReaderMode::LeftToRight).is_empty(), "pages aren't processed by default");
    }
}
