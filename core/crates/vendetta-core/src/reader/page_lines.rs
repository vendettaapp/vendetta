//! Finds borders, empty stretches and the colour of the paper in a small copy of a page. The apps make the copy and cut the picture.

/// A small copy in shades of grey from 0 to 255, row by row, and how large the picture itself is.
#[derive(uniffi::Record)]
pub struct PageCopy {
    pub shades: Vec<u8>,
    /// Of the copy.
    pub width: u32,
    /// Of the picture, in pixels.
    pub full_width: u32,
    pub full_height: u32,
}

/// Rows of a picture, from the first up to the one after the last.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageRows {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageFrame {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PageCopy {
    fn width(&self) -> usize {
        self.width.max(1) as usize
    }
    fn height(&self) -> usize {
        self.shades.len() / self.width()
    }
    /// How many pixels of the picture one of the copy stands for.
    fn scale(&self) -> f64 {
        f64::from(self.full_width) / self.width() as f64
    }

    /// Rows that can go, to leave only a little of every long stretch that is all one shade.
    fn gaps(&self) -> Vec<std::ops::Range<usize>> {
        // A sixth of the width still reads as a pause.
        let (longest, kept) = (self.width() / 3, self.width() / 6);
        let mut gaps = vec![];
        let (mut start, mut first) = (0, None::<u8>);
        for y in 0..=self.height() {
            let now = if y < self.height() { self.shade(y) } else { None };
            if let (Some(first), Some(now)) = (first, now)
                && first.abs_diff(now) <= 6
            {
                continue;
            }
            if first.is_some() && y - start > longest {
                gaps.push(start + kept / 2..y - (kept - kept / 2));
            }
            (start, first) = (y, now);
        }
        gaps
    }
    /// The shade of a row that has only one.
    fn shade(&self, y: usize) -> Option<u8> {
        let (mut low, mut high) = (u8::MAX, u8::MIN);
        for &value in &self.shades[y * self.width()..(y + 1) * self.width()] {
            (low, high) = (low.min(value), high.max(value));
            if high - low > 10 {
                return None;
            }
        }
        Some(low)
    }

    /// The first and last column and row of what is left without the plain border. Nothing when there is only that.
    fn inside(&self) -> Option<[usize; 4]> {
        let at = |x: usize, y: usize| self.shades[y * self.width() + x];
        let row = |y: &usize| !is_plain(self.width(), |x| at(x, *y));
        let (top, bottom) = ((0..self.height()).find(row)?, (0..self.height()).rfind(row)?);
        let column = |x: &usize| !is_plain(bottom - top + 1, |y| at(*x, top + y));
        Some([(0..self.width()).find(column)?, (0..self.width()).rfind(column)?, top, bottom])
    }
}

/// Whether a line is all one shade, as black or white as paper is. Specks from scanning don't count.
fn is_plain(count: usize, shade: impl Fn(usize) -> u8) -> bool {
    let is_light = shade(count / 2) > 127;
    let marks = (0..count).map(shade).filter(|v| if is_light { *v < 225 } else { *v > 30 }).count();
    marks * 200 < count
}

/// The rows of a picture that stay when its long empty stretches go. Empty when there are none.
#[uniffi::export]
pub fn page_without_gaps(copy: PageCopy) -> Vec<PageRows> {
    let gaps = copy.gaps();
    if gaps.is_empty() {
        return vec![];
    }
    let full = |y: usize| ((y as f64 * copy.scale()) as u32).min(copy.full_height);
    let starts = std::iter::once(0).chain(gaps.iter().map(|g| full(g.end)));
    let ends = gaps.iter().map(|g| full(g.start)).chain([copy.full_height]);
    starts.zip(ends).filter(|(start, end)| start < end).map(|(start, end)| PageRows { start, end }).collect()
}

