//! Finds the pages of a comic whose pages were glued together, and maybe cut again at other heights. The images are treated as one strip. Its pages
//! end where a page can end: in an empty band or at a line where the whole drawing changes. Panels end there too, so the height decides: that of
//! most pages, or half of it for a double page. A true strip has such places as well, but not at these distances again and again. Pages with
//! another height, such as a cover, are found by the pages next to them. What stays unclear isn't separated.

use std::ops::Range;

use super::grayscale::Gray;
use super::page_edges::{GrayscaleImage, RowRange};

/// The width of the copies in which pages are searched. Rows and heights below count in their pixels.
const WIDTH: usize = 400;
/// Each row is compared in this many blocks, so that a change in one part of it says nothing about the rest.
const BLOCKS: usize = 16;
/// This many rows on each side decide what a line between two rows looks like.
const CONTEXT: usize = 5;
/// The heights of a page that are tried, as multiples of its width.
const RATIOS: Range<f64> = 1.25..1.75;
/// How much the height of a page may differ from that of the others.
const HEIGHT_TOLERANCE: f64 = 0.012;
/// What a part of the strip costs that is no page. A page earns the weight of its ends, up to `CLEAR_END`.
const OTHER_PART_COST: f64 = 1.5;
/// What a page costs that goes on in an image that has nothing to do with the last one.
const BREAK_COST: f64 = 1.5;
/// The weight of an end that nearly always is one of a page.
const CLEAR_END: f64 = 1.2;
/// The weight of an end that nearly always is one of a panel.
const WEAK_END: f64 = 0.2;
/// How much better the pages have to fit than the same drawings in another order, in standard deviations.
const MIN_SURPRISE: f64 = 3.5;
/// How often the parts of the strip are shuffled, to see what the same drawings reach by chance.
const SHUFFLES: usize = 16;

/// Rows of an image, in its own pixels.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PagePiece {
    pub image: u32,
    pub rows: RowRange,
}

impl PagePiece {
    pub(crate) fn new(image: usize, start: u32, end: u32) -> Self {
        Self { image: image as u32, rows: RowRange { start, end } }
    }
}

/// A page of the original comic. Its pieces belong below each other, all in the width of the first one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RebuiltPage {
    pub pieces: Vec<PagePiece>,
}

/// How many blocks have a drawing that goes on across the line between two rows, how many change there, and how many are empty on both sides.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Line {
    continuing: u8,
    changing: u8,
    empty: u8,
}
impl Line {
    fn is_empty(self) -> bool {
        usize::from(self.empty) + 1 >= BLOCKS
    }
    /// The drawing ends here and another one begins.
    fn is_hard_edge(self) -> bool {
        !self.is_empty() && self.continuing <= 1 && self.changing >= 9
    }
}

/// What is kept of an image: enough to find pages, without its pixels.
pub(crate) struct MeasuredImage {
    width: u32,
    pub(super) height: u32,
    /// The lines above each row, and the one below the last row.
    lines: Vec<Line>,
    /// The gray value of each row.
    tones: Vec<u8>,
    top: Gray,
    bottom: Gray,
}

impl MeasuredImage {
    /// None for an image without pixels, or if it is little more than a line.
    pub(crate) fn new(copy: GrayscaleImage) -> Option<Self> {
        let (width, height) = (copy.original_width, copy.original_height);
        let copy = Gray::new(copy.pixels, copy.width as usize).filter(|_| height / 200 <= width)?;
        let rows = (WIDTH as f64 * f64::from(height) / f64::from(width.max(1))).round().max(1.0) as usize;
        let copy = copy.resized(WIDTH, rows);
        let edge = rows.min(2 * CONTEXT);
        let median = |y: usize| {
            let mut row = copy.row(y).to_vec();
            *row.select_nth_unstable(WIDTH / 2).1
        };
        let rows_with_blocks = RowBlocks::new(&copy);
        Some(Self {
            width,
            height,
            lines: (0..=rows).map(|y| rows_with_blocks.line(y)).collect(),
            tones: (0..rows).map(median).collect(),
            top: copy.cropped(0, 0, WIDTH, edge),
            bottom: copy.cropped(0, rows - edge, WIDTH, edge),
        })
    }
    fn rows(&self) -> usize {
        self.tones.len()
    }
    pub(crate) fn height_ratio(&self) -> f64 {
        f64::from(self.height) / f64::from(self.width.max(1))
    }
}

/// The rows of an image with the mean and the deviation of each block.
struct RowBlocks<'a> {
    image: &'a Gray,
    blocks: Vec<[(f32, f32); BLOCKS]>,
}
impl<'a> RowBlocks<'a> {
    const SIZE: usize = WIDTH / BLOCKS;

