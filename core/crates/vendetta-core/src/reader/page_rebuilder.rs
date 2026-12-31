//! Puts the pages of a chapter back together while its images arrive, one after the other. What was decided once stays, so that no page changes
//! that the user may have seen. The user can also join and split pages by hand.

use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use super::page_edges::GrayscaleImage;
use super::rebuilt_pages::{MeasuredImage, PagePiece, RebuiltPage, Seam, rebuilt_pages};
use super::session::ReadingPosition;
use super::spreads::direction_from_genres;
use crate::jobs::lock;
use crate::model::ReadingDirection;
use crate::settings::layers::ReaderScope;
use crate::trackers::install::sha256;
use crate::{Result, SeriesKind, Vendetta};

/// If the pages in this many images can't be told apart, the images are shown as they are.
const MAX_UNCLEAR_IMAGES: usize = 6;
/// The last pages of an incomplete chapter may still turn out to be others.
const UNCERTAIN_PAGES: usize = 2;
/// Higher images have more than one page.
const MAX_PAGE_RATIO: f64 = 1.9;

/// A page of the reader.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PagePlan {
    /// The pieces of the page from top to bottom. A whole image that isn't measured yet has no rows.
    pub pieces: Vec<PagePiece>,
    /// The file name for the joined pieces in the page cache. `None` if the page is a whole image, so nothing has to be joined.
    pub cache_name: Option<String>,
    /// Whether the page is certain. Others aren't shown yet.
    pub is_ready: bool,
}

/// The stored form.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPages {
    /// The number of images. With another one, it is another version of the chapter.
    pub(crate) images: usize,
    /// The user joined or split some of them.
    #[serde(default)]
    pub(crate) is_by_hand: bool,
    /// Whether pages were searched. A development version also stored images that nobody looked at.
    #[serde(default)]
    is_searched: bool,
    /// The heights of the images in pixels.
    heights: Vec<u32>,
    pages: Vec<Vec<(u32, u32, u32)>>,
    /// Where the pages begin that weren't decided yet.
    next: (usize, u32),
}

struct State {
    /// The file names of the images.
    names: Vec<String>,
    heights: Vec<u32>,
    decided: Vec<RebuiltPage>,
    /// The image and the row where the pages begin that aren't decided yet.
    next: (usize, u32),
    /// While an image can't be had: the number of pages that were decided before, and `next` at that time.
    paused_at: Option<(usize, (usize, u32))>,
    is_by_hand: bool,
}

/// An image that arrived.
enum Arrived {
    Measured(MeasuredImage),
    /// Nothing can be found in it, such as in an animated image. It is a page of its own with this height.
    Whole(u32),
}

#[derive(uniffi::Object)]
pub struct PageRebuilder {
    /// Locked before `state`, and while pages are searched, which takes long.
    images: Mutex<Vec<Option<Arrived>>>,
    state: Mutex<State>,
    /// Whether it looks for pages. Otherwise, only what the user did by hand is worth keeping.
    is_on: bool,
}

