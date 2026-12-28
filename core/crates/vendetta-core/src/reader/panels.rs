//! Finds the panels of a page in reading order by splitting it along the empty gutters between them, which may be slanted.
//! Drawings that touch each other stay in one panel, so that no drawing is split or left out.

use crate::reader::page_edges::GrayscaleImage;

/// The bounds of a panel, as fractions of the page.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PagePanel {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}
impl PagePanel {
    fn area(&self) -> f64 {
        (self.right - self.left) * (self.bottom - self.top)
    }
    fn union(&self, other: &Self) -> Self {
        Self { left: self.left.min(other.left), top: self.top.min(other.top), right: self.right.max(other.right), bottom: self.bottom.max(other.bottom) }
    }
    /// Whether the panel is too small to be shown on its own.
    fn is_small(&self) -> bool {
        self.area() < 0.03 || self.right - self.left < 0.12 || self.bottom - self.top < 0.06
    }
    /// Whether this is only a small mark in the margin, such as a page number.
    fn is_page_number(&self) -> bool {
        self.area() < 0.004 && (self.top > 0.93 || self.bottom < 0.07)
    }
}

/// A line through the page along which it is split, either from left to right or from top to bottom.
#[derive(Debug, Clone, Copy)]
struct Gutter {
    is_horizontal: bool,
    /// The position at `middle`, and its change with every pixel along the line.
    position: f64,
    slope: f64,
    middle: f64,
}
impl Gutter {
    /// Whether a point is above or to the left of the line.
    fn is_before(&self, x: usize, y: usize) -> bool {
        let (parallel, perpendicular) = if self.is_horizontal { (x, y) } else { (y, x) };
        (perpendicular as f64) < self.position + self.slope * (parallel as f64 - self.middle)
    }
}

/// `[left, top, right, bottom]`, of which the last two are exclusive.
type Bounds = [usize; 4];

struct ContentMap {
    width: usize,
    height: usize,
    ink: Vec<bool>,
}

impl ContentMap {
    fn new(copy: &GrayscaleImage) -> Self {
        let width = copy.width.max(1) as usize;
        let height = copy.pixels.len() / width;
        let pixel = |x: usize, y: usize| copy.pixels[y * width + x];
        let mut edge: Vec<u8> = (0..width).flat_map(|x| [pixel(x, 0), pixel(x, height - 1)]).chain((0..height).flat_map(|y| [pixel(0, y), pixel(width - 1, y)])).collect();
        edge.sort_unstable();
        // The gutters are often black on pages with flashbacks.
        let is_dark = edge[edge.len() / 2] < 60;
        let mut pixels: Vec<u8> = copy.pixels.iter().map(|s| if is_dark { 255 - s } else { *s }).collect();
        let paper_index = pixels.len() * 95 / 100;
        let mut sorted = pixels.clone();
        let paper = *sorted.select_nth_unstable(paper_index).1;
        let ink = pixels.drain(..).map(|s| s < paper.saturating_sub(40)).collect();
        Self { width, height, ink }
    }

    /// The bounds of the drawing within `area` and on the given sides of the gutters. None if there is no drawing.
    fn content_bounds(&self, area: Bounds, sides: &[(Gutter, bool)]) -> Option<Bounds> {
        let mut found: Option<Bounds> = None;
        for y in area[1]..area[3] {
            for x in area[0]..area[2] {
                if self.ink[y * self.width + x] && is_inside(sides, x, y) {
                    let f = found.get_or_insert([x, y, x + 1, y + 1]);
                    *f = [f[0].min(x), f[1].min(y), f[2].max(x + 1), f[3].max(y + 1)];
                }
            }
        }
        found
    }