/// The picture without the plain border around it. Nothing when there is none worth cutting.
#[uniffi::export]
pub fn page_without_border(copy: PageCopy) -> Option<PageFrame> {
    let [left, right, top, bottom] = copy.inside()?;
    let (width, height) = (f64::from(copy.full_width), f64::from(copy.full_height));
    // A little of it stays.
    let low = |v: usize| (v as f64 * copy.scale() - 2.0).floor().max(0.0);
    let high = |v: usize, most: f64| ((v + 1) as f64 * copy.scale() + 2.0).ceil().min(most);
    let (x, y) = (low(left), low(top));
    let (w, h) = (high(right, width) - x, high(bottom, height) - y);
    // An almost empty page would become a huge speck.
    let is_worth_it = w > width * 0.3 && h > height * 0.2 && (w, h) != (width, height);
    is_worth_it.then_some(PageFrame { x: x as u32, y: y as u32, width: w as u32, height: h as u32 })
}

/// The colour along the edges, as `#rrggbb`. `pixels` is a square with four numbers for each pixel: red, green, blue, and one that doesn't matter.
#[uniffi::export]
pub fn paper_color(pixels: Vec<u8>) -> Option<String> {
    let side = (pixels.len() / 4).isqrt();
    let edge: Vec<_> = (0..side * side).filter(|i| i % side == 0 || i % side == side - 1 || *i < side || *i >= side * (side - 1)).collect();
    // The middle one of each, so that a drawing that runs off the page doesn't tint it.
    let middle = |channel: usize| {
        let mut all: Vec<_> = edge.iter().map(|i| pixels[i * 4 + channel]).collect();
        all.sort_unstable();
        all.get(all.len() / 2).copied()
    };
    Some(format!("#{:02x}{:02x}{:02x}", middle(0)?, middle(1)?, middle(2)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    type Shade = fn(usize, usize) -> u8;
    fn copy(width: usize, rows: &[(usize, Shade)]) -> PageCopy {
        let shades: Vec<u8> = rows.iter().flat_map(|(n, shade)| (0..*n).flat_map(move |y| (0..width).map(move |x| shade(x, y)))).collect();
        let height = shades.len() / width;
        PageCopy { shades, width: width as u32, full_width: width as u32 * 2, full_height: height as u32 * 2 }
    }
    const DRAWN: Shade = |x, y| if (x + y) % 2 == 0 { 0 } else { 255 };
    const WHITE: Shade = |_, _| 255;

    #[test]
    fn long_empty_stretches_get_short() {
        assert_eq!(page_without_gaps(copy(60, &[(10, DRAWN), (100, WHITE), (10, DRAWN)])), [PageRows { start: 0, end: 30 }, PageRows { start: 210, end: 240 }]);
        assert!(page_without_gaps(copy(60, &[(10, DRAWN), (15, WHITE), (10, DRAWN)])).is_empty());
    }
    #[test]
    fn borders_go_but_not_most_of_the_page() {
        let inner: Shade = |x, y| if (10..50).contains(&x) { DRAWN(x, y) } else { 255 };
        assert_eq!(page_without_border(copy(60, &[(10, WHITE), (60, inner), (20, WHITE)])), Some(PageFrame { x: 18, y: 18, width: 84, height: 124 }));
        assert_eq!(page_without_border(copy(60, &[(50, DRAWN)])), None, "nothing to cut");
        assert_eq!(page_without_border(copy(60, &[(50, WHITE)])), None, "nothing else on it");
        assert_eq!(page_without_border(copy(60, &[(50, WHITE), (4, DRAWN), (50, WHITE)])), None, "a speck");
    }
    #[test]
    fn paper_is_what_most_of_the_edge_is() {
        let pixels: Vec<u8> = (0..24 * 24).flat_map(|i| if i % 24 == 0 { [0, 0, 0, 0] } else { [250, 240, 230, 0] }).collect();
        assert_eq!(paper_color(pixels).as_deref(), Some("#faf0e6"));
        assert_eq!(paper_color(vec![]), None);
    }
}
