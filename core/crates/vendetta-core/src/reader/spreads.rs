//! Groups pages into spreads, which fill the screen together, and lays them out.

use crate::model::ReadingDirection;
use crate::reader::frames::{ReaderFrame, ScreenHinge};
use crate::reader::panels::PagePanel;
use crate::settings::options::*;
use crate::settings::reader::ReaderOptions;
use crate::sources::chapter_matching::comparison_key;
use crate::t;

/// Pages with a lower height ratio are wide pages with two pages in one image, while no other page of the chapter is measured.
const WIDE_RATIO: f64 = 0.9;
/// A wide page is at least this much wider than the portrait pages of its chapter.
const DOUBLE_PAGE_WIDTH_FACTOR: f64 = 1.6;
/// Pages with a higher height ratio are parts of a long strip.
const LONG_STRIP_RATIO: f64 = 1.85;

/// What decides how a page is grouped with others.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageMetrics {
    /// Height divided by width, once the page is measured.
    pub height_ratio: Option<f64>,
    /// The user wants the page to be alone, although another would fit next to it.
    pub is_unpaired: bool,
    /// A wide page with a single drawing across both halves.
    pub is_double_spread: bool,
    /// What the user chose for this page.
    pub wide_page_choice: Option<WidePageChoice>,
}

/// How a single wide page is shown, whatever the setting for all of them is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WidePageChoice {
    Whole,
    /// Its halves, one after the other.
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PageRegion {
    Whole,
    Left,
    Right,
    /// Rotated to the right by 90 degrees, so that a wide page fills the screen.
    Rotated,
    RotatedLeft,
    /// The whole page, with the right half above the left one.
    StackedRightFirst,
    StackedLeftFirst,
}

/// The height ratio of a page that isn't measured yet.
#[uniffi::export]
pub fn default_height_ratio() -> f64 {
    1.45
}