    /// The widest gutter through `area`. A straight one wins over slanted ones of the same width, which also fit into it.
    fn widest_gutter(&self, area: Bounds, sides: &[(Gutter, bool)], is_horizontal: bool) -> Option<Gutter> {
        let [left, top, right, bottom] = area;
        let (from, to, first, last) = if is_horizontal { (left, right, top, bottom) } else { (top, bottom, left, right) };
        let (length, middle) = (to - from, (from + to) as f64 / 2.0);
        let mut widest: Option<(f64, Gutter)> = None;
        for step in -16..=16 {
            let slope = f64::from(step) * 0.02;
            let is_empty = |at: usize| {
                let (mut drawn, mut visible) = (0, 0);
                for along in from..to {
                    let off = (at as f64 + slope * (along as f64 - middle)).round();
                    if off < first as f64 || off >= last as f64 {
                        continue;
                    }
                    let (x, y) = if is_horizontal { (along, off as usize) } else { (off as usize, along) };
                    if !is_inside(sides, x, y) {
                        continue;
                    }
                    visible += 1;
                    drawn += usize::from(self.ink[y * self.width + x]);
                    // Most lines are ruled out after a few pixels. Small specks are allowed.
                    if drawn * 150 > length {
                        return false;
                    }
                }
                visible * 100 >= length * 85
            };
            let mut start = None;
            for at in first..=last {
                match (start, at < last && is_empty(at)) {
                    (None, true) => start = Some(at),
                    (Some(run_start), false) => {
                        start = None;
                        let size = (at - run_start) as f64 - slope.abs() * 12.0;
                        // An empty area at the edge doesn't separate panels.
                        if at - run_start > 1 && run_start > first && at < last && widest.is_none_or(|b| size > b.0) {
                            widest = Some((size, Gutter { is_horizontal, position: (run_start + at) as f64 / 2.0, slope, middle }));
                        }
                    }
                    _ => {}
                }
            }
        }
        widest.map(|b| b.1)
    }

    fn split_panels(&self, area: Bounds, sides: &mut Vec<(Gutter, bool)>, is_right_to_left: bool, panels: &mut Vec<Bounds>) {
        let Some(area) = self.content_bounds(area, sides) else { return };
        let gutter = if sides.len() > 8 { None } else { self.widest_gutter(area, sides, true).or_else(|| self.widest_gutter(area, sides, false)) };
        let Some(gutter) = gutter else { return panels.push(area) };
        // Rows are read from top to bottom, and panels next to each other in the reading direction.
        for is_before in if is_right_to_left && !gutter.is_horizontal { [false, true] } else { [true, false] } {
            sides.push((gutter, is_before));
            self.split_panels(area, sides, is_right_to_left, panels);
            sides.pop();
        }
    }
}

fn is_inside(sides: &[(Gutter, bool)], x: usize, y: usize) -> bool {
    sides.iter().all(|(gutter, is_before)| gutter.is_before(x, y) == *is_before)
}