#[uniffi::export]
impl PageRebuilder {
    pub fn needs_measuring(&self, image: u32) -> bool {
        lock(&self.images).get(image as usize).is_some_and(Option::is_none) && !self.is_complete()
    }
    /// Adds a small copy of an image, in any order. Returns whether the pages changed.
    pub fn measure(&self, image: u32, copy: GrayscaleImage) -> bool {
        let height = copy.original_height;
        self.add(image as usize, height, MeasuredImage::new(copy).map_or(Arrived::Whole(height), Arrived::Measured))
    }
    /// Adds an image that has no copy, such as an animated one, so it is a page of its own. Returns whether the pages changed.
    pub fn keep_whole(&self, image: u32, height: u32) -> bool {
        self.add(image as usize, height, Arrived::Whole(height))
    }
    /// An image can't be had, so the images from here on are shown as they are until the next one is measured. Returns whether the pages changed.
    pub fn pause(&self) -> bool {
        let mut state = self.state();
        if state.is_complete() || state.paused_at.is_some() {
            return false;
        }
        state.paused_at = Some((state.decided.len(), state.next));
        state.keep_images();
        true
    }
    /// Whether all pages are decided.
    pub fn is_complete(&self) -> bool {
        self.state().is_complete()
    }
    /// The pages that are decided, and after them the images that aren't yet.
    pub fn pages(&self) -> Vec<PagePlan> {
        let state = self.state();
        let mut pages: Vec<_> = state.decided.iter().map(|page| state.plan(page, true)).collect();
        // The rest of an image in which a decided page ends comes after the next images are known.
        let first = state.next.0 + usize::from(state.next.1 > 0);
        if state.next.1 > 0 {
            pages.push(state.plan(&RebuiltPage { pieces: vec![PagePiece::new(state.next.0, state.next.1, state.heights[state.next.0])] }, false));
        }
        pages.extend((first..state.names.len()).map(|image| PagePlan { pieces: vec![PagePiece::new(image, 0, state.heights[image])], cache_name: None, is_ready: false }));
        pages
    }
    /// The page that shows this row of an image, to stay at the same place when the pages change.
    pub fn page_at(&self, image: u32, row: u32) -> Option<u32> {
        let shows = |piece: &PagePiece| piece.image == image && (piece.rows.start..piece.rows.end.max(1)).contains(&row);
        self.pages().iter().position(|page| page.pieces.iter().any(shows)).map(|page| page as u32)
    }
    /// The same place in the images as they came. The offset says at which height of the image the page begins.
    pub fn in_images(&self, position: ReadingPosition) -> ReadingPosition {
        let pages = self.pages();
        let state = self.state();
        let page_count = state.names.len() as u32;
        let Some((page, piece)) = pages.get(position.page as usize).map(|page| (page, page.pieces[0])) else {
            return ReadingPosition { page: position.page.min(page_count.saturating_sub(1)), page_count, ..position };
        };
        let page_offset = if page.cache_name.is_none() { position.page_offset } else { f64::from(piece.rows.start) / f64::from(state.heights[piece.image as usize].max(1)) };
        ReadingPosition { page: piece.image, page_count, page_offset }
    }
    /// The height of an image in pixels, which a change by hand needs if it wasn't measured.
    pub fn set_height(&self, image: u32, height: u32) {
        let mut state = self.state();
        if let Some(own) = state.heights.get_mut(image as usize) && *own == 0 {
            *own = height;
            // The pages were decided before the height was known.
            for piece in state.decided.iter_mut().flat_map(|page| &mut page.pieces) {
                if piece.image == image && piece.rows.end == 0 {
                    piece.rows.end = height;
                }
            }
        }
    }
    /// Joins a page with the next one. Returns whether there is one.
    pub fn join_with_next(&self, page: u32) -> bool {
        let mut state = self.state();
        let page = page as usize;
        if page + 1 >= state.decided.len() {
            return false;
        }
        (state.is_by_hand, state.paused_at) = (true, None);
        let next = state.decided.remove(page + 1);
        for piece in next.pieces {
            let own = &mut state.decided[page].pieces;
            match own.last_mut() {
                Some(last) if last.image == piece.image && last.rows.end == piece.rows.start => last.rows.end = piece.rows.end,
                _ => own.push(piece),
            }
        }
        true
    }
    /// Splits a page at a height, from 0 to 1. `widths` are those of the images of its pieces. Returns whether something is left on both sides.
    pub fn split(&self, page: u32, height: f64, widths: Vec<u32>) -> bool {
        let mut state = self.state();
        let Some(pieces) = state.decided.get(page as usize).map(|page| page.pieces.clone()).filter(|pieces| pieces.len() == widths.len()) else { return false };
        // The pieces are shown in the same width.
        let shown: Vec<f64> = pieces.iter().zip(&widths).map(|(piece, width)| f64::from(piece.rows.end - piece.rows.start) / f64::from((*width).max(1))).collect();
        let mut left = shown.iter().sum::<f64>() * height.clamp(0.0, 1.0);
        let (mut above, mut below) = (vec![], vec![]);
        for (piece, height) in pieces.into_iter().zip(shown) {
            let rows = piece.rows.end - piece.rows.start;
            let cut = piece.rows.start + (f64::from(rows) * (left / height.max(f64::EPSILON)).clamp(0.0, 1.0)).round() as u32;
            left -= height;
            above.extend((cut > piece.rows.start).then(|| PagePiece::new(piece.image as usize, piece.rows.start, cut)));
            below.extend((cut < piece.rows.end).then(|| PagePiece::new(piece.image as usize, cut, piece.rows.end)));
        }
        if above.is_empty() || below.is_empty() {
            return false;
        }
        (state.is_by_hand, state.paused_at) = (true, None);
        state.decided.splice(page as usize..=page as usize, [RebuiltPage { pieces: above }, RebuiltPage { pieces: below }]);
        true
    }
    /// Shows all images as they came.
    pub fn reset(&self) {
        let mut state = self.state();
        state.decided.clear();
        (state.next, state.paused_at, state.is_by_hand) = ((0, 0), None, true);
        state.keep_images();
    }
    /// Forgets all pages, so that they are found again the next time the chapter opens.
    pub fn restart(&self) {
        let mut images = lock(&self.images);
        images.iter_mut().for_each(|image| *image = None);
        let mut state = self.state();
        state.decided.clear();
        (state.next, state.paused_at, state.is_by_hand) = ((0, 0), None, false);
    }
    /// Whether the user changed the pages.
    pub fn is_by_hand(&self) -> bool {
        self.state().is_by_hand
    }
    /// Whether a page differs from the images.
    pub fn has_changes(&self) -> bool {
        let state = self.state();
        state.decided.iter().enumerate().any(|(i, page)| !state.is_whole(page) || page.pieces[0].image as usize != i)
    }
}