    fn new(image: &'a Gray) -> Self {
        let block = |row: &[u8], i: usize| {
            let values = &row[i * Self::SIZE..(i + 1) * Self::SIZE];
            let mean = values.iter().map(|v| f32::from(*v)).sum::<f32>() / Self::SIZE as f32;
            (mean, (values.iter().map(|v| (f32::from(*v) - mean).powi(2)).sum::<f32>() / Self::SIZE as f32).sqrt())
        };
        Self { image, blocks: (0..image.height).map(|y| std::array::from_fn(|i| block(image.row(y), i))).collect() }
    }
    fn correlation(&self, a: usize, b: usize, block: usize) -> f32 {
        let values = |y: usize| self.image.row(y)[block * Self::SIZE..(block + 1) * Self::SIZE].iter();
        let ((mean_a, deviation_a), (mean_b, deviation_b)) = (self.blocks[a][block], self.blocks[b][block]);
        let product = values(a).zip(values(b)).map(|(a, b)| (f32::from(*a) - mean_a) * (f32::from(*b) - mean_b)).sum::<f32>() / Self::SIZE as f32;
        product / (deviation_a * deviation_b).max(0.01)
    }
    /// The line above row `y`. The rows next to it are left out, as a cut leaves them blurred.
    fn line(&self, y: usize) -> Line {
        let last = self.image.height - 1;
        let (above, below) = (y.saturating_sub(2).min(last), (y + 1).min(last));
        let (far_above, far_below) = (y.saturating_sub(CONTEXT).min(last), (y + CONTEXT - 1).min(last));
        let mut line = Line::default();
        for i in 0..BLOCKS {
            let ((mean_a, deviation_a), (mean_b, deviation_b)) = (self.blocks[above][i], self.blocks[below][i]);
            let difference = (mean_a - mean_b).abs();
            let (is_flat_above, is_flat_below) = (deviation_a < 5.0, deviation_b < 5.0);
            if is_flat_above && is_flat_below && difference < 6.0 {
                line.empty += 1;
                continue;
            }
            let correlation = self.correlation(above, below, i);
            if is_flat_above == is_flat_below && if is_flat_above { difference < 12.0 } else { correlation > 0.6 && difference < 25.0 } {
                line.continuing += 1;
                continue;
            }
            // A drawing that changes in every row says nothing.
            let usual_difference = (self.blocks[far_above][i].0 - mean_a).abs().min((mean_b - self.blocks[far_below][i].0).abs());
            let usual_correlation = || self.correlation(far_above, above, i).max(self.correlation(below, far_below, i));
            if difference > usual_difference + 10.0 || correlation < usual_correlation() - 0.3 {
                line.changing += 1;
            }
        }
        line
    }
}

/// What an image has to do with the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seam {
    Empty,
    /// The drawing goes on.
    Continuing,
    Break,
}

impl Seam {
    pub(super) fn between(above: &MeasuredImage, below: &MeasuredImage) -> Self {
        let rows = Gray { pixels: [above.bottom.row(above.bottom.height - 1), below.top.row(0)].concat(), width: WIDTH, height: 2 };
        let rows = RowBlocks::new(&rows);
        let (mut empty, mut continuing) = (0, 0);
        for i in 0..BLOCKS {
            let ((mean_a, deviation_a), (mean_b, deviation_b)) = (rows.blocks[0][i], rows.blocks[1][i]);
            let difference = (mean_a - mean_b).abs();
            if deviation_a < 5.0 && deviation_b < 5.0 && difference < 8.0 {
                empty += 1;
            } else if difference < 30.0 && rows.correlation(0, 1, i) > 0.6 {
                continuing += 1;
            }
        }
        if empty + 1 >= BLOCKS {
            Self::Empty
        } else if continuing >= 3 && continuing * 2 >= BLOCKS - empty {
            Self::Continuing
        } else {
            Self::Break
        }
    }
}

/// Rows of the strip in which a page can end.
#[derive(Debug, Clone, Copy)]
struct PossibleEnd {
    first: usize,
    last: usize,
    /// How much it looks like the end of a page.
    weight: f64,
    is_empty: bool,
    /// Two images that have nothing to do with each other, or an end of the strip.
    is_break: bool,
}
impl PossibleEnd {
    fn size(&self) -> usize {
        self.last - self.first
    }
    fn is_clear(&self) -> bool {
        !self.is_empty && self.weight >= CLEAR_END
    }
}

/// A part of the strip between two possible ends.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    from: usize,
    to: usize,
    kind: PartKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartKind {
    Page,
    /// Two pages next to each other in the width of one, so they have half its height.
    DoublePage,
    Other,
}
impl PartKind {
    fn is_page(self) -> bool {
        self != Self::Other
    }
    fn height(self, page_height: f64) -> Option<f64> {
        match self {
            Self::Page => Some(page_height),
            Self::DoublePage => Some(page_height / 2.0),
            Self::Other => None,
        }
    }
}

/// All images of a chapter below each other.
struct Strip {
    /// Where each image starts, and the end of the last one.
    starts: Vec<usize>,
    seams: Vec<Seam>,
    lines: Vec<Line>,
    tones: Vec<u8>,
    ends: Vec<PossibleEnd>,
}

