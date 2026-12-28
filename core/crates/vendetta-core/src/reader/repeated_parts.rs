//! Finds pages and parts of pages that are repeated at the end of the chapters of a series, such as credits, banners and advertisements.
//! They are never hidden without a question, because some users want to see the credits.
//!
//! The search goes upwards from the end of a chapter and stops at the first part that other chapters don't have. A part that is repeated
//! between other drawings can belong to the story. The start isn't searched, as many series have the same title card there in every chapter.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::grayscale::Gray;
use crate::reader::hidden_pages::ImageHash;
use crate::reader::page_edges::{GrayscaleImage, PixelRect, is_nearly_uniform};
use crate::{Result, Vendetta};

/// The number of pages at the end of a chapter that are compared, but at most a sixth of the chapter.
const COMPARED_PAGES: u32 = 4;
/// The number of chapters of a series whose hashes are stored.
const MAX_STORED_CHAPTERS: usize = 8;
/// The number of other chapters that have to contain a part. A single one can be chance, such as a shared cover.
const MIN_REPEATS: usize = 2;
/// The number of blocks of a page that are compared, counted from its end.
const MAX_PAGE_BLOCKS: usize = 12;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct ChapterEndHashes {
    /// Chapter ids and the hashes of their last blocks, the last opened chapter first.
    chapters: Vec<(String, Vec<ImageHash>)>,
    /// Blocks that the user was asked about.
    asked: Vec<ImageHash>,
}

/// A part of a page that other chapters contain, too.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RepeatedPart {
    pub page: u32,
    /// In pixels of the original page.
    pub area: PixelRect,
}

/// The pages at the end of a chapter that are compared with other chapters, the last page first.
#[uniffi::export]
pub fn pages_to_compare(page_count: u32) -> Vec<u32> {
    (page_count - COMPARED_PAGES.min(page_count.div_ceil(6))..page_count).rev().collect()
}

/// Drawings or texts between two empty stripes of a page.
struct Block {
    rows: Range<usize>,
    /// None if the block has too few details to be recognized.
    hash: Option<ImageHash>,
}

fn find_blocks(page: &Gray) -> Vec<Block> {
    // Smaller gaps are part of a drawing, and lower blocks are single lines of text.
    let (min_gap, min_height) = ((page.width / 50).max(1), page.width * 3 / 100);
    let (mut blocks, mut y) = (vec![], 0);
    while y < page.height {
        let gap = (y..page.height).take_while(|y| is_nearly_uniform(page.row(*y))).count();
        y += gap;
        match blocks.last_mut() {
            Some(Range { end, .. }) if gap < min_gap && y < page.height => *end = y + 1,
            _ if y < page.height => blocks.push(y..y + 1),
            _ => {}
        }
        y += 1;
    }
    blocks.into_iter().map(|rows| {
        let hash = (rows.len() >= min_height).then(|| ImageHash::from_page(&page.cropped(0, rows.start, page.width, rows.len()), page.width as f64 / rows.len() as f64)).flatten();
        Block { rows, hash }
    }).collect()
}

/// The rows of the repeated blocks at the end of the chapter. The last block comes first.
fn repeated_rows(page: &Gray, blocks: &[Block], is_repeated: impl Fn(&ImageHash) -> bool) -> RepeatedRows {
    let mut rows: Option<Range<usize>> = None;
    for block in blocks.iter().take(MAX_PAGE_BLOCKS) {
        if block.hash.as_ref().is_some_and(&is_repeated) {
            rows = Some(rows.map_or(block.rows.clone(), |r| r.start.min(block.rows.start)..r.end.max(block.rows.end)));
        } else if block.rows.len() >= page.width * 6 / 100 {
            // Smaller blocks are page numbers or lines of text.
            // An area of less than a quarter of the width is hard to recognize on other pages.
            return rows.filter(|r| r.len() * 4 >= page.width).map_or(RepeatedRows::None, RepeatedRows::Part);
        }
    }
    match rows {
        Some(_) if blocks.len() <= MAX_PAGE_BLOCKS => RepeatedRows::WholePage,
        Some(rows) if rows.len() * 4 >= page.width => RepeatedRows::Part(rows),
        _ => RepeatedRows::None,
    }
}
enum RepeatedRows {
    None,
    Part(Range<usize>),
    WholePage,
}

#[uniffi::export]
impl Vendetta {
    /// Compares the last pages of a chapter with other chapters and returns the repeated parts that the user should be asked about, each only once.
    /// `pages` come from `pages_to_compare`, and `copies` belong to them.
    pub fn find_repeated_parts(&self, tracker: String, series: String, chapter: String, pages: Vec<u32>, copies: Vec<GrayscaleImage>) -> Result<Vec<RepeatedPart>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let key = format!("edges/{series}");
        let mut stored: ChapterEndHashes = self.store.cached_page(&tracker, &key)?.and_then(|(json, _)| serde_json::from_str(&json).ok()).unwrap_or_default();
        let contains = |hashes: &[ImageHash], hash: &ImageHash| hashes.iter().any(|h| h.is_similar_to(hash));
        let is_repeated = |hash: &ImageHash| stored.chapters.iter().filter(|(c, hashes)| *c != chapter && contains(hashes, hash)).count() >= MIN_REPEATS;