#[uniffi::export]
impl PageRegion {
    /// The height ratio of this region of a page with the height ratio `page_ratio`.
    pub fn height_ratio(&self, page_ratio: f64) -> f64 {
        match self {
            Self::Whole => page_ratio,
            Self::Left | Self::Right => page_ratio * 2.0,
            Self::Rotated | Self::RotatedLeft => 1.0 / page_ratio.max(0.01),
            Self::StackedRightFirst | Self::StackedLeftFirst => page_ratio * 4.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SpreadPage {
    /// The index in the chapter, from 0.
    pub page: u32,
    pub region: PageRegion,
}

/// The zoom of a double tap. Pages that are small on the screen are enlarged more. `page` is the width of a page on the screen without zoom.
#[uniffi::export]
pub fn double_tap_zoom(page_width: f64, width: f64, height: f64, is_long_strip: bool) -> f64 {
    let min_zoom = if is_long_strip || page_width > width + 1.0 { 1.5 } else { 2.5 };
    (2.0 * width.min(height) / page_width.max(1.0)).clamp(min_zoom, if is_long_strip { 3.0 } else { 4.0 })
}

/// The layout of the pages of a spread.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SpreadLayout {
    /// All pages have the same height.
    pub height: f64,
    pub double_tap_zoom: f64,
    /// A single wide page of which one half fills the width of the screen at a time.
    pub shows_halves: bool,
    /// The left edges of the pages and the width of the spread, if the pages leave the fold of the screen free. Otherwise they touch each other.
    pub fold: Option<FoldLayout>,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FoldLayout {
    pub page_lefts: Vec<f64>,
    pub width: f64,
}

/// `height_ratios` are the height ratios of the visible regions from left to right, `original_height` is the height of the largest image in pixels.
#[uniffi::export]
pub fn lay_out_spread(height_ratios: Vec<f64>, original_height: Option<f64>, frame: ReaderFrame, fit: PageFit, wide_pages: WidePages) -> SpreadLayout {
    let ReaderFrame { width, height, .. } = frame;
    if let (Some(hinge), [left, right], PageFit::Screen | PageFit::Width) = (frame.hinge, height_ratios.as_slice(), fit) {
        return lay_out_around_fold([*left, *right], hinge, frame, fit);
    }
    // Width divided by height of all pages together.
    let aspect_ratio: f64 = height_ratios.iter().map(|s| 1.0 / s.max(0.01)).sum();
    let height_at_full_width = width / aspect_ratio;
    let is_wide = height_ratios.len() == 1 && aspect_ratio > 1.1 && height > width;
    let shows_halves = is_wide && fit == PageFit::Screen && wide_pages == WidePages::Halves;
    let spread_height = match fit {
        PageFit::Screen if shows_halves => (height_at_full_width * 2.0).min(height),
        PageFit::Screen if is_wide && wide_pages == WidePages::Zoom => height,
        // A part of a long strip would be too narrow to read, so it scrolls instead.
        PageFit::Screen if aspect_ratio < 1.0 / 3.0 => height_at_full_width,
        PageFit::Screen => height_at_full_width.min(height),
        PageFit::Width => height_at_full_width,
        PageFit::Height => height,
        PageFit::Original => original_height.unwrap_or(height_at_full_width.min(height)),
    };
    let narrowest_page = spread_height / height_ratios.iter().copied().fold(0.01, f64::max);
    SpreadLayout { height: spread_height, double_tap_zoom: double_tap_zoom(narrowest_page, width, height, false), shows_halves, fold: None }
}

/// Two pages that meet at the fold of the screen, one on each side of it.
fn lay_out_around_fold(height_ratios: [f64; 2], hinge: ScreenHinge, frame: ReaderFrame, fit: PageFit) -> SpreadLayout {
    let [left_ratio, right_ratio] = height_ratios.map(|r| r.max(0.01));
    let height_at_full_width = (hinge.left * left_ratio).min((frame.width - hinge.right) * right_ratio);
    let height = if fit == PageFit::Width { height_at_full_width } else { height_at_full_width.min(frame.height) };
    let narrowest_page = height / left_ratio.max(right_ratio);
    let fold = FoldLayout { page_lefts: vec![hinge.left - height / left_ratio, hinge.right], width: frame.width };
    SpreadLayout { height, double_tap_zoom: double_tap_zoom(narrowest_page, frame.width, frame.height, false), shows_halves: false, fold: Some(fold) }
}

/// The zoom of a page. The next pages keep it if the option for that is on.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageZoom {
    /// 1 means without zoom.
    pub scale: f64,
    /// The horizontal scroll position, from 0 (left) to 1 (right).
    pub horizontal_position: f64,
}

/// Whether only the margins of a zoomed page are outside of the screen. They stay hidden on the next pages, too, so the user reads straight
/// down and a swipe to the side turns the page. A wider page is read from one side to the other.
#[uniffi::export]
pub fn is_only_margin_hidden(width: f64, screen_width: f64) -> bool {
    width > screen_width && width <= screen_width * 1.35
}

/// A page at its position in a spread.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlacedPage {
    pub region: PageRegion,
    pub left: f64,
    pub width: f64,
    pub panels: Vec<PagePanel>,
}

/// The panels of all pages of a spread, in reading order and in the coordinates of the spread. `pages` are ordered from left to right.
/// Without those that would show the same on this screen as the panel before. Empty if no page has panels, or if all of them only show the whole page.
#[uniffi::export]
pub fn spread_panels(mut pages: Vec<PlacedPage>, height: f64, screen_width: f64, screen_height: f64, is_right_to_left: bool) -> Vec<PagePanel> {
    if is_right_to_left {
        pages.reverse();
    }
    // The panels belong to the whole page, so they don't fit half of one.
    pages.iter_mut().filter(|p| p.region != PageRegion::Whole).for_each(|p| p.panels.clear());
    if pages.iter().all(|p| p.panels.is_empty()) {
        return vec![];
    }
    // A page without panels next to one with panels counts as a single panel.
    const WHOLE_PAGE: &[PagePanel] = &[PagePanel { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 }];
    let mut panels: Vec<_> = pages.iter().flat_map(|page| {
        let across = |x: f64| page.left + page.width * x;
        let panels = if page.panels.is_empty() { WHOLE_PAGE } else { &page.panels };
        panels.iter().map(move |p| PagePanel { left: across(p.left), top: height * p.top, right: across(p.right), bottom: height * p.bottom })
    }).collect();
    let width = pages.iter().map(|p| p.left + p.width).fold(0.0, f64::max);
    let view = |panel: &PagePanel| panel_view(panel, (width, height), (screen_width, screen_height));
    // Panels as wide as the page would all show the whole page, and the taps would seem to do nothing.
    panels.dedup_by(|panel, previous| {
        let ((zoom, left, top), (previous_zoom, previous_left, previous_top)) = (view(panel), view(previous));
        (zoom / previous_zoom - 1.0).abs() < 0.1 && (left - previous_left).abs() * zoom < screen_width * 0.05 && (top - previous_top).abs() * zoom < screen_height * 0.05
    });
    if panels.len() == 1 && view(&panels[0]).0 < 1.1 { vec![] } else { panels }
}

/// The zoom at which a panel fills the screen, and the left and top edge of the visible part of the spread.
fn panel_view(panel: &PagePanel, spread: (f64, f64), screen: (f64, f64)) -> (f64, f64, f64) {
    // The same limits as in the apps.
    let zoom = (screen.0 / (panel.right - panel.left)).min(screen.1 / (panel.bottom - panel.top)).clamp(1.0, 6.0);
    let start = |center: f64, spread: f64, screen: f64| {
        let hidden = spread - screen / zoom;
        if hidden > 0.0 { (center - screen / zoom / 2.0).clamp(0.0, hidden) } else { hidden / 2.0 }
    };
    (zoom, start((panel.left + panel.right) / 2.0, spread.0, screen.0), start((panel.top + panel.bottom) / 2.0, spread.1, screen.1))
}

/// The step of a drag between panels: 1 for the next one, -1 for the previous one.
#[uniffi::export]
pub fn panel_step_for_drag(x: f64, y: f64, is_right_to_left: bool) -> i32 {
    let is_forward = if x.abs() > y.abs() { (x < 0.0) != is_right_to_left } else { y < 0.0 };
    if is_forward { 1 } else { -1 }
}

/// The visible part of a spread, which may be larger than the screen.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SpreadViewport {
    /// The distance from the left and top edge of the spread to those of the screen.
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub width: f64,
    pub height: f64,
    pub screen_width: f64,
    pub screen_height: f64,
    pub shows_half: bool,
    /// Only the margins are outside of the screen, and stay there.
    pub keeps_margins_hidden: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ScrollPosition {
    pub x: f64,
    pub y: f64,
}

/// Where a tap scrolls within a spread: sideways first, then to the next row. None at the end of the spread.
#[uniffi::export]
pub fn next_scroll_position(viewport: SpreadViewport, step: i32, is_right_to_left: bool) -> Option<ScrollPosition> {
    // Smaller distances aren't worth a tap.
    const MIN_SCROLL: f64 = 8.0;
    // A part of the previous area stays visible.
    const SCREEN_FRACTION: f64 = 0.8;
    let horizontal_step = f64::from(if is_right_to_left { -step } else { step });
    let max_x = if viewport.keeps_margins_hidden { 0.0 } else { (viewport.width - viewport.screen_width).max(0.0) };
    let max_y = (viewport.height - viewport.screen_height).max(0.0);
    let x = (viewport.scroll_x + horizontal_step * viewport.screen_width * if viewport.shows_half { 1.0 } else { SCREEN_FRACTION }).clamp(0.0, max_x);
    let y = (viewport.scroll_y + f64::from(step) * viewport.screen_height * SCREEN_FRACTION).clamp(0.0, max_y);
    if max_x > MIN_SCROLL && (x - viewport.scroll_x).abs() > MIN_SCROLL {
        Some(ScrollPosition { x, y: viewport.scroll_y })
    } else if max_y > MIN_SCROLL && (y - viewport.scroll_y).abs() > MIN_SCROLL {
        Some(ScrollPosition { x: if max_x <= MIN_SCROLL { viewport.scroll_x } else if horizontal_step > 0.0 { 0.0 } else { max_x }, y })
    } else {
        None
    }
}

/// Whether two pages can be next to each other.
#[uniffi::export]
pub fn can_pair_pages(options: ReaderOptions, mode: ReaderMode, frame: ReaderFrame) -> bool {
    let has_room = match options.two_page_mode {
        TwoPageMode::Never => false,
        TwoPageMode::Landscape => frame.is_landscape(),
        TwoPageMode::Unfolded => frame.is_unfolded(),
        TwoPageMode::Always => true,
    };
    has_room && mode != ReaderMode::Vertical && !mode.is_long_strip()
}

/// Another way to show a wide page, for the menu of that page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WidePageOption {
    pub choice: WidePageChoice,
    /// What is visible first: the whole page, or one of its halves.
    pub region: PageRegion,
    pub is_second_half: bool,
    pub label: String,
}