impl PageRebuilder {
    fn new(names: Vec<String>, is_on: bool) -> Self {
        let (images, heights) = (names.iter().map(|_| None).collect(), vec![0; names.len()]);
        Self { is_on, images: Mutex::new(images), state: Mutex::new(State { names, heights, decided: vec![], next: (0, 0), paused_at: None, is_by_hand: false }) }
    }
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }
    fn add(&self, image: usize, height: u32, arrived: Arrived) -> bool {
        let mut images = lock(&self.images);
        if images.get(image).is_none_or(Option::is_some) || self.is_complete() {
            return false;
        }
        images[image] = Some(arrived);
        let next = {
            let mut state = self.state();
            state.heights[image] = height;
            state.paused_at.map_or(state.next, |(_, next)| next)
        };
        let found = search(&images, next);
        let mut state = self.state();
        // The user may have changed the pages meanwhile.
        if state.is_complete() {
            return false;
        }
        let paused_at = state.paused_at.take();
        if let Some((count, _)) = paused_at {
            state.decided.truncate(count);
        }
        state.decided.extend(found.pages);
        state.next = found.next;
        if found.is_unclear {
            state.keep_images();
        }
        if state.is_complete() {
            // They take memory and aren't needed anymore.
            images.iter_mut().for_each(|image| *image = None);
        }
        paused_at.is_some() || next != state.next
    }
    /// The reverse of `in_images`. `None` if the position isn't one in the images.
    pub(super) fn from_images(&self, position: &ReadingPosition) -> Option<ReadingPosition> {
        let (page_count, is_complete) = (self.pages().len(), self.is_complete());
        let height = {
            let state = self.state();
            if position.page_count as usize != state.names.len() || is_complete && page_count == state.names.len() {
                return None;
            }
            *state.heights.get(position.page as usize)?
        };
        let page = self.page_at(position.page, ((f64::from(height) * position.page_offset).round() as u32).min(height.saturating_sub(1)))?;
        let is_whole = self.pages()[page as usize].cache_name.is_none();
        Some(ReadingPosition { page, page_count: if is_complete { page_count as u32 } else { 0 }, page_offset: if is_whole { position.page_offset } else { 0.0 } })
    }
    fn saved(&self) -> SavedPages {
        let state = self.state();
        let pages = state.decided.iter().map(|page| page.pieces.iter().map(|piece| (piece.image, piece.rows.start, piece.rows.end)).collect()).collect();
        SavedPages { is_searched: true, images: state.names.len(), is_by_hand: state.is_by_hand, heights: state.heights.clone(), pages, next: state.next }
    }
    /// Uses pages that were decided before. Ignores those of another version of the chapter.
    fn restore(&self, saved: SavedPages) {
        let mut state = self.state();
        let count = state.names.len();
        // They can come from a backup.
        let has_rows = |image: usize, start: u32, end: u32| saved.heights.get(image).is_some_and(|height| start <= end && end <= *height);
        let is_valid = (saved.is_searched || saved.is_by_hand) && saved.images == count && saved.heights.len() == count
            && (saved.next == (count, 0) || has_rows(saved.next.0, 0, saved.next.1))
            && saved.pages.iter().all(|page| !page.is_empty() && page.iter().all(|(image, start, end)| has_rows(*image as usize, *start, *end)));
        if is_valid && !saved.pages.is_empty() {
            state.heights = saved.heights;
            state.decided = saved.pages.into_iter().map(|page| RebuiltPage { pieces: page.into_iter().map(|(image, start, end)| PagePiece::new(image as usize, start, end)).collect() }).collect();
            state.next = saved.next;
            state.is_by_hand = saved.is_by_hand;
        }
    }
}

impl State {
    fn is_complete(&self) -> bool {
        self.next.0 >= self.names.len() && self.paused_at.is_none()
    }
    fn is_whole(&self, page: &RebuiltPage) -> bool {
        matches!(&page.pieces[..], [piece] if piece.rows.start == 0 && piece.rows.end == self.heights[piece.image as usize])
    }
    fn plan(&self, page: &RebuiltPage, is_ready: bool) -> PagePlan {
        let cache_name = (!self.is_whole(page)).then(|| {
            let pieces: Vec<_> = page.pieces.iter().map(|piece| format!("{}\n{}\n{}", self.names[piece.image as usize], piece.rows.start, piece.rows.end)).collect();
            sha256(pieces.join("\n").as_bytes())
        });
        PagePlan { pieces: page.pieces.clone(), cache_name, is_ready }
    }
    /// The rest of the images are pages as they are.
    fn keep_images(&mut self) {
        for image in self.next.0..self.names.len() {
            let start = if image == self.next.0 { self.next.1 } else { 0 };
            self.decided.push(RebuiltPage { pieces: vec![PagePiece::new(image, start, self.heights[image])] });
        }
        self.next = (self.names.len(), 0);
    }
}

/// The pages that were found from one place on.
struct Found {
    pages: Vec<RebuiltPage>,
    next: (usize, u32),
    /// The pages can't be told apart, so the rest of the images are shown as they are.
    is_unclear: bool,
}

/// Finds as many pages after `next` as the images that arrived allow. Images that can't be searched divide the chapter into parts.
fn search(images: &[Option<Arrived>], next: (usize, u32)) -> Found {
    let is_whole = |image: &Option<Arrived>| matches!(image, Some(Arrived::Whole(_)));
    let mut found = Found { pages: vec![], next, is_unclear: false };
    while found.next.0 < images.len() && !found.is_unclear {
        let (image, row) = found.next;
        if let Some(Arrived::Whole(height)) = images[image] {
            found.pages.push(RebuiltPage { pieces: vec![PagePiece::new(image, 0, height)] });
            found.next = (image + 1, 0);
            continue;
        }
        let first = images[..image].iter().rposition(is_whole).map_or(0, |i| i + 1);
        let end = images[image..].iter().position(is_whole).map_or(images.len(), |i| image + i);
        let measured: Vec<_> = images[first..end].iter().map_while(|image| if let Some(Arrived::Measured(image)) = image { Some(image) } else { None }).collect();
        let mut part = search_part(&measured, (image - first, row), measured.len() == end - first);
        for piece in part.pages.iter_mut().flat_map(|page| &mut page.pieces) {
            piece.image += first as u32;
        }
        found.pages.append(&mut part.pages);
        (found.next, found.is_unclear) = ((part.next.0 + first, part.next.1), part.is_unclear);
        if found.next.0 < end {
            break;
        }
    }
    found
}
/// The same for images that are all measured. After them comes nothing more if `is_all`.
fn search_part(measured: &[&MeasuredImage], mut next: (usize, u32), is_all: bool) -> Found {
    // Usual chapters don't have to wait for more than the next image.
    let mut pages = vec![];
    while next.1 == 0 && next.0 < measured.len() && is_single_page(&measured[next.0..], is_all) {
        pages.push(RebuiltPage { pieces: vec![PagePiece::new(next.0, 0, measured[next.0].height)] });
        next.0 += 1;
    }
    // The rows from `next` to there.
    let rest = |next: (usize, u32), end: (usize, u32)| {
        let start = move |image| if image == next.0 { next.1 } else { 0 };
        let pieces = (next.0..=end.0).filter(|image| *image < measured.len()).map(move |image| PagePiece::new(image, start(image), if image == end.0 { end.1 } else { measured[image].height }));
        pieces.filter(|piece| piece.rows.end > piece.rows.start)
    };
    let mut is_unclear = false;
    if next.0 < measured.len() {
        if let Some(found) = rebuilt_pages(measured) {
            let start = |page: &RebuiltPage| (page.pieces[0].image as usize, page.pieces[0].rows.start);
            let first = found.iter().position(|page| start(page) >= next).unwrap_or(found.len());
            let last = if is_all { found.len() } else { found.len().saturating_sub(UNCERTAIN_PAGES) };
            if first < last {
                // What is left over from a page that is decided already.
                let left: Vec<_> = rest(next, start(&found[first])).collect();
                pages.extend((!left.is_empty()).then_some(RebuiltPage { pieces: left }));
                pages.extend_from_slice(&found[first..last]);
                if let Some(PagePiece { image, rows }) = pages.last().and_then(|page| page.pieces.last()).copied() {
                    next = if rows.end >= measured[image as usize].height { (image as usize + 1, 0) } else { (image as usize, rows.end) };
                }
            }
        } else {
            is_unclear = !is_all && measured.len() - next.0 >= MAX_UNCLEAR_IMAGES;
        }
    }
    if is_all {
        pages.extend(rest(next, (measured.len(), 0)).map(|piece| RebuiltPage { pieces: vec![piece] }));
        next = (measured.len(), 0);
    }
    Found { pages, next, is_unclear }
}