        let (mut parts, mut hashes, mut found_hashes, mut is_at_end) = (vec![], vec![], vec![], true);
        for (page, copy) in pages.iter().zip(copies) {
            let (width, height, scale) = (copy.original_width, copy.original_height, f64::from(copy.original_width) / f64::from(copy.width.max(1)));
            let Some(gray) = Gray::new(copy.pixels, copy.width as usize) else { break };
            let mut blocks = find_blocks(&gray);
            blocks.reverse();
            hashes.extend(blocks.iter().take(MAX_PAGE_BLOCKS).filter_map(|b| b.hash.clone()));
            // An empty page doesn't end the search.
            if !is_at_end || blocks.is_empty() {
                continue;
            }
            let rows = repeated_rows(&gray, &blocks, is_repeated);
            is_at_end = matches!(rows, RepeatedRows::WholePage);
            let area = match rows {
                RepeatedRows::None => continue,
                RepeatedRows::WholePage => PixelRect { x: 0, y: 0, width, height },
                RepeatedRows::Part(rows) => {
                    let to_original = |y: usize| ((y as f64 * scale).round() as u32).min(height);
                    PixelRect { x: 0, y: to_original(rows.start), width, height: to_original(rows.end) - to_original(rows.start) }
                }
            };
            let page_hashes: Vec<_> = blocks.iter().filter_map(|b| b.hash.clone()).filter(|h| is_repeated(h)).collect();
            if page_hashes.iter().any(|h| !contains(&stored.asked, h)) {
                parts.push(RepeatedPart { page: *page, area });
                found_hashes.extend(page_hashes);
            }
        }

        stored.asked.extend(found_hashes);
        stored.chapters.retain(|(c, _)| *c != chapter);
        stored.chapters.insert(0, (chapter, hashes));
        stored.chapters.truncate(MAX_STORED_CHAPTERS);
        self.store.cache_page(&tracker, &key, &serde_json::to_string(&stored).unwrap_or_default())?;
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    /// A page ten times as large as its copy, with 10 empty rows, and a drawing of 40 rows and 10 more empty rows for each seed.
    fn page(seeds: &[u32]) -> GrayscaleImage {
        let drawing = |seed: u32| (0..100u32 * 40).map(move |i| ((i % 100 / 10 + i / 100 / 10 * 31 + seed * 7).wrapping_mul(2_654_435_761) >> 24) as u8).chain([255; 1000]);
        let pixels: Vec<u8> = std::iter::repeat_n(255, 1000).chain(seeds.iter().flat_map(|s| drawing(*s))).collect();
        GrayscaleImage { original_height: pixels.len() as u32 / 10, pixels, width: 100, original_width: 1000 }
    }
    const AD: u32 = 1000;
    const CREDITS: u32 = 1001;

    /// Finds the pages and rows of the repeated parts. The last page of a chapter with 20 pages comes first.
    fn find(core: &Vendetta, chapter: &str, pages: &[&[u32]]) -> Vec<(u32, u32, u32)> {
        let numbers = (0..pages.len() as u32).map(|i| 19 - i).collect();
        let copies = pages.iter().map(|seeds| page(seeds)).collect();
        core.find_repeated_parts("test".into(), "a".into(), chapter.into(), numbers, copies).unwrap().iter().map(|p| (p.page, p.area.y, p.area.y + p.area.height)).collect()
    }

    #[test]
    fn repeated_parts_are_found_from_the_end_upwards() {
        let core = Fixture::new().open();
        // An empty page, a page of credits before it, and before that a banner below the last drawing and a repeated drawing above it.
        let find_end = |chapter, i| find(&core, chapter, &[&[], &[CREDITS], &[7, i, AD]]);
        assert_eq!((find_end("c1", 1), find_end("c1", 1), find_end("c2", 2)), (vec![], vec![], vec![]), "a single other chapter isn't enough");
        assert_eq!(find_end("c3", 3), [(18, 0, 600), (17, 1100, 1500)], "the whole page and the banner, but not the drawing");
        assert_eq!((find_end("c4", 4), find_end("c3", 3)), (vec![], vec![]), "only asked once");
    }

    #[test]
    fn nothing_is_found_before_the_last_drawing() {
        let core = Fixture::new().open();
        let find_end = |chapter, i| find(&core, chapter, &[&[i, 100 + i, AD, CREDITS], &[200 + i, 7]]);
        find_end("c1", 1);
        find_end("c2", 2);
        assert_eq!(find_end("c3", 3), [(19, 1100, 2000)], "the page before it stays, as the last page has a drawing");
    }

    #[test]
    fn only_a_few_pages_at_the_end_are_compared() {
        assert_eq!([20, 8, 5, 0].map(pages_to_compare), [vec![19, 18, 17, 16], vec![7, 6], vec![4], vec![]]);
    }
}