/// The other ways to show a wide page. Empty for all other pages, and in a long strip.
#[uniffi::export]
pub fn other_wide_page_options(pages: Vec<PageMetrics>, page: u32, options: ReaderOptions, mode: ReaderMode, frame: ReaderFrame) -> Vec<WidePageOption> {
    let threshold = wide_page_threshold(&pages);
    let Some(metrics) = pages.get(page as usize).filter(|p| !mode.is_long_strip() && p.height_ratio.is_some_and(|ratio| ratio < threshold)) else { return vec![] };
    // It fills the screen with one half after the other then, or rotated, so it isn't visible as a whole.
    let has_setting = metrics.wide_page_choice.is_none() && matches!(options.wide_pages, WidePages::Halves | WidePages::Zoom);
    let halves = halves_in_order(&options, mode);
    let regions: Vec<_> = group_into_spreads(pages, options, mode, frame).concat().iter().filter(|p| p.page == page).map(|p| p.region).collect();
    let whole = WidePageOption { choice: WidePageChoice::Whole, region: PageRegion::Whole, is_second_half: false, label: t::reader::SHOW_WHOLE_PAGE.into() };
    let half = |region, is_second_half, label: &str| WidePageOption { choice: WidePageChoice::Split, region, is_second_half, label: label.into() };
    let mut result = vec![];
    if regions != [PageRegion::Whole] || has_setting {
        result.push(whole);
    }
    if regions.len() == 1 {
        result.push(half(halves[0], false, t::reader::SHOW_FIRST_HALF.get()));
        result.push(half(halves[1], true, t::reader::SHOW_SECOND_HALF.get()));
    }
    result
}