/// Whether the first of these images clearly is a page of its own, without a look at the whole chapter. None of the others may be missing if `is_all`.
fn is_single_page(images: &[&MeasuredImage], is_all: bool) -> bool {
    let ratio = images[0].height_ratio();
    let Some(next) = images.get(1) else { return is_all && ratio < MAX_PAGE_RATIO };
    match Seam::between(images[0], next) {
        Seam::Break => ratio < MAX_PAGE_RATIO,
        // The cut may be in the gap between two panels, but then the images have different heights.
        Seam::Empty => ratio < 1.0 || ratio < MAX_PAGE_RATIO && (ratio / next.height_ratio() - 1.0).abs() < 0.01,
        Seam::Continuing => false,
    }
}

fn saved_pages_key(series: &str, chapter: &str) -> String {
    format!("pages/{series}/{chapter}")
}

#[uniffi::export]
impl Vendetta {
    /// Whether the reader puts the pages of this series back together. `direction` is what the tracker says. Webtoons are left out,
    /// unless the user turned it on for the series itself.
    pub fn rebuilds_pages(&self, tracker: String, series: String, direction: Option<ReadingDirection>) -> Result<bool> {
        let scope = ReaderScope::Series { tracker: tracker.clone(), id: series.clone() };
        let options = self.layers(&scope)?.options();
        if !options.rebuilds_pages || options.mode.is_long_strip() {
            return Ok(false);
        }
        if matches!(self.scope_of_value(scope, "rebuildsPages")?, ReaderScope::Series { .. }) {
            return Ok(true);
        }
        Ok(match self.series_kind(tracker.clone(), series.clone())? {
            _ if direction == Some(ReadingDirection::Vertical) || self.has_webtoon_tag(&tracker, &series)? => false,
            Some(SeriesKind::Manhwa | SeriesKind::Manhua) => false,
            Some(SeriesKind::Manga | SeriesKind::Comic) => true,
            None => direction.is_some() || !self.was_long_strip(tracker, series)?,
        })
    }
    /// What puts the pages of a chapter back together. `images` are the file names of its images. It starts with what was decided the last time.
    /// If the setting `is_on` isn't, the images stay as they are, except for what the user joined and split by hand.
    pub fn page_rebuilder(&self, tracker: String, series: String, chapter: String, images: Vec<String>, is_on: bool) -> Result<Arc<PageRebuilder>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let rebuilder = PageRebuilder::new(images, is_on);
        let image_count = rebuilder.state().names.len();
        let saved = self.saved_pages(&tracker, &series, &chapter)?.into_iter().find(|saved| saved.images == image_count && (is_on || saved.is_by_hand));
        if let Some(saved) = saved {
            rebuilder.restore(saved);
        }
        if !is_on {
            rebuilder.state().keep_images();
        }
        Ok(Arc::new(rebuilder))
    }
    /// Keeps the pages of a chapter for the next time. Those that were found can be found again, but what the user did by hand is never lost.
    pub fn save_rebuilt_pages(&self, tracker: String, series: String, chapter: String, rebuilder: Arc<PageRebuilder>) -> Result<()> {
        if !rebuilder.is_on && !rebuilder.is_by_hand() {
            return Ok(());
        }
        let (tracker, series) = self.resolve_series(tracker, series);
        let saved = rebuilder.saved();
        self.store.save_rebuilt_pages(&tracker, &series, &chapter, &saved)?;
        if !saved.is_by_hand {
            self.store.cache_page(&tracker, &saved_pages_key(&series, &chapter), &serde_json::to_string(&saved).unwrap_or_default())?;
        }
        if rebuilder.is_complete() {
            self.store.count_page_marks(&tracker, &series, &chapter, rebuilder.pages().len() as u32)?;
        }
        Ok(())
    }
}