impl Strip {
    fn new(images: &[&MeasuredImage]) -> Self {
        let (mut starts, mut lines, mut tones) = (vec![0], vec![], vec![]);
        for image in images {
            // The line between two images is computed below.
            lines.pop();
            lines.extend_from_slice(&image.lines);
            tones.extend_from_slice(&image.tones);
            starts.push(tones.len());
        }
        for (pair, start) in images.windows(2).zip(&starts[1..]) {
            let (above, below) = (&pair[0].bottom, &pair[1].top);
            let rows = Gray { pixels: [&*above.pixels, &below.pixels].concat(), width: WIDTH, height: above.height + below.height };
            let rows = RowBlocks::new(&rows);
            for y in (above.height + 1).saturating_sub(CONTEXT).max(1)..(above.height + CONTEXT).min(above.height + below.height) {
                lines[start + y - above.height] = rows.line(y);
            }
        }
        let seams: Vec<_> = images.windows(2).map(|pair| Seam::between(pair[0], pair[1])).collect();
        let ends = possible_ends(&lines, &starts, &seams);
        Self { starts, seams, lines, tones, ends }
    }
    fn height(&self) -> usize {
        self.tones.len()
    }
    /// What the strip looks like at a row where a page ends if all are equally high.
    fn equal_end(&self, row: f64) -> EqualEnd {
        let row = row.round() as usize;
        let lines = &self.lines[row.saturating_sub(1)..(row + 2).min(self.lines.len())];
        if lines.iter().any(|line| line.continuing <= 1 && line.changing >= 4) {
            EqualEnd::Changing
        } else if lines.iter().any(|line| line.continuing <= 1 || line.changing > line.continuing) {
            EqualEnd::Unclear
        } else {
            EqualEnd::Continuing
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EqualEnd {
    Changing,
    Continuing,
    /// Such as empty paper.
    Unclear,
}

fn possible_ends(lines: &[Line], starts: &[usize], seams: &[Seam]) -> Vec<PossibleEnd> {
    let height = lines.len() - 1;
    let border = |row: usize| PossibleEnd { first: row, last: row, weight: CLEAR_END, is_empty: false, is_break: true };
    let mut ends = vec![border(0)];
    let mut y = 1;
    while y < height {
        let is_same: fn(Line) -> bool = if lines[y].is_empty() { Line::is_empty } else { Line::is_hard_edge };
        if !is_same(lines[y]) {
            y += 1;
            continue;
        }
        let last = (y..height).take_while(|y| is_same(lines[*y])).last().unwrap_or(y);
        ends.push(if lines[y].is_empty() {
            PossibleEnd { first: y, last, weight: 0.6 + (last - y).min(40) as f64 / 100.0, is_empty: true, is_break: false }
        } else {
            // The rows next to the edge differ, too.
            let most = (y..=last).map(|y| lines[y].changing).max().unwrap_or(0);
            let strongest: Vec<_> = (y..=last).filter(|y| lines[*y].changing == most).collect();
            let strongest = strongest[strongest.len() / 2];
            PossibleEnd { first: strongest, last: strongest, weight: WEAK_END, is_empty: false, is_break: false }
        });
        y = last + 1;
    }
    for i in (1..ends.len()).filter(|i| !ends[*i].is_empty).collect::<Vec<_>>() {
        // The frame of a panel and the gap next to it are several edges close to each other. Where two pages meet, there is only one.
        let row = ends[i].first;
        let distance = (row - ends[i - 1].last).min(ends.get(i + 1).map_or(height + CONTEXT, |next| next.first) - row);
        let rows = lines[row.saturating_sub(6)..(row + 7).min(lines.len())].iter().filter(|line| line.changing >= 5).count();
        ends[i].weight = match rows {
            0..=3 if !(4..16).contains(&distance) => CLEAR_END,
            4 if distance >= 16 => CLEAR_END,
            0..=6 if distance >= 8 => 0.8,
            0..=8 if distance >= 16 => 0.5,
            _ => WEAK_END,
        };
    }
    for (start, _) in starts[1..].iter().zip(seams).filter(|(_, seam)| **seam == Seam::Break) {
        // Also a band around it, as two ends can't overlap.
        ends.retain(|end| !(end.first..=end.last).contains(start) || end.is_break);
        ends.insert(ends.partition_point(|end| end.first <= *start), border(*start));
    }
    ends.push(border(height));
    ends
}

/// The best way to divide the strip into pages of this height and other parts, and its score.
fn divide(ends: &[PossibleEnd], page_height: f64, mut count_break: impl FnMut(usize) -> usize) -> (f64, Vec<Part>) {
    let tolerance = HEIGHT_TOLERANCE * page_height;
    let mut best = vec![(f64::NEG_INFINITY, 0, PartKind::Other); ends.len()];
    best[0].0 = 0.0;
    let (mut best_before, mut nearest) = (0, 0);
    // How many breaks there are up to each end.
    let mut breaks = Vec::with_capacity(ends.len());
    breaks.push(0);
    for (j, end) in ends.iter().enumerate().skip(1) {
        breaks.push(breaks[j - 1] + count_break(j));
        let mut choice = (best[best_before].0 - OTHER_PART_COST, best_before, PartKind::Other);
        while nearest < j && (end.first as f64 - ends[nearest].last as f64) > page_height + tolerance {
            nearest += 1;
        }
        for (i, start) in ends.iter().enumerate().take(j).skip(nearest) {
            let (shortest, longest) = (end.first as f64 - start.last as f64, end.last as f64 - start.first as f64);
            if longest < page_height / 2.0 - tolerance {
                break;
            }
            let weight = f64::midpoint(start.weight, end.weight);
            let (kind, height, weight) = if longest >= page_height - tolerance {
                (PartKind::Page, page_height, weight)
            } else {
                (PartKind::DoublePage, page_height / 2.0, weight / 2.0 - 0.15)
            };
            let difference = (shortest - height).max(height - longest).max(0.0) / tolerance;
            let is_broken = breaks[j - 1] > breaks[i];
            let score = best[i].0 + weight - 0.3 * difference - if is_broken { BREAK_COST } else { 0.0 };
            if difference <= 1.0 && score > choice.0 {
                choice = (score, i, kind);
            }
        }
        best[j] = choice;
        if choice.0 > best[best_before].0 {
            best_before = j;
        }
    }
    let (mut parts, mut to) = (vec![], ends.len() - 1);
    while to > 0 {
        let (_, from, kind) = best[to];
        parts.push(Part { from, to, kind });
        to = from;
    }
    parts.reverse();
    (best[ends.len() - 1].0, parts)
}

fn page_heights(step: f64) -> impl Iterator<Item = f64> {
    let count = ((RATIOS.end - RATIOS.start) / step).ceil() as usize;
    (0..count).map(move |i| (RATIOS.start + i as f64 * step) * WIDTH as f64)
}

/// The pages of the strip that were found, and how sure that is.
struct Division {
    page_height: f64,
    parts: Vec<Part>,
    /// By how many standard deviations the score is better than those of the same drawings in another order.
    surprise: f64,
}

impl Division {
    fn best(strip: &Strip) -> Option<Self> {
        let ends = &strip.ends;
        if ends.len() < 5 {
            return None;
        }
        let height = strip.height() as f64;
        let divisions = page_heights(0.006).map(|page_height| {
            let (score, parts) = divide(ends, page_height, |i| usize::from(ends[i].is_break));
            (score * page_height / height, page_height, parts)
        });
        let (score, page_height, parts) = divisions.max_by(|a, b| a.0.total_cmp(&b.0))?;

        let mut random = Random(1);
        let shuffled: Vec<f64> = (0..SHUFFLES)
            .map(|_| {
                let ends = shuffled(ends, &mut random);
                page_heights(0.012).map(|page_height| divide(&ends, page_height, |_| 0).0 * page_height / height).fold(f64::NEG_INFINITY, f64::max)
            })
            .collect();
        let mean = shuffled.iter().sum::<f64>() / SHUFFLES as f64;
        let deviation = (shuffled.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / SHUFFLES as f64).sqrt();
        // A few shuffles don't know their deviation well.
        Some(Self { page_height, parts, surprise: (score - mean) / (deviation + 0.04) })
    }

    /// The row of each end, as near to the same page height as the empty bands allow.
    fn rows(&self, ends: &[PossibleEnd]) -> Vec<f64> {
        let used: Vec<_> = std::iter::once(0).chain(self.parts.iter().map(|part| part.to)).map(|i| ends[i]).collect();
        let mut rows: Vec<f64> = used.iter().map(|end| f64::midpoint(end.first as f64, end.last as f64)).collect();
        for _ in 0..30 {
            for i in 0..rows.len() {
                let height = |part: usize| self.parts.get(part)?.kind.height(self.page_height);
                let above = i.checked_sub(1).and_then(height).map(|height| rows[i - 1] + height);
                let below = height(i).map(|height| rows[i + 1] - height);
                let wanted = match (above, below) {
                    (Some(above), Some(below)) => f64::midpoint(above, below),
                    (Some(row), None) | (None, Some(row)) => row,
                    (None, None) => continue,
                };
                rows[i] = wanted.clamp(used[i].first as f64, used[i].last as f64);
            }
        }
        rows
    }
}

/// The same drawings and bands in another order.
fn shuffled(ends: &[PossibleEnd], random: &mut Random) -> Vec<PossibleEnd> {
    let mut drawings: Vec<_> = ends.windows(2).map(|pair| pair[1].first - pair[0].last).collect();
    random.shuffle(&mut drawings);
    let mut result = ends.to_vec();
    let last = result.len() - 1;
    random.shuffle(&mut result[1..last]);
    let mut row = 0;
    for (i, end) in result.iter_mut().enumerate() {
        let size = end.size();
        end.first = row + if i == 0 { 0 } else { drawings[i - 1] };
        end.last = end.first + size;
        row = end.last;
    }
    result
}

/// Always the same numbers, so that a chapter always gets the same pages.
struct Random(u64);
impl Random {
    /// `SplitMix64`.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, (self.next() % (i as u64 + 1)) as usize);
        }
    }
}

/// Which parts really are pages. The others stay as they are.
fn sure_pages(strip: &Strip, division: &Division, rows: &[f64]) -> Vec<bool> {
    let (ends, parts) = (&strip.ends, &division.parts);
    let is_between_clear_ends = |part: &Part| ends[part.from].is_clear() && ends[part.to].is_clear();
    // One or two parts with the right height can be a coincidence.
    let mut is_sure: Vec<_> = parts.iter().map(|part| part.kind == PartKind::Page && is_between_clear_ends(part)).collect();
    let mut i = 0;
    while i < parts.len() {
        let count = parts[i..].iter().take_while(|part| part.kind.is_page()).count();
        let run = &parts[i..i + count];
        let whole_pages = run.iter().filter(|part| part.kind == PartKind::Page).count();
        if count >= 3 && whole_pages >= 2 || count > 0 && ends[run[0].from].is_break && ends[run[count - 1].to].is_break {
            is_sure[i..i + count].fill(true);
        }
        i += count.max(1);
    }

    // The ends have to look like those of the other pages: the same paper, and about as much of it.
    let tone = |end: &PossibleEnd| strip.tones[usize::midpoint(end.first, end.last).min(strip.height() - 1)];
    let inner: Vec<_> = parts.windows(2).filter(|pair| pair.iter().all(|part| part.kind.is_page())).map(|pair| ends[pair[0].to]).collect();
    let usual_size = median(inner.iter().map(PossibleEnd::size).collect()).unwrap_or(0);
    let paper = median(inner.iter().filter(|end| end.size() > 2).map(tone).collect());
    let is_usual = |end: &PossibleEnd| match end.size() {
        _ if end.is_clear() => true,
        size if usual_size < 4 => size <= 6,
        size => size > 2 && size * 2 >= usual_size && paper.is_some_and(|paper| tone(end).abs_diff(paper) <= 25),
    };
    for i in 1..parts.len() {
        let (end, kinds) = (&ends[parts[i].from], [parts[i - 1].kind, parts[i].kind]);
        // Half the height of a page is much more often that of some panels.
        let is_doubtful = kinds == [PartKind::DoublePage; 2] && !end.is_clear();
        let is_weak = !end.is_empty && end.weight <= WEAK_END && !(is_sure[i - 1] && is_sure[i] && kinds == [PartKind::Page; 2]);
        if is_doubtful || is_weak || !is_usual(end) {
            is_sure[i - 1] = false;
            is_sure[i] = false;
        }
    }

    // A single image that has nothing to do with its neighbors and another height is an ad or a cover. It stays whole.
    let is_separate = |image: usize| (image == 0 || strip.seams[image - 1] == Seam::Break) && strip.seams.get(image).is_none_or(|seam| *seam == Seam::Break);
    let has_other_height = |rows: usize| {
        let pages = rows as f64 / division.page_height;
        pages < 2.1 && (pages - pages.round()).abs().min((pages - 0.5).abs()) > 0.03
    };
    for (image, bounds) in strip.starts.windows(2).enumerate() {
        let (start, end) = (bounds[0] as f64, bounds[1] as f64);
        if !is_separate(image) || !has_other_height(bounds[1] - bounds[0]) {
            continue;
        }
        for (i, is_sure) in is_sure.iter_mut().enumerate() {
            *is_sure &= rows[i] >= end - 4.0 || rows[i + 1] <= start + 4.0;
        }
    }
    is_sure
}

fn median<T: Ord + Copy>(mut values: Vec<T>) -> Option<T> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

/// The exact pages if all images are multiples of one page height, with another drawing at each multiple. Most chapters with glued pages are like
/// this, and then a few pages are enough. A strip that was cut into equal images has drawings that go on there.
fn equal_pages(images: &[&MeasuredImage], strip: &Strip) -> Option<Vec<RebuiltPage>> {
    let heights: Vec<f64> = images.iter().map(|image| image.height_ratio() * WIDTH as f64).collect();
    // How many pages an image has. None if it isn't a multiple of the height, such as an ad.
    let page_count = |height: f64, page_height: f64| {
        let count = (height / page_height).round();
        (count >= 1.0 && (height - count * page_height).abs() < 1.0).then_some(count as usize)
    };
    let inner_rows = |page_height: f64| {
        let pages = heights.iter().zip(&strip.starts).filter_map(move |(height, start)| Some((height, *start as f64, page_count(*height, page_height)?)));
        pages.flat_map(|(height, start, count)| (1..count).map(move |i| start + height * i as f64 / count as f64))
    };
    let changing_ends = |page_height: f64| {
        // A cover or an ad may have another height, but not an image with several pages.
        let is_known = heights.iter().all(|height| page_count(*height, page_height).is_some() || *height < 1.8 * page_height);
        let ends: Vec<_> = inner_rows(page_height).map(|row| strip.equal_end(row)).collect();
        let changing = ends.iter().filter(|end| **end == EqualEnd::Changing).count();
        let is_certain = is_known && changing >= 3 && changing * 10 >= ends.len() * 6 && !ends.contains(&EqualEnd::Continuing) && !strip.seams.contains(&Seam::Continuing);
        is_certain.then_some((changing, page_height))
    };
    let mut different: Vec<f64> = heights.clone();
    different.sort_by(f64::total_cmp);
    different.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let page_heights = different.iter().flat_map(|height| {
        let range = (height / (RATIOS.end * WIDTH as f64)).ceil().max(1.0) as usize..=(height / (RATIOS.start * WIDTH as f64)) as usize;
        range.map(move |count| height / count as f64)
    });
    let (_, page_height) = page_heights.filter_map(changing_ends).max_by_key(|(changing, _)| *changing)?;

    let pages = images.iter().zip(&heights).enumerate().flat_map(|(i, (image, height))| {
        let count = page_count(*height, page_height).unwrap_or(1) as u64;
        let row = move |part: u64| (u64::from(image.height) * part / count) as u32;
        (0..count).map(move |part| RebuiltPage { pieces: vec![PagePiece::new(i, row(part), row(part + 1))] })
    });
    Some(pages.collect())
}

/// The pages of a chapter whose images don't end where its pages do. Every row of every image is in exactly one page.
/// None if the images are fine as they are, or if it isn't clear enough.
pub(crate) fn rebuilt_pages(images: &[&MeasuredImage]) -> Option<Vec<RebuiltPage>> {
    if images.is_empty() {
        return None;
    }
    let strip = Strip::new(images);
    if let Some(pages) = equal_pages(images, &strip) {
        return Some(pages);
    }
    if are_mostly_pages(images, &strip.seams) {
        return None;
    }
    let division = Division::best(&strip)?;
    let is_too_long = |bounds: &[usize]| (bounds[1] - bounds[0]) as f64 > 1.6 * division.page_height;
    let needs_change = strip.seams.contains(&Seam::Continuing) || strip.starts.windows(2).any(is_too_long);
    let rows = division.rows(&strip.ends);
    let is_sure = sure_pages(&strip, &division, &rows);
    if !needs_change || division.surprise < MIN_SURPRISE || is_sure.iter().filter(|s| **s).count() < 3 {
        return None;
    }
    let cuts = cuts(&strip, &division, &rows, &is_sure);
    let pages: Vec<_> = cuts.windows(2).map(|cut| page(images, &strip.starts, cut[0]..cut[1])).filter(|page| !page.pieces.is_empty()).collect();
    let is_whole = |page: &RebuiltPage| matches!(&page.pieces[..], [piece] if piece.rows.start == 0 && piece.rows.end == images[piece.image as usize].height);
    (!pages.iter().all(is_whole)).then_some(pages)
}

/// Whether most images are pages of the same height already. The others are ads, covers and longer pages.
fn are_mostly_pages(images: &[&MeasuredImage], seams: &[Seam]) -> bool {
    let ratios: Vec<_> = images.iter().map(|image| image.height_ratio()).filter(|ratio| (1.2..1.8).contains(ratio)).collect();
    let most = ratios.iter().map(|a| ratios.iter().filter(|b| (a - **b).abs() < 0.01).count()).max().unwrap_or(0);
    // The drawings go on between the images of a strip that was cut at this height.
    let continuing = seams.iter().filter(|seam| **seam == Seam::Continuing).count();
    2 * most >= images.len() && 5 * continuing <= seams.len()
}

/// The rows where the pages start, and the end of the last one.
fn cuts(strip: &Strip, division: &Division, rows: &[f64], is_sure: &[bool]) -> Vec<f64> {
    let page_height = division.page_height;
    let mut rows = rows.to_vec();
    // Images that end where pages do say exactly how high these are.
    for bounds in strip.starts.windows(2) {
        let find = |start: usize| rows.iter().position(|row| (row - start as f64).abs() <= 4.0);
        let Some((first, last)) = find(bounds[0]).zip(find(bounds[1])).filter(|(first, last)| last > first) else { continue };
        let heights: Option<Vec<f64>> = (first..last).map(|i| division.parts[i].kind.height(1.0).filter(|_| is_sure[i])).collect();
        let Some(heights) = heights else { continue };
        let scale = (bounds[1] - bounds[0]) as f64 / heights.iter().sum::<f64>();
        let exact: Vec<f64> = heights.iter().scan(bounds[0] as f64, |row, height| Some(std::mem::replace(row, *row + height * scale))).collect();
        if exact.iter().zip(&rows[first..]).all(|(exact, row)| (exact - row).abs() <= 3.0) {
            rows[first..last].copy_from_slice(&exact);
        }
    }
    let mut cuts = vec![0.0];
    let mut i = 0;
    while i < is_sure.len() {
        let count = is_sure[i..].iter().take_while(|sure| !**sure).count();
        if count > 0 {
            // Drawings that were cut are joined, but never more than two pages of them, as it is unclear where they end.
            let area = rows[i] + 0.05 * WIDTH as f64..rows[i + count] - 0.05 * WIDTH as f64;
            let seams: Vec<_> = strip.starts[1..].iter().zip(&strip.seams).filter(|(start, _)| area.contains(&(**start as f64))).collect();
            for (k, (start, seam)) in seams.iter().enumerate() {
                let next = seams.get(k + 1).map_or(rows[i + count], |(start, _)| **start as f64);
                if **seam != Seam::Continuing || next - cuts[cuts.len() - 1] > 2.1 * page_height {
                    cuts.push(**start as f64);
                }
            }
        }
        i += count.max(1);
        cuts.push(rows[i]);
    }
    // A cut next to a seam is meant to be there.
    for cut in &mut cuts {
        if let Some(start) = strip.starts.iter().map(|start| *start as f64).find(|start| (start - *cut).abs() <= 4.0) {
            *cut = start;
        }
    }
    cuts
}

/// The pieces of the images in these rows of the strip.
fn page(images: &[&MeasuredImage], starts: &[usize], rows: Range<f64>) -> RebuiltPage {
    let piece = |(i, image): (usize, &&MeasuredImage)| {
        let start = starts[i] as f64;
        let row = |y: f64| ((y - start) / image.rows() as f64 * f64::from(image.height)).round().clamp(0.0, f64::from(image.height)) as u32;
        let piece = PagePiece::new(i, row(rows.start), row(rows.end));
        (piece.rows.end > piece.rows.start).then_some(piece)
    };
    RebuiltPage { pieces: images.iter().enumerate().filter_map(piece).collect() }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const PAGE_ROWS: usize = 568;

    /// Rows with the width of a copy.
    pub type Rows = Vec<[u8; WIDTH]>;

    /// Soft shapes with dark lines, another picture for every seed.
    fn drawing(random: &mut Random, width: usize, height: usize) -> Vec<Vec<u8>> {
        let mut number = |max: f64| random.next() as f64 / u64::MAX as f64 * max;
        let base = 80.0 + number(130.0);
        let waves: Vec<_> = (0..5).map(|_| (number(0.06) - 0.03, number(0.06) - 0.03, number(6.0), 10.0 + number(25.0))).collect();
        let lines: Vec<_> = (0..6 + height / 40).map(|_| (number(width as f64), number(height as f64), number(3.0) - 1.5, 10.0 + number(80.0))).collect();
        let pixel = |x: usize, y: usize| {
            let (x, y) = (x as f64, y as f64);
            let is_line = lines.iter().any(|(line_x, line_y, slope, length)| (0.0..*length).contains(&(y - line_y)) && (x - line_x - slope * (y - line_y)).abs() < 1.5);
            let shade = waves.iter().map(|(a, b, phase, strength)| (a * x + b * y + phase).sin() * strength).sum::<f64>();
            if is_line { 20 } else { (base + shade).clamp(30.0, 250.0) as u8 }
        };
        (0..height).map(|y| (0..width).map(|x| pixel(x, y)).collect()).collect()
    }
    /// Panels in rows on white paper. Without a margin, they reach the edges of the page.
    fn page(random: &mut Random, height: usize, margin: usize) -> Rows {
        const GUTTER: usize = 8;
        let mut page = vec![[255; WIDTH]; height];
        let shares: Vec<usize> = (0..2 + random.next() % 3).map(|_| 60 + (random.next() % 100) as usize).collect();
        let (inner_height, sum) = (height - 2 * margin - GUTTER * (shares.len() - 1), shares.iter().sum::<usize>());
        let mut top = margin;
        for (i, share) in shares.iter().enumerate() {
            let bottom = if i + 1 == shares.len() { height - margin } else { top + inner_height * share / sum };
            let columns = 1 + (random.next() % 3) as usize;
            let width = (WIDTH - 2 * margin - GUTTER * (columns - 1)) / columns;
            for column in 0..columns {
                let left = margin + column * (width + GUTTER);
                for (y, row) in drawing(random, width, bottom - top).iter().enumerate() {
                    page[top + y][left..left + width].copy_from_slice(row);
                }
            }
            top = bottom + GUTTER;
        }
        page
    }
    fn pages(seed: u64, count: usize, margin: usize) -> Vec<Rows> {
        let mut random = Random(seed);
        (0..count).map(|_| page(&mut random, PAGE_ROWS, margin)).collect()
    }
    /// The copy of an image that is twice as large, with the noise of a compressed file.
    pub fn copy(rows: &[[u8; WIDTH]]) -> GrayscaleImage {
        let mut random = Random(rows.len() as u64);
        let pixels = rows.iter().flatten().map(|v| v.saturating_add((random.next() % 4) as u8).saturating_sub(2)).collect();
        GrayscaleImage { pixels, width: WIDTH as u32, original_width: 2 * WIDTH as u32, original_height: 2 * rows.len() as u32 }
    }
    fn image(rows: &[[u8; WIDTH]]) -> MeasuredImage {
        MeasuredImage::new(copy(rows)).unwrap()
    }
    pub fn whole_pages(seed: u64, count: usize) -> Vec<Rows> {
        pages(seed, count, 16)
    }
    pub fn glued_pages(seed: u64, count: usize, per_image: usize) -> Vec<Rows> {
        pages(seed, count, 0).chunks(per_image).map(|pages| pages.concat()).collect()
    }
    pub fn cut_pages(seed: u64, count: usize, height: usize) -> Vec<Rows> {
        pages(seed, count, 16).concat().chunks(height).map(<[_]>::to_vec).collect()
    }
    fn rebuilt(images: &[MeasuredImage]) -> Option<Vec<RebuiltPage>> {
        rebuilt_pages(&images.iter().collect::<Vec<_>>())
    }
    fn pieces(chapter: &[RebuiltPage]) -> Vec<Vec<(u32, u32, u32)>> {
        chapter.iter().map(|page| page.pieces.iter().map(|piece| (piece.image, piece.rows.start, piece.rows.end)).collect()).collect()
    }
    /// Checks that every row is in exactly one page, and returns the rows of the strip where pages end, in pixels of the copies.
    fn ends(chapter: &[RebuiltPage], images: &[MeasuredImage]) -> Vec<usize> {
        let (mut position, mut row, mut ends) = ((0, 0), 0, vec![]);
        for page in chapter {
            for piece in &page.pieces {
                if position.1 == images[position.0 as usize].height {
                    position = (position.0 + 1, 0);
                }
                assert_eq!((piece.image, piece.rows.start), position);
                position.1 = piece.rows.end;
                row += (piece.rows.end - piece.rows.start) as usize;
            }
            ends.push(row / 2);
        }
        assert_eq!(position, (images.len() as u32 - 1, images[images.len() - 1].height));
        ends
    }

    #[test]
    fn whole_pages_that_were_glued_together_are_separated() {
        for (seed, margin) in [(1, 0), (2, 0), (3, 0)] {
            let images: Vec<_> = pages(seed, 14, margin).chunks(4).map(|pages| image(&pages.concat())).collect();
            let chapter = rebuilt(&images).unwrap();
            let expected: Vec<_> = (0..14).map(|i| vec![(i / 4, i % 4 * 1136, (i % 4 + 1) * 1136)]).collect();
            assert_eq!(pieces(&chapter), expected);
        }
        // Already the first image says enough.
        assert_eq!(rebuilt(&[image(&pages(4, 4, 0).concat())]).unwrap().len(), 4);
    }
    #[test]
    fn pages_that_were_cut_are_joined() {
        for (seed, margin, height) in [(1, 0, 700), (2, 16, 700), (3, 16, 1500), (4, 0, 1100), (5, 16, 420)] {
            let strip = pages(seed, 16, margin).concat();
            let images: Vec<_> = strip.chunks(height).map(image).collect();
            let chapter = rebuilt(&images).unwrap_or_else(|| panic!("nothing found for {seed}"));
            let ends = ends(&chapter, &images);
            // An unclear end isn't cut, so two pages stay together or the images stay as they are. No page is cut anywhere else.
            let distance = |end: &usize| (0..=16).map(|i| end.abs_diff(i * PAGE_ROWS)).min().unwrap();
            let is_seam = |end: &usize| end.is_multiple_of(height);
            assert!(ends.iter().all(|end| distance(end) <= margin + 2 || is_seam(end)), "{seed}: {ends:?}");
            assert!(ends.iter().filter(|end| distance(end) <= margin + 2).count() >= 13, "{seed}: {ends:?}");
        }
    }
    #[test]
    fn an_ad_stays_whole() {
        let mut random = Random(9);
        let ad: Rows = drawing(&mut random, WIDTH, 330).iter().map(|row| std::array::from_fn(|x| row[x])).collect();
        let chapters = (0..8).filter_map(|seed| {
            let strip = pages(seed, 14, 0).concat();
            rebuilt(&std::iter::once(&ad[..]).chain(strip.chunks(700)).map(image).collect::<Vec<_>>())
        });
        let chapters: Vec<_> = chapters.collect();
        assert!(chapters.iter().all(|chapter| pieces(chapter)[0] == [(0, 0, 660)] && chapter.len() >= 12));
        assert!(chapters.len() >= 4, "only {} were clear enough", chapters.len());
        // One longer page at the end of usual ones.
        let paper = || vec![[255; WIDTH]; 16];
        let long: Rows = [paper(), page(&mut random, 568, 0), paper(), page(&mut random, 404, 0), paper()].concat();
        for seed in 0..8 {
            let images: Vec<_> = pages(seed, 11, 16).into_iter().chain([long.clone()]).map(|page| image(&page)).collect();
            assert_eq!(rebuilt(&images), None, "{seed}");
        }
        let glued: Vec<_> = std::iter::once(image(&ad)).chain(pages(7, 8, 0).chunks(4).map(|pages| image(&pages.concat()))).collect();
        assert_eq!(pieces(&rebuilt(&glued).unwrap())[..2], [vec![(0, 0, 660)], vec![(1, 0, 1136)]]);
    }
    #[test]
    fn strips_and_whole_pages_stay_as_they_are() {
        for seed in 0..12 {
            // Panels of any height with any distance, cut into equal images.
            let mut random = Random(seed + 100);
            let mut strip = vec![];
            for _ in 0..30 {
                let height = 150 + (random.next() % 500) as usize;
                strip.extend(drawing(&mut random, WIDTH, height).iter().map(|row| -> [u8; WIDTH] { std::array::from_fn(|x| row[x]) }));
                strip.extend(vec![[255; WIDTH]; if seed % 3 == 0 { 0 } else { (random.next() % 200) as usize }]);
            }
            for height in [PAGE_ROWS, 4 * PAGE_ROWS, 1500] {
                let images: Vec<_> = strip.chunks(height).map(image).collect();
                assert_eq!(rebuilt(&images), None, "{seed} {height}");
            }
            let images: Vec<_> = pages(seed, 14, seed as usize % 2 * 16).iter().map(|page| image(page)).collect();
            assert_eq!(rebuilt(&images), None, "{seed}");
        }
        assert_eq!(rebuilt(&[]), None);
        assert_eq!(rebuilt(&[image(&[[0; WIDTH]])]), None);
    }
}