/// The halves of a wide page in reading order.
fn halves_in_order(options: &ReaderOptions, mode: ReaderMode) -> [PageRegion; 2] {
    let is_from_right = (mode == ReaderMode::RightToLeft) != options.splits_in_reverse;
    if is_from_right { [PageRegion::Right, PageRegion::Left] } else { [PageRegion::Left, PageRegion::Right] }
}

#[uniffi::export]
impl ReaderOptions {
    /// Pages with a height ratio below this have to be checked for a drawing across both halves. None if the result would change nothing.
    pub fn spread_detection_ratio(&self, mode: ReaderMode) -> Option<f64> {
        (!mode.is_long_strip() && self.wide_pages == WidePages::Split && self.keeps_spreads_whole).then_some(1.0)
    }
}

/// The height ratio below which a page of this chapter is a wide one. It depends on the other pages, as all of them may be nearly square.
fn wide_page_threshold(pages: &[PageMetrics]) -> f64 {
    let mut portrait: Vec<_> = pages.iter().filter_map(|p| p.height_ratio).filter(|s| *s > 1.0).collect();
    portrait.sort_by(f64::total_cmp);
    portrait.get(portrait.len() / 2).map_or(WIDE_RATIO, |median| (median / DOUBLE_PAGE_WIDTH_FACTOR).min(1.0))
}

/// The spreads of a chapter in reading order: a page, half of one, or two next to each other. In a long strip every page is a spread.
#[uniffi::export]
pub fn group_into_spreads(pages: Vec<PageMetrics>, options: ReaderOptions, mode: ReaderMode, frame: ReaderFrame) -> Vec<Vec<SpreadPage>> {
    let whole = |page: usize| SpreadPage { page: page as u32, region: PageRegion::Whole };
    let can_pair = can_pair_pages(options.clone(), mode, frame);
    let threshold = wide_page_threshold(&pages);
    let is_wide = |page: &PageMetrics| page.height_ratio.is_some_and(|s| s < threshold);
    if mode.is_long_strip() {
        let region = match options.long_strip_wide_pages {
            LongStripWidePages::Whole => PageRegion::Whole,
            LongStripWidePages::RightFirst => PageRegion::StackedRightFirst,
            LongStripWidePages::LeftFirst => PageRegion::StackedLeftFirst,
            LongStripWidePages::Rotate => PageRegion::Rotated,
            LongStripWidePages::RotateLeft => PageRegion::RotatedLeft,
        };
        return pages.iter().enumerate().map(|(i, page)| vec![if is_wide(page) { SpreadPage { page: i as u32, region } } else { whole(i) }]).collect();
    }
    let mut spreads = vec![];
    // The index of a page that can still get a second one next to it.
    let mut unpaired: Option<usize> = None;
    for (i, page) in pages.iter().enumerate() {
        // The two pages before a wide one were printed as a pair. With an odd number of pages, the first one is alone.
        let is_first_after_wide = can_pair && unpaired.is_none() && spreads.last().is_none_or(|l: &Vec<SpreadPage>| l.len() == 1);
        if is_first_after_wide && has_odd_run(&pages[i..], i == 0 && options.shows_cover_alone, is_wide) {
            spreads.push(vec![whole(i)]);
            continue;
        }
        if is_wide(page) {
            spreads.extend(unpaired.take().map(|w| vec![whole(w)]));
            let is_split = match page.wide_page_choice {
                Some(choice) => choice == WidePageChoice::Split,
                None => options.wide_pages == WidePages::Split && !can_pair && !(options.keeps_spreads_whole && page.is_double_spread),
            };
            if is_split {
                spreads.extend(halves_in_order(&options, mode).map(|region| vec![SpreadPage { page: i as u32, region }]));
            } else {
                let region = match options.wide_pages {
                    _ if page.wide_page_choice.is_some() => PageRegion::Whole,
                    WidePages::Rotate if !frame.is_landscape() => PageRegion::Rotated,
                    WidePages::RotateLeft if !frame.is_landscape() => PageRegion::RotatedLeft,
                    WidePages::Whole | WidePages::Halves | WidePages::Zoom | WidePages::Split | WidePages::Rotate | WidePages::RotateLeft => PageRegion::Whole,
                };
                spreads.push(vec![SpreadPage { page: i as u32, region }]);
            }
        } else if !can_pair || i == 0 && options.shows_cover_alone || page.is_unpaired {
            spreads.extend(unpaired.take().map(|w| vec![whole(w)]));
            spreads.push(vec![whole(i)]);
        } else if let Some(first) = unpaired.take() {
            spreads.push(vec![whole(first), whole(i)]);
        } else {
            unpaired = Some(i);
        }
    }
    spreads.extend(unpaired.map(|w| vec![whole(w)]));
    spreads
}