/// The panels in reading order. Empty if the page should be read as a whole.
pub(crate) fn find_panels(copy: &GrayscaleImage, is_right_to_left: bool) -> Vec<PagePanel> {
    if copy.pixels.len() < copy.width as usize * 20 || copy.width < 20 {
        return vec![];
    }
    let content = ContentMap::new(copy);
    let mut found = vec![];
    content.split_panels([0, 0, content.width, content.height], &mut vec![], is_right_to_left, &mut found);
    let (width, height) = (content.width as f64, content.height as f64);
    let bounds = found.iter().map(|b| PagePanel { left: b[0] as f64 / width, top: b[1] as f64 / height, right: b[2] as f64 / width, bottom: b[3] as f64 / height });
    let mut panels: Vec<_> = bounds.filter(|p| !p.is_page_number()).collect();
    // A small drawing in a gutter is added to the panel that has to grow the least for it.
    while let Some(i) = panels.iter().position(PagePanel::is_small).filter(|_| panels.len() > 1) {
        let small = panels.remove(i);
        let growth = |p: &PagePanel| p.union(&small).area() - p.area();
        if let Some(closest) = panels.iter_mut().min_by(|a, b| growth(a).total_cmp(&growth(b))) {
            *closest = closest.union(&small);
        }
    }
    if !(2..=14).contains(&panels.len()) {
        return vec![];
    }
    const MARGIN: f64 = 0.01;
    panels.iter().map(|p| PagePanel { left: (p.left - MARGIN).max(0.0), top: (p.top - MARGIN).max(0.0), right: (p.right + MARGIN).min(1.0), bottom: (p.bottom + MARGIN).min(1.0) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of 300 by 420 with frames around these panels, each with its four corners.
    fn page(panels: &[[(f64, f64); 4]], ink: u8, paper: u8) -> GrayscaleImage {
        let mut pixels = vec![paper; 300 * 420];
        for corners in panels {
            for i in 0..4 {
                let ((x0, y0), (x1, y1)) = (corners[i], corners[(i + 1) % 4]);
                for step in 0..=1000 {
                    let fraction = f64::from(step) / 1000.0;
                    let (x, y) = ((x0 + (x1 - x0) * fraction) as usize, (y0 + (y1 - y0) * fraction) as usize);
                    pixels[y.min(419) * 300 + x.min(299)] = ink;
                }
            }
        }
        GrayscaleImage { pixels, width: 300, original_width: 1200, original_height: 1680 }
    }
    fn square(left: f64, top: f64, right: f64, bottom: f64) -> [(f64, f64); 4] {
        [(left, top), (right, top), (right, bottom), (left, bottom)]
    }
    /// The centers of the panels in tenths of the page.
    fn centers(panels: &[PagePanel]) -> Vec<(i32, i32)> {
        panels.iter().map(|p| (((p.left + p.right) * 5.0).round() as i32, ((p.top + p.bottom) * 5.0).round() as i32)).collect()
    }

    #[test]
    fn panels_are_in_reading_order() {
        // Two panels at the top, and below them a high one with two next to it.
        let panels = [square(10., 10., 140., 130.), square(150., 10., 290., 130.), square(150., 140., 290., 410.), square(10., 140., 140., 270.), square(10., 280., 140., 410.)];
        let copy = page(&panels, 0, 255);
        assert_eq!(centers(&find_panels(&copy, true)), [(7, 2), (3, 2), (7, 7), (3, 5), (3, 8)]);
        assert_eq!(centers(&find_panels(&copy, false)), [(3, 2), (7, 2), (3, 5), (3, 8), (7, 7)]);
        assert_eq!(find_panels(&page(&panels, 255, 0), true).len(), 5, "white frames on black");
        let first = find_panels(&copy, true)[0];
        assert!(first.left < 0.5 && first.right > 290.0 / 300.0 && first.bottom > 130.0 / 420.0, "the frame is included: {first:?}");
    }

    #[test]
    fn slanted_gutters_are_found() {
        let panels = [[(10., 10.), (290., 10.), (290., 180.), (10., 130.)], [(10., 140.), (290., 190.), (290., 410.), (10., 410.)]];
        assert_eq!(centers(&find_panels(&page(&panels, 0, 255), true)), [(5, 2), (5, 7)]);
    }

    #[test]
    fn pages_without_gutters_have_no_panels() {
        assert!(find_panels(&page(&[], 0, 255), true).is_empty(), "an empty page");
        assert!(find_panels(&page(&[square(10., 10., 290., 410.)], 0, 255), true).is_empty(), "a single panel");
        assert!(find_panels(&GrayscaleImage { pixels: vec![], width: 300, original_width: 0, original_height: 0 }, true).is_empty());
    }

    #[test]
    fn small_drawings_are_added_to_a_panel() {
        // A small speech bubble between two panels, one that covers both, and a page number.
        let two = [square(10., 10., 290., 180.), square(10., 220., 290., 380.)];
        let found = find_panels(&page(&[two[0], two[1], square(100., 190., 130., 205.), square(145., 405., 155., 412.)], 0, 255), true);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().any(|p| p.top < 0.47 && p.bottom > 0.48), "{found:?}");
        assert!(find_panels(&page(&[two[0], two[1], square(100., 150., 200., 300.)], 0, 255), true).is_empty(), "a bubble across both panels connects them");
    }
}