impl Vendetta {
    /// The image that a stored page is in, and the number of images. Servers count these, and not the pages that were found in them.
    pub(crate) fn image_position(&self, tracker: &str, series: &str, chapter: &str, page: u32, page_count: u32) -> (u32, u32) {
        let mut saved = self.saved_pages(tracker, series, chapter).unwrap_or_default().into_iter();
        // With another number of pages, it is the number of images already, or it was another version of the chapter.
        let saved = saved.find(|saved| saved.next.0 >= saved.images && saved.pages.len() == page_count as usize);
        saved.and_then(|saved| Some((saved.pages.get(page as usize)?.first()?.0, saved.images as u32))).unwrap_or((page, page_count))
    }
    /// What is stored about the pages of a chapter: first what the user did by hand, then what was found.
    fn saved_pages(&self, tracker: &str, series: &str, chapter: &str) -> Result<Vec<SavedPages>> {
        let mut saved = self.store.rebuilt_pages(tracker, series, chapter)?;
        let found = self.store.cached_page(tracker, &saved_pages_key(series, chapter))?;
        saved.extend(found.and_then(|(found, _)| serde_json::from_str(&found).ok()));
        Ok(saved)
    }
    fn has_webtoon_tag(&self, tracker: &str, series: &str) -> Result<bool> {
        let (tracker, series) = self.resolve_series(tracker.to_owned(), series.to_owned());
        let mut genres = self.store.entry(&tracker, &series)?.map(|entry| entry.item.genres).unwrap_or_default();
        genres.extend(self.cached_series(tracker, series).into_iter().flat_map(|page| page.value.info.genres));
        Ok(direction_from_genres(&genres) == Some(ReadingDirection::Vertical))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::Range;

    use crate::library::history::HistoryQuery;
    use crate::model::SeriesItem;
    use crate::reader::page_marks::PageMark;
    use crate::reader::session::{PageLocation, ReadingSession, SessionChapter, SessionConditions};
    use crate::settings::reader::ReaderOptions;
    use crate::reader::rebuilt_pages::tests::{Rows, copy, cut_pages, glued_pages, whole_pages};
    use crate::settings::form::{FormControl, FormValue};
    use crate::settings::options::{ReaderMode, ReaderSettingsPage};
    use crate::tests::Fixture;

    fn rebuilder(count: usize) -> PageRebuilder {
        PageRebuilder::new((0..count).map(|i| format!("image{i}")).collect(), true)
    }
    fn places(pages: &[PagePlan]) -> Vec<Vec<(u32, u32, u32)>> {
        pages.iter().map(|page| page.pieces.iter().map(|piece| (piece.image, piece.rows.start, piece.rows.end)).collect()).collect()
    }

    #[test]
    fn pages_are_decided_while_images_arrive_and_never_change() {
        for (images, count) in [(glued_pages(1, 16, 4), 16), (cut_pages(3, 16, 1500), 13), (whole_pages(5, 10), 10)] {
            let (rebuilder, mut before) = (rebuilder(images.len()), vec![]);
            for (i, rows) in images.iter().enumerate() {
                rebuilder.measure(i as u32, copy(rows));
                assert!(!rebuilder.needs_measuring(i as u32));
                let pages = rebuilder.pages();
                let ready: Vec<_> = pages.iter().filter(|page| page.is_ready).cloned().collect();
                assert_eq!(pages[..ready.len()], ready[..], "the pages that are ready come first");
                assert_eq!(ready[..before.len()], before[..], "a page that may be visible stays");
                before = ready;
                if i == images.len() / 2 {
                    assert!(!before.is_empty(), "the first page doesn't wait for the whole chapter");
                }
            }
            assert!(rebuilder.is_complete() && before.len() >= count, "{}", before.len());
            // Every row is there once.
            let pieces: Vec<_> = places(&before).concat();
            for (i, rows) in images.iter().enumerate() {
                let height: u32 = pieces.iter().filter(|piece| piece.0 == i as u32).map(|piece| piece.2 - piece.1).sum();
                assert_eq!(height as usize, 2 * rows.len());
            }
        }
    }
    #[test]
    fn whole_images_need_no_joining() {
        // An image without a drawing.
        let line = GrayscaleImage { pixels: vec![0; 300], width: 1, original_width: 1, original_height: 30_000 };
        let lines = rebuilder(3);
        assert!(lines.measure(0, line) && lines.keep_whole(1, 500) && lines.keep_whole(2, 0) && lines.is_complete() && !lines.has_changes());
        let images = whole_pages(5, 10);
        let rebuilder = rebuilder(10);
        rebuilder.measure(1, copy(&images[1]));
        assert_eq!(rebuilder.pages().iter().filter(|page| page.is_ready).count(), 0, "the first image is missing");
        rebuilder.measure(0, copy(&images[0]));
        assert_eq!(rebuilder.pages().iter().filter(|page| page.is_ready).count(), 1);
        assert!(!rebuilder.has_changes() && rebuilder.pages().iter().all(|page| page.cache_name.is_none()));
    }
    #[test]
    fn a_missing_image_shows_the_others_until_it_arrives() {
        let images = cut_pages(3, 16, 1500);
        let (rebuilder, whole) = (rebuilder(images.len()), rebuilder(images.len()));
        images.iter().enumerate().for_each(|(i, rows)| _ = whole.measure(i as u32, copy(rows)));
        let half = images.len() / 2;
        (0..half).for_each(|i| _ = rebuilder.measure(i as u32, copy(&images[i])));
        let before = rebuilder.pages();
        assert!(rebuilder.pause() && !rebuilder.pause() && !rebuilder.is_complete() && rebuilder.needs_measuring(half as u32));
        let paused = rebuilder.pages();
        assert!(paused.iter().all(|page| page.is_ready) && paused.len() == before.len());
        assert!(rebuilder.measure(half as u32, copy(&images[half])), "the pages after the pause are others");
        (half + 1..images.len()).for_each(|i| _ = rebuilder.measure(i as u32, copy(&images[i])));
        assert!(rebuilder.is_complete() && !rebuilder.pause());
        assert_eq!(rebuilder.pages(), whole.pages());
        // By hand, everything stays as it is on the screen.
        let rebuilder = super::tests::rebuilder(4);
        assert!(rebuilder.pause() && rebuilder.join_with_next(0) && rebuilder.is_complete());
        assert_eq!(rebuilder.pages().len(), 3);
    }
    #[test]
    fn an_image_that_cannot_be_searched_divides_the_chapter() {
        let (before, after) = (cut_pages(3, 16, 1500), glued_pages(1, 16, 4));
        let rebuilder = rebuilder(before.len() + 1 + after.len());
        before.iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(i as u32, copy(rows)));
        let animated = before.len() as u32;
        assert!(rebuilder.keep_whole(animated, 700) && !rebuilder.keep_whole(animated, 700) && !rebuilder.needs_measuring(animated));
        after.iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(animated + 1 + i as u32, copy(rows)));
        assert!(rebuilder.is_complete());
        let alone = |images: &[Rows]| {
            let rebuilder = super::tests::rebuilder(images.len());
            images.iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(i as u32, copy(rows)));
            places(&rebuilder.pages())
        };
        let mut expected = alone(&before);
        expected.push(vec![(animated, 0, 700)]);
        expected.extend(alone(&after).into_iter().map(|page| page.into_iter().map(|(image, start, end)| (image + animated + 1, start, end)).collect()));
        assert_eq!(places(&rebuilder.pages()), expected);
    }
    #[test]
    fn places_are_the_same_before_and_after_all_pages_are_found() {
        let images = glued_pages(1, 16, 4);
        let (partly, whole) = (rebuilder(images.len()), rebuilder(images.len()));
        images.iter().enumerate().for_each(|(i, rows)| _ = whole.measure(i as u32, copy(rows)));
        images[..3].iter().enumerate().for_each(|(i, rows)| _ = partly.measure(i as u32, copy(rows)));
        let at = |page, page_count, page_offset| ReadingPosition { page, page_count, page_offset };
        for page in 0..partly.pages().iter().filter(|page| page.is_ready).count() as u32 {
            let stored = partly.in_images(at(page, 0, 0.3));
            assert_eq!(stored.page_count as usize, images.len());
            assert_eq!(whole.from_images(&stored), Some(at(page, 16, 0.0)));
            assert_eq!(partly.from_images(&stored), Some(at(page, 0, 0.0)));
        }
        assert_eq!(whole.from_images(&at(5, 16, 0.0)), None, "it is a page already");
        assert_eq!(whole.in_images(at(99, 0, 0.0)).page as usize, images.len() - 1);
        // Ordinary pages stay what they are.
        let images = whole_pages(5, 10);
        let ordinary = rebuilder(10);
        images[..4].iter().enumerate().for_each(|(i, rows)| _ = ordinary.measure(i as u32, copy(rows)));
        assert_eq!(ordinary.in_images(at(2, 0, 0.7)), at(2, 10, 0.7));
        assert_eq!(ordinary.from_images(&at(2, 10, 0.7)), Some(at(2, 0, 0.7)));
    }
    #[test]
    fn progress_before_all_pages_are_found_counts_like_any_other() {
        let (test, t, images) = (Fixture::new(), |s: &str| s.to_owned(), glued_pages(1, 16, 4));
        let core = test.open();
        let names: Vec<_> = (0..images.len()).map(|i| format!("image{i}")).collect();
        let rebuilder = core.page_rebuilder(t("test"), t("a"), t("c1"), names.clone(), true).unwrap();
        images[..3].iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(i as u32, copy(rows)));
        let session = |history| {
            let chapters = ["c2", "c1"].map(|id| serde_json::from_value(serde_json::json!({ "id": id, "number": id[1..], "name": id, "uploads": [] })).unwrap());
            let session = ReadingSession::new(chapters.to_vec(), history, vec![], vec![], None, false);
            session.set_conditions(SessionConditions { options: ReaderOptions::default(), is_private: false, is_metered: false, downloads_next_chapters: false, is_locked: false, tracking: None });
            session
        };
        let chapter = |visible_pages: Range<u32>, page_count| SessionChapter { id: t("c1"), visible_pages: visible_pages.collect(), page_count, was_entered_from_end: false, rebuilder: Some(rebuilder.clone()) };
        let reading = session(vec![]);
        reading.start(chapter(0..8, 0), None, 0.0);
        reading.stop_skimming();
        let update = reading.page_reached(PageLocation { chapter: t("c1"), page: 6 }, 0.0, None, 1.0);
        let progress = update.progress_updates[0].progress.clone();
        assert_eq!((progress.page, progress.page_count), (1, 4), "a place in the images");
        let item = SeriesItem { id: t("a"), title: t("a"), ..Default::default() };
        core.record_reading(t("test"), item.clone(), progress, 5).unwrap();
        // The history, Continue Reading and the totals know it.
        assert_eq!(core.store.last_opened_chapters(&[t("test")], 0).unwrap().len(), 1);
        assert_eq!(core.store.history(&[t("test")], &HistoryQuery::default(), 0, 9).unwrap().len(), 1);
        assert_eq!(core.reading_totals(t("test")).unwrap().series_count, 1);
        // Also after the chapter was marked as unread.
        core.store.mark_chapters_unread("test", "a", &[t("c1")]).unwrap();
        let update = reading.page_reached(PageLocation { chapter: t("c1"), page: 5 }, 0.0, None, 2.0);
        core.record_reading(t("test"), item, update.progress_updates[0].progress.clone(), 5).unwrap();
        let history = core.series_history(t("test"), t("a")).unwrap();
        assert_eq!(history.len(), 1);

        images[3..].iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(3 + i as u32, copy(rows)));
        let again = session(history);
        assert!(again.starts_elsewhere(t("c1"), None, false));
        assert_eq!(again.start(chapter(0..16, 16), None, 0.0).position.page, 5, "the same page among all of them");
        assert_eq!(reading.add_chapter(chapter(0..8, 16)), Some(5));
        let progress = &reading.page_reached(PageLocation { chapter: t("c1"), page: 6 }, 0.0, None, 3.0).progress_updates[0].progress;
        assert_eq!((progress.page, progress.page_count), (6, 16), "once the number is known");
        // The end was reached before that, and the last page is hidden. Servers want to hear of the last image.
        let rebuilder = Arc::new(super::tests::rebuilder(4));
        rebuilder.pause();
        let hidden_end = SessionChapter { rebuilder: Some(rebuilder), ..chapter(0..3, 0) };
        let ending = session(vec![]);
        ending.start(hidden_end, None, 0.0);
        ending.stop_skimming();
        ending.page_reached(PageLocation { chapter: t("c1"), page: 2 }, 0.0, None, 1.0);
        ending.add_chapter(SessionChapter { id: t("c2"), rebuilder: None, ..chapter(0..9, 9) });
        let progress = &ending.page_reached(PageLocation { chapter: t("c2"), page: 0 }, 0.0, None, 2.0).progress_updates[0].progress;
        assert_eq!((progress.page, progress.page_count, progress.is_finished), (3, 4, true));
    }
    #[test]
    fn pages_are_joined_and_split_by_hand() {
        let (test, t) = (Fixture::new(), |s: &str| s.to_owned());
        let core = test.open();
        let open = |is_on| core.page_rebuilder(t("test"), t("a"), t("c1"), vec![t("x"), t("y"), t("z")], is_on).unwrap();
        let rebuilder = open(false);
        assert!(rebuilder.is_complete() && !rebuilder.has_changes());
        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder.clone()).unwrap();
        assert!(!open(true).is_complete(), "the setting can be turned on later");
        let saved = r#"{"images":3,"heights":[0,0,0],"pages":[[[0,0,0]],[[1,0,0]],[[2,0,0]]],"next":[3,0]}"#;
        core.store.cache_page("test", &saved_pages_key("a", "c1"), saved).unwrap();
        assert!(!open(true).is_complete(), "images that nobody looked at");
        (0..3).for_each(|i| rebuilder.set_height(i, 1000));
        assert!(rebuilder.join_with_next(0) && !rebuilder.join_with_next(1));
        // The first image is twice as wide, so the second one is shown twice as high as it is.
        assert!(rebuilder.split(0, 0.5, vec![800, 400]));
        assert_eq!(places(&rebuilder.pages()), [vec![(0, 0, 1000), (1, 0, 250)], vec![(1, 250, 1000)], vec![(2, 0, 1000)]]);
        assert_eq!((rebuilder.page_at(1, 0), rebuilder.page_at(1, 250), rebuilder.page_at(2, 0), rebuilder.page_at(3, 0)), (Some(0), Some(1), Some(2), None));
        assert!(!rebuilder.split(1, 0.0, vec![400]) && !rebuilder.split(9, 0.5, vec![]));
        assert!(rebuilder.join_with_next(0));
        assert_eq!(places(&rebuilder.pages())[0], [(0, 0, 1000), (1, 0, 1000)], "pieces that belong together become one again");
        let names: Vec<_> = rebuilder.pages().into_iter().map(|page| page.cache_name.is_some()).collect();
        assert_eq!(names, [true, false]);

        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder.clone()).unwrap();
        assert_eq!(open(false).pages(), rebuilder.pages(), "by hand counts without the setting, too");
        assert_eq!(core.page_rebuilder(t("test"), t("a"), t("c1"), vec![t("x")], false).unwrap().pages().len(), 1, "another version of the chapter");
        rebuilder.reset();
        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder.clone()).unwrap();
        assert!(open(true).is_complete() && open(true).is_by_hand() && !open(true).has_changes(), "the user wants the images");
        let rebuilder = open(true);
        rebuilder.restart();
        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder).unwrap();
        assert!(!open(true).is_complete() && !open(true).is_by_hand(), "the pages are found again");
    }
    #[test]
    fn changes_by_hand_are_kept_for_good() {
        let (test, t) = (Fixture::new(), |s: &str| s.to_owned());
        let core = test.open();
        let open = |core: &Vendetta, tracker: &str, series: &str, images: usize| {
            core.page_rebuilder(t(tracker), t(series), t("c1"), (0..images).map(|i| format!("image{i}")).collect(), true).unwrap()
        };
        let save = |series: &str, rebuilder| core.save_rebuilt_pages(t("one"), t(series), t("c1"), rebuilder).unwrap();
        let by_hand = |images| {
            let rebuilder = open(&core, "one", "a", images);
            (0..images as u32).for_each(|i| rebuilder.set_height(i, 1000));
            assert!(rebuilder.pause() && rebuilder.join_with_next(0));
            save("a", rebuilder);
        };
        by_hand(4);
        let found = || {
            let rebuilder = open(&core, "one", "found", 10);
            whole_pages(5, 10).iter().enumerate().for_each(|(i, rows)| _ = rebuilder.measure(i as u32, copy(rows)));
            save("found", rebuilder);
        };
        found();
        // Another upload of the chapter has pages of its own.
        by_hand(3);
        assert_eq!((open(&core, "one", "a", 4).pages().len(), open(&core, "one", "a", 3).pages().len()), (3, 2));
        core.store.cache_page("one", &saved_pages_key("a", "c1"), "{}").unwrap();

        // An update of the plugin does the same.
        core.store.clear_cache(Some("one")).unwrap();
        core.clear_cache().unwrap();
        assert!(!open(&core, "one", "found", 10).is_complete(), "what was found can be found again");
        assert_eq!(open(&core, "one", "a", 4).pages().len(), 3);
        assert_eq!(core.image_position("one", "a", "c1", 1, 3), (2, 4));

        // They follow the series to its new id, and to the trackers that it is linked to.
        let item = |id: &str| SeriesItem { id: t(id), title: t("A"), ..Default::default() };
        core.store.link_series(("one", &item("a")), ("two", &item("x"))).unwrap();
        assert_eq!(open(&core, "two", "x", 4).pages().len(), 3);
        let other = Fixture::new();
        let to = other.open();
        futures::executor::block_on(to.restore_backup(core.create_backup().unwrap(), None)).unwrap();
        assert_eq!((open(&to, "one", "a", 4).pages().len(), open(&to, "two", "x", 3).pages().len()), (3, 2));

        // Until the user wants the pages to be found again.
        let rebuilder = open(&core, "one", "a", 4);
        rebuilder.restart();
        save("a", rebuilder);
        assert!(!open(&core, "one", "a", 4).is_by_hand() && open(&core, "one", "a", 3).is_by_hand());
    }
    #[test]
    fn stored_pages_have_to_fit_the_images() {
        let restored = |saved: &str| {
            let rebuilder = rebuilder(2);
            rebuilder.restore(serde_json::from_str(&format!(r#"{{"images":2,"is_by_hand":true,"heights":[900,900],{saved}}}"#)).unwrap());
            rebuilder.pages();
            rebuilder.is_by_hand()
        };
        assert!(restored(r#""pages":[[[0,0,900],[1,0,300]],[[1,300,900]]],"next":[2,0]"#) && restored(r#""pages":[[[0,0,300]]],"next":[0,300]"#));
        for wrong in [r#""pages":[[[0,500,300]]],"next":[2,0]"#, r#""pages":[[[0,0,901]]],"next":[2,0]"#, r#""pages":[[[2,0,9]]],"next":[2,0]"#, r#""pages":[[]],"next":[2,0]"#] {
            assert!(!restored(wrong), "{wrong}");
        }
        for wrong in [r#""pages":[[[0,0,300]]],"next":[0,901]"#, r#""pages":[[[0,0,300]]],"next":[2,1]"#, r#""pages":[[[0,0,300]]],"next":[3,0]"#] {
            assert!(!restored(wrong), "{wrong}");
        }
    }
    #[test]
    fn changes_by_hand_stay_while_the_other_images_arrive() {
        let (test, t, images) = (Fixture::new(), |s: &str| s.to_owned(), whole_pages(5, 10));
        let core = test.open();
        let names: Vec<_> = (0..10).map(|i| format!("image{i}")).collect();
        let open = || core.page_rebuilder(t("test"), t("a"), t("c1"), names.clone(), true).unwrap();
        let rebuilder = open();
        (0..4).for_each(|i| assert!(rebuilder.measure(i, copy(&images[i as usize])) || i == 0));
        assert!(rebuilder.join_with_next(0) && !rebuilder.is_complete());
        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder).unwrap();
        let rebuilder = open();
        (0..10).for_each(|i| _ = rebuilder.measure(i, copy(&images[i as usize])));
        assert!(rebuilder.is_complete() && rebuilder.is_by_hand());
        core.set_page_mark(t("test"), t("a"), t("c1"), 0, vec![3], PageMark::Skipped, true).unwrap();
        core.save_rebuilt_pages(t("test"), t("a"), t("c1"), rebuilder.clone()).unwrap();
        let skipped = |pages| core.page_marks(t("test"), t("a"), t("c1"), pages).unwrap().skipped;
        assert_eq!((skipped(9), skipped(20)), (vec![3], vec![]), "from now on, the mark belongs to this version of the chapter");
        let pages = rebuilder.pages();
        assert_eq!((pages.len(), pages[0].pieces.len()), (9, 2));
        let image = |page, page_count| core.image_position("test", "a", "c1", page, page_count);
        assert_eq!((image(3, 9), image(3, 10), image(3, 20)), ((4, 10), (3, 10), (3, 20)));
        assert_eq!(pages[1..].iter().map(|page| page.pieces[0].image).collect::<Vec<_>>(), (2..10).collect::<Vec<_>>());
    }
    #[test]
    fn webtoons_are_left_out_unless_the_user_wants_it_for_the_series() {
        let (test, t) = (Fixture::new(), |s: &str| s.to_owned());
        let core = test.open();
        let series = ReaderScope::Series { tracker: t("test"), id: t("a") };
        let is_on = |direction| core.rebuilds_pages(t("test"), t("a"), direction).unwrap();
        let set = |scope: &ReaderScope, value| core.change_reader(scope.clone(), t("rebuildsPages"), value).unwrap();
        assert!(!is_on(Some(ReadingDirection::RightToLeft)), "off by default");
        set(&ReaderScope::All, FormValue::Toggle { is_on: true });
        assert!(is_on(Some(ReadingDirection::RightToLeft)) && is_on(None) && !is_on(Some(ReadingDirection::Vertical)));
        core.cache_long_strip(t("test"), t("a"), true).unwrap();
        assert!(!is_on(None) && is_on(Some(ReadingDirection::RightToLeft)), "joined pages look like a long strip, so the tracker counts more");
        let shows_on = || {
            let form = core.reader_form(series.clone(), ReaderMode::LongStrip, ReaderSettingsPage::LongStrip, None).unwrap();
            let row = form.into_iter().flat_map(|section| section.rows).find(|row| row.id == "rebuildsPages").unwrap();
            matches!(row.control, FormControl::Switch { is_on: true, .. })
        };
        assert!(!shows_on(), "it is on for all series, but not for this one");
        set(&series, FormValue::Toggle { is_on: true });
        assert!(is_on(Some(ReadingDirection::Vertical)) && shows_on());
        core.change_reader(series, t("mode"), FormValue::Text { text: t("strip") }).unwrap();
        assert!(!is_on(Some(ReadingDirection::RightToLeft)), "a long strip needs no pages");
    }
}