/// Whether the next wide page comes after an odd number of pages.
fn has_odd_run(pages: &[PageMetrics], has_cover: bool, is_wide: impl Fn(&PageMetrics) -> bool) -> bool {
    let Some(count) = pages.iter().position(|p| p.is_unpaired || is_wide(p)) else { return false };
    !has_cover && !pages[count].is_unpaired && count % 2 == 1
}

/// The mode that "Automatic" stands for. Pages in the shape of a long strip count more than the tracker, as a series may exist in several formats.
pub(crate) fn default_mode(direction: Option<ReadingDirection>, is_tall: bool) -> ReaderMode {
    match direction {
        _ if is_tall => ReaderMode::LongStrip,
        Some(ReadingDirection::Vertical) => ReaderMode::LongStrip,
        Some(ReadingDirection::LeftToRight) => ReaderMode::LeftToRight,
        Some(ReadingDirection::RightToLeft) | None => ReaderMode::RightToLeft,
    }
}

/// Whether the chapter is a long strip. `height_ratios` are those of the measured pages out of `page_count`.
pub(crate) fn is_long_strip(height_ratios: &[f64], page_count: usize) -> bool {
    let long_page_count = height_ratios.iter().filter(|s| **s >= LONG_STRIP_RATIO).count();
    // A single long page isn't enough, and a cover may have another shape. A chapter with one or two pages is a long strip if one is very long.
    let is_short_long_strip = page_count <= 2 && height_ratios.iter().any(|s| *s > 2.4);
    (height_ratios.len() > 1 || page_count == 1) && long_page_count * 2 > height_ratios.len() || is_short_long_strip
}

/// The reading direction according to genres such as "Manhwa", as sources don't provide it.
pub(crate) fn direction_from_genres(genres: &[String]) -> Option<ReadingDirection> {
    let has = |words_for_direction: &[&str]| genres.iter().any(|g| words_for_direction.contains(&comparison_key(g).as_str()));
    if has(&["webtoon", "webtoons", "longstrip", "manhwa", "manhwas", "manhua", "manhuas", "манхва", "маньхуа", "вебтун", "웹툰", "条漫"]) {
        Some(ReadingDirection::Vertical)
    } else if has(&["comic", "comics", "westerncomic", "westerncomics", "комикс"]) {
        Some(ReadingDirection::LeftToRight)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: f64, height: f64) -> ReaderFrame {
        ReaderFrame { width, height, point_size: 1.0, hinge: None }
    }

    #[test]
    fn pages_leave_the_fold_free() {
        let lay_out = |ratios: &[f64], hinge, fit| lay_out_spread(ratios.to_vec(), Some(3000.0), ReaderFrame { hinge, ..frame(2100.0, 1800.0) }, fit, WidePages::Whole);
        let hinge = Some(ScreenHinge { left: 1000.0, right: 1100.0 });
        let both = lay_out(&[1.5, 1.5], hinge, PageFit::Screen);
        assert_eq!((both.height, both.fold), (1500.0, Some(FoldLayout { page_lefts: vec![0.0, 1100.0], width: 2100.0 })));
        let uneven = lay_out(&[1.5, 3.0], hinge, PageFit::Screen);
        assert_eq!((uneven.height, uneven.fold.unwrap().page_lefts), (1500.0, vec![0.0, 1100.0]), "a narrow page starts at the fold, too");
        let tall = lay_out(&[2.0, 2.0], hinge, PageFit::Screen);
        assert_eq!((tall.height, tall.fold.unwrap().page_lefts), (1800.0, vec![100.0, 1100.0]));
        assert_eq!(lay_out(&[2.0, 2.0], hinge, PageFit::Width).height, 2000.0);
        assert!([lay_out(&[1.5], hinge, PageFit::Screen), lay_out(&[1.5, 1.5], None, PageFit::Screen), lay_out(&[1.5, 1.5], hinge, PageFit::Original)].iter().all(|l| l.fold.is_none()));
    }
    #[test]
    fn folding_changes_between_one_and_two_pages() {
        let has_pairs = |two_page_mode, width, height| can_pair_pages(ReaderOptions { two_page_mode, ..Default::default() }, ReaderMode::RightToLeft, frame(width, height));
        let unfolded = |width, height| has_pairs(TwoPageMode::Unfolded, width, height);
        assert_eq!([unfolded(690.0, 829.0), unfolded(829.0, 690.0), unfolded(344.0, 882.0), unfolded(882.0, 344.0)], [true, true, false, false]);
        assert!(!has_pairs(TwoPageMode::Landscape, 690.0, 829.0) && has_pairs(TwoPageMode::Landscape, 882.0, 344.0), "as before");
    }
    #[test]
    fn wide_pages_can_be_shown_differently() {
        let regions = |page, wide_pages, wide_page_choice, mode| {
            let pages = [Some(1.4), Some(0.7), None].map(|height_ratio| PageMetrics { height_ratio, is_unpaired: false, is_double_spread: false, wide_page_choice }).to_vec();
            let options = ReaderOptions { wide_pages, ..Default::default() };
            other_wide_page_options(pages, page, options, mode, frame(1000.0, 2000.0)).iter().map(|o| (o.region, o.is_second_half)).collect::<Vec<_>>()
        };
        let halves = [(PageRegion::Right, false), (PageRegion::Left, true)];
        let all = [[(PageRegion::Whole, false)].as_slice(), &halves].concat();
        let of_wide = |wide_pages, choice| regions(1, wide_pages, choice, ReaderMode::RightToLeft);
        assert_eq!(of_wide(WidePages::Whole, None), halves);
        assert_eq!(regions(1, WidePages::Whole, None, ReaderMode::LeftToRight), [(PageRegion::Left, false), (PageRegion::Right, true)]);
        assert_eq!(of_wide(WidePages::Split, None), [(PageRegion::Whole, false)]);
        assert_eq!([WidePages::Rotate, WidePages::Zoom].map(|wide_pages| of_wide(wide_pages, None)), [all.clone(), all]);
        assert_eq!((of_wide(WidePages::Zoom, Some(WidePageChoice::Whole)), of_wide(WidePages::Whole, Some(WidePageChoice::Split)).len()), (halves.to_vec(), 1));
        assert!([0, 2, 3].iter().all(|page| regions(*page, WidePages::Whole, None, ReaderMode::RightToLeft).is_empty()) && regions(1, WidePages::Whole, None, ReaderMode::LongStrip).is_empty());
    }

    #[test]
    fn pages_are_grouped_into_spreads() {
        let shape = |c: char| PageMetrics { height_ratio: Some(if "wdhe".contains(c) { 0.7 } else { 1.4 }), is_unpaired: c == 'a', is_double_spread: c == 'd', wide_page_choice: match c { 'h' => Some(WidePageChoice::Split), 'e' => Some(WidePageChoice::Whole), _ => None } };
        let show = |pages: &str, options: &ReaderOptions, mode, landscape: bool| {
            let spreads = group_into_spreads(pages.chars().map(shape).collect(), options.clone(), mode, if landscape { frame(2000.0, 1000.0) } else { frame(1000.0, 2000.0) });
            spreads.iter().map(|l| l.iter().map(|p| format!("{}{}", p.page, match p.region { PageRegion::Whole => "", PageRegion::Left => "l", PageRegion::Right => "r", PageRegion::Rotated => "o", PageRegion::RotatedLeft => "O", PageRegion::StackedRightFirst => "R", PageRegion::StackedLeftFirst => "L" })).collect::<Vec<_>>().join("+")).collect::<Vec<_>>().join(" ")
        };
        let pairs = ReaderOptions { two_page_mode: TwoPageMode::Always, shows_cover_alone: true, wide_pages: WidePages::Split, splits_in_reverse: false, ..Default::default() };
        assert_eq!(show("ppppp", &pairs, ReaderMode::RightToLeft, false), "0 1+2 3+4");
        assert_eq!(show("ppwppap", &pairs, ReaderMode::RightToLeft, false), "0 1 2 3+4 5 6");
        assert_eq!(show("ppp", &pairs, ReaderMode::Vertical, true), "0 1 2");
        assert_eq!(show("pppppwppp", &pairs, ReaderMode::RightToLeft, false), "0 1+2 3+4 5 6+7 8");
        assert_eq!(show("ppppwppp", &pairs, ReaderMode::RightToLeft, false), "0 1 2+3 4 5+6 7", "the two pages before a wide one are a pair");
        let bare = ReaderOptions { shows_cover_alone: false, ..pairs.clone() };
        assert_eq!((show("pppw", &bare, ReaderMode::RightToLeft, false).as_str(), show("ppppw", &bare, ReaderMode::RightToLeft, false).as_str()), ("0 1+2 3", "0+1 2+3 4"));
        assert_eq!(show("pppaw", &pairs, ReaderMode::RightToLeft, false), "0 1+2 3 4", "a page that the user unpaired counts more");
        let single = ReaderOptions { two_page_mode: TwoPageMode::Landscape, ..pairs.clone() };
        assert_eq!(show("pwp", &single, ReaderMode::RightToLeft, false), "0 1r 1l 2");
        assert_eq!(show("pwp", &single, ReaderMode::LeftToRight, false), "0 1l 1r 2");
        assert_eq!(show("pwp", &ReaderOptions { splits_in_reverse: true, ..single.clone() }, ReaderMode::LeftToRight, false), "0 1r 1l 2");
        assert_eq!(show("dw", &single, ReaderMode::LeftToRight, false), "0l 0r 1l 1r");
        let careful = ReaderOptions { keeps_spreads_whole: true, ..single.clone() };
        assert_eq!(show("dw", &careful, ReaderMode::LeftToRight, false), "0 1l 1r");
        assert_eq!(careful.spread_detection_ratio(ReaderMode::LeftToRight), Some(1.0));
        assert_eq!((single.spread_detection_ratio(ReaderMode::LeftToRight), careful.spread_detection_ratio(ReaderMode::LongStrip)), (None, None), "the result would change nothing");
        assert_eq!(show("pw", &ReaderOptions { wide_pages: WidePages::Rotate, ..single.clone() }, ReaderMode::LeftToRight, false), "0 1o");
        assert_eq!(show("whe", &single, ReaderMode::RightToLeft, false), "0r 0l 1r 1l 2", "a page that the user wants whole");
        let whole = ReaderOptions { wide_pages: WidePages::Rotate, ..single.clone() };
        assert_eq!(show("whe", &whole, ReaderMode::RightToLeft, false), "0o 1r 1l 2");
        assert_eq!(show("pph", &pairs, ReaderMode::LeftToRight, false), "0 1 2l 2r", "next to pairs");
        let to_the_left = ReaderOptions { wide_pages: WidePages::RotateLeft, ..single };
        assert_eq!([false, true].map(|landscape| show("pw", &to_the_left, ReaderMode::LeftToRight, landscape)), ["0 1O", "0 1"]);
        let strip = |strip_wide| show("pw", &ReaderOptions { long_strip_wide_pages: strip_wide, wide_pages: WidePages::Split, ..ReaderOptions::default() }, ReaderMode::LongStrip, false);
        assert_eq!([LongStripWidePages::Whole, LongStripWidePages::RightFirst, LongStripWidePages::LeftFirst, LongStripWidePages::Rotate, LongStripWidePages::RotateLeft].map(strip), ["0 1", "0 1R", "0 1L", "0 1o", "0 1O"]);
    }

    #[test]
    fn wide_pages_depend_on_the_shape_of_the_others() {
        let below = |shapes: &[f64]| wide_page_threshold(&shapes.iter().map(|s| PageMetrics { height_ratio: Some(*s), is_unpaired: false, is_double_spread: false, wide_page_choice: None }).collect::<Vec<_>>());
        assert_eq!(below(&[]), WIDE_RATIO);
        assert_eq!(below(&[0.7, 0.7]), WIDE_RATIO, "only wide pages");
        assert!((0.7..0.95).contains(&below(&[1.4, 1.42, 0.7, 1.5])));
        assert!(below(&[1.1, 1.1, 0.8]) < 0.8, "a slightly wider page among nearly square ones isn't a wide page");
        assert_eq!(below(&[2.2, 2.2]), 1.0, "a portrait page is never wide");
    }

    #[test]
    fn spreads_fit_the_screen() {
        let size = |shapes: &[f64], fit, wide| lay_out_spread(shapes.to_vec(), Some(3000.0), frame(1000.0, 2000.0), fit, wide);
        assert_eq!(size(&[1.4], PageFit::Screen, WidePages::Whole), SpreadLayout { height: 1400.0, double_tap_zoom: 2.5, shows_halves: false, fold: None });
        assert_eq!(size(&[2.0, 2.0], PageFit::Screen, WidePages::Halves), SpreadLayout { height: 1000.0, double_tap_zoom: 4.0, shows_halves: false, fold: None });
        assert_eq!(size(&[0.7], PageFit::Screen, WidePages::Whole).height, 700.0);
        assert_eq!(size(&[0.7], PageFit::Screen, WidePages::Halves), SpreadLayout { height: 1400.0, double_tap_zoom: 1.5, shows_halves: true, fold: None });
        assert_eq!(size(&[0.7], PageFit::Screen, WidePages::Zoom).height, 2000.0);
        assert!(!size(&[1.4], PageFit::Screen, WidePages::Halves).shows_halves);
        assert_eq!(size(&[6.0], PageFit::Screen, WidePages::Whole).height, 6000.0, "a part of a long strip");
        assert_eq!((size(&[1.4], PageFit::Height, WidePages::Whole).height, size(&[1.4], PageFit::Original, WidePages::Whole).height), (2000.0, 3000.0));
        assert_eq!(lay_out_spread(vec![0.7], None, frame(2000.0, 1000.0), PageFit::Screen, WidePages::Halves).height, 1000.0, "the page fits in landscape");
        assert_eq!((double_tap_zoom(1000.0, 1000.0, 2000.0, true), double_tap_zoom(500.0, 1000.0, 2000.0, true)), (2.0, 3.0));
    }

    #[test]
    fn small_overflow_counts_as_margin() {
        assert_eq!([1000.0, 1200.0, 2500.0].map(|width| is_only_margin_hidden(width, 1000.0)), [false, true, false]);
    }

    #[test]
    fn regions_have_their_own_height_ratio() {
        assert_eq!([PageRegion::Whole, PageRegion::Left, PageRegion::Rotated, PageRegion::StackedLeftFirst].map(|p| p.height_ratio(0.5)), [0.5, 1.0, 2.0, 2.0]);
        assert!(PageRegion::Rotated.height_ratio(0.0).is_finite());
    }
    #[test]
    fn panels_of_a_spread_are_ordered_by_page() {
        let panel = |left, top, right, bottom| PagePanel { left, top, right, bottom };
        let page = |left, panels| PlacedPage { region: PageRegion::Whole, left, width: 100.0, panels };
        let two = || vec![panel(0.0, 0.0, 1.0, 0.5), panel(0.0, 0.5, 1.0, 1.0)];
        let (upper, lower, other) = (panel(100.0, 0.0, 200.0, 75.0), panel(100.0, 75.0, 200.0, 150.0), panel(0.0, 0.0, 100.0, 150.0));
        let panels = |pages, is_right_to_left| spread_panels(pages, 150.0, 200.0, 150.0, is_right_to_left);
        assert_eq!(panels(vec![page(0.0, vec![]), page(100.0, two())], false), [other, upper, lower]);
        assert_eq!(panels(vec![page(0.0, vec![]), page(100.0, two())], true), [upper, lower, other]);
        assert_eq!(panels(vec![page(0.0, vec![]), page(100.0, vec![])], true), []);
        assert_eq!(panels(vec![PlacedPage { region: PageRegion::Left, ..page(0.0, two()) }], false), []);
        assert_eq!([(-9.0, 2.0, false), (-9.0, 2.0, true), (2.0, -9.0, true), (2.0, 9.0, false)].map(|(x, y, from_right)| panel_step_for_drag(x, y, from_right)), [1, -1, 1, -1]);
    }
    #[test]
    fn panels_that_show_the_same_are_left_out() {
        let panel = |left, top, right, bottom| PagePanel { left, top, right, bottom };
        let page = |panels| vec![PlacedPage { region: PageRegion::Whole, left: 0.0, width: 100.0, panels }];
        let shown = |panels, screen_height| spread_panels(page(panels), 150.0, 100.0, screen_height, false).len();
        let rows = || (0..4).map(|i| panel(0.0, f64::from(i) * 0.25, 1.0, f64::from(i + 1) * 0.25)).collect::<Vec<_>>();
        assert_eq!(shown(rows(), 200.0), 0, "four panels as wide as the page");
        assert_eq!(shown(rows(), 40.0), 4, "a wide screen only shows one of them");
        let small = panel(0.0, 0.5, 0.4, 0.75);
        assert_eq!(shown([rows(), vec![small]].concat(), 200.0), 2, "the page, then the small panel");
        assert_eq!(shown([vec![small], rows()].concat(), 200.0), 2);
        assert_eq!(shown(vec![small, panel(0.6, 0.5, 1.0, 0.75)], 200.0), 2, "side by side");
    }
    #[test]
    fn taps_scroll_within_a_large_page() {
        let at = |x, y| SpreadViewport { scroll_x: x, scroll_y: y, width: 1500.0, height: 2000.0, screen_width: 1000.0, screen_height: 1000.0, shows_half: false, keeps_margins_hidden: false };
        let on = |now, step, from_right| next_scroll_position(now, step, from_right).map(|c| (c.x, c.y));
        assert_eq!([on(at(0.0, 0.0), 1, false), on(at(500.0, 0.0), 1, false), on(at(0.0, 800.0), 1, false), on(at(500.0, 1000.0), 1, false)], [Some((500.0, 0.0)), Some((0.0, 800.0)), Some((500.0, 800.0)), None]);
        assert_eq!([on(at(500.0, 0.0), 1, true), on(at(0.0, 0.0), 1, true), on(at(0.0, 0.0), -1, false)], [Some((0.0, 0.0)), Some((500.0, 800.0)), None]);
        assert_eq!(on(at(0.0, 1000.0), -1, false), Some((500.0, 200.0)), "backwards");
        assert_eq!(on(SpreadViewport { keeps_margins_hidden: true, ..at(250.0, 0.0) }, 1, false), Some((250.0, 800.0)), "straight down");
        let half = SpreadViewport { width: 2000.0, height: 900.0, shows_half: true, ..at(0.0, 0.0) };
        assert_eq!((on(half, 1, false), on(SpreadViewport { scroll_x: 1000.0, ..half }, 1, false)), (Some((1000.0, 0.0)), None));
        assert_eq!(on(SpreadViewport { scroll_x: -50.0, scroll_y: -20.0, width: 900.0, height: 960.0, ..at(0.0, 0.0) }, 1, false), None, "the page fits on the screen");
    }

    #[test]
    fn genres_determine_the_direction() {
        let of = |genres: &[&str]| direction_from_genres(&genres.iter().map(|g| g.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["Action", "Manhwa"]), Some(ReadingDirection::Vertical));
        assert_eq!(of(&["Long-Strip"]), Some(ReadingDirection::Vertical));
        assert_eq!(of(&["Comic", "Drama"]), Some(ReadingDirection::LeftToRight));
        assert_eq!(of(&["Manga", "Drama"]), None);
    }
}
