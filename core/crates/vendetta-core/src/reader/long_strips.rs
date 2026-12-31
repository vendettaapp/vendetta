//! The layout of long strips: their width and margins, and where a tap or a swipe stops.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::reader::notices::ReaderNotice;
use crate::reader::page_analysis::PageGap;
use crate::settings::options::MarginUsage;
use crate::settings::layers::ReaderScope;
use crate::{FormValue, Result, Vendetta, t};

/// The largest margin on each side, as a fraction of the width. The rest is still wide enough to read.
pub(crate) const MAX_MARGIN: f64 = 0.3;

/// How far a tap scrolls a long strip. Stored as a number, or as a word for the others.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum LongStripTap {
    /// A part of the height of the screen.
    ScreenPart { share: f64 },
    Page,
    /// A page where the next one fits on the screen, and the usual part of the screen elsewhere.
    FittingPage,
}

const USUAL_SHARE: f64 = 0.75;

impl Default for LongStripTap {
    fn default() -> Self {
        Self::ScreenPart { share: USUAL_SHARE }
    }
}
impl LongStripTap {
    /// What the user can choose from. A share that an earlier version allowed is among them while it is used.
    pub(crate) fn choices(self) -> Vec<Self> {
        let mut shares = vec![0.25, 0.5, USUAL_SHARE, 0.9, 1.0];
        if let Self::ScreenPart { share } = self && !shares.contains(&share) {
            shares.push(share);
            shares.sort_by(f64::total_cmp);
        }
        shares.into_iter().map(|share| Self::ScreenPart { share }).chain([Self::Page, Self::FittingPage]).collect()
    }
    pub(crate) fn label(self) -> String {
        match self {
            Self::ScreenPart { share } => t::strip_tap::share(format!("{:.0}%", share * 100.0)),
            Self::Page => t::strip_tap::PAGE.get().to_owned(),
            Self::FittingPage => t::strip_tap::FITTING.get().to_owned(),
        }
    }
    pub(crate) fn stored(self) -> String {
        match self {
            Self::ScreenPart { share } => format!("{share:?}"),
            Self::Page => "page".to_owned(),
            Self::FittingPage => "fitting".to_owned(),
        }
    }
    fn share(self) -> f64 {
        if let Self::ScreenPart { share } = self { share } else { USUAL_SHARE }
    }
}
impl Serialize for LongStripTap {
    fn serialize<S: Serializer>(&self, to: S) -> std::result::Result<S::Ok, S::Error> {
        if let Self::ScreenPart { share } = self { to.serialize_f64(*share) } else { to.serialize_str(&self.stored()) }
    }
}
impl<'de> Deserialize<'de> for LongStripTap {
    fn deserialize<D: Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
        let share = |share: Option<f64>| share.filter(|s| (0.05..=1.0).contains(s)).map(|share| Self::ScreenPart { share });
        let tap = match Value::deserialize(from)? {
            Value::Number(number) => share(number.as_f64()),
            Value::String(text) => match text.as_str() {
                "page" => Some(Self::Page),
                "fitting" => Some(Self::FittingPage),
                // The form only knows texts.
                _ => share(text.parse().ok()),
            },
            _ => None,
        };
        tap.ok_or_else(|| D::Error::custom("not a distance for taps"))
    }
}

/// The margin on each side of a long strip, as a fraction of its width.
#[uniffi::export]
pub fn long_strip_margin(padding: f64, usage: MarginUsage, is_landscape: bool) -> f64 {
    match usage {
        MarginUsage::Always => padding,
        MarginUsage::Portrait => if is_landscape { 0.0 } else { padding },
        MarginUsage::Landscape => if is_landscape { padding } else { 0.0 },
    }
}

/// The width of a long strip before its margins are applied. It is limited, as pages across a wide screen would be too large to read. `point` is the size of a point in pixels.
#[uniffi::export]
pub fn long_strip_width(width: f64, height: f64, point_size: f64) -> f64 {
    width.min((500.0 * point_size).max(height * 0.8))
}

/// The smallest scale of a pinch on a long strip that isn't zoomed. There it has the largest margins.
#[uniffi::export]
pub fn min_long_strip_pinch_scale(padding: f64, usage: MarginUsage, is_landscape: bool) -> f64 {
    if long_strip_margin(padding, usage, is_landscape) == 0.0 && padding > 0.0 {
        // The setting allows no margins in this orientation.
        return 1.0;
    }
    ((1.0 - 2.0 * MAX_MARGIN) / (1.0 - 2.0 * padding)).min(1.0)
}

/// The margin after a pinch by `scale`. None for a pinch that zooms in, or for a very small one.
fn margin_after_pinch(margin: f64, scale: f64) -> Option<f64> {
    let width = (1.0 - 2.0 * margin) * scale;
    let is_margin_change = scale < 0.93 || scale > 1.05 && margin > 0.0 && width < 1.08;
    is_margin_change.then(|| (((1.0 - width) / 2.0).clamp(0.0, MAX_MARGIN) * 100.0).round() / 100.0)
}

#[uniffi::export]
impl Vendetta {
    /// Changes the margins after a pinch by `scale`, compared to the strip without zoom. The change only applies to `scope`, usually this series.
    /// Returns a notice if something changed.
    pub fn pinch_long_strip(&self, scope: ReaderScope, scale: f64, is_landscape: bool) -> Result<Option<ReaderNotice>> {
        let options = self.reader_options(scope.clone())?;
        if options.disables_zoom_out {
            return Ok(None);
        }
        // The setting allows no margins in this orientation.
        if long_strip_margin(1.0, options.side_padding_usage, is_landscape) == 0.0 && options.side_padding > 0.0 {
            return Ok(None);
        }
        let margin = options.side_padding;
        let Some(new_margin) = margin_after_pinch(margin, scale).filter(|new_margin| *new_margin != margin) else { return Ok(None) };
        if margin == 0.0 && options.side_padding_usage != MarginUsage::Always {
            // The setting for the orientation isn't visible without margins, so it may still be set from earlier ones.
            self.change_reader(scope.clone(), "paddingUse".to_owned(), FormValue::Text { text: "always".to_owned() })?;
        }
        self.change_reader(scope.clone(), "padding".to_owned(), FormValue::Number { number: new_margin })?;
        Ok(Some(ReaderNotice::MarginsChanged { current: new_margin, previous: margin, scope }))
    }
}

/// A page or a transition between chapters. The positions are relative to the top of the screen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LongStripItem {
    pub top: f64,
    pub bottom: f64,
    /// The empty rows of the page. None while the page isn't loaded.
    pub gaps: Option<Vec<PageGap>>,
}

/// How far a tap scrolls, always more than 0. `items` are the items on and around the screen from top to bottom, and `height` is
/// that of the screen. A tap never scrolls past something that wasn't visible.
#[uniffi::export]
pub fn long_strip_scroll_distance(items: Vec<LongStripItem>, height: f64, is_forward: bool, tap: LongStripTap) -> f64 {
    // The distance if there is no better place to stop.
    let step = height * tap.share();
    match tap {
        LongStripTap::ScreenPart { .. } => {}
        LongStripTap::Page => return match distance_to_page(&items, is_forward) {
            Some(distance) if distance <= height => distance,
            // The rest of a page that is taller than the screen shows first, in steps that end with the page.
            Some(distance) if is_forward => step.min(distance - height).max(height * 0.2),
            _ => step,
        },
        LongStripTap::FittingPage => {
            let distance = distance_to_page(&items, is_forward);
            let next = items.iter().find(|item| distance.is_some_and(|d| (item.top - if is_forward { d } else { -d }).abs() < 0.5));
            if let Some(distance) = distance.filter(|d| *d <= height && next.is_some_and(|item| item.bottom - item.top <= height)) {
                return distance;
            }
        }
    }
    let Some(mut gaps) = gaps_near_screen(&items, height) else { return step };
    if !is_forward {
        // Scrolling back is the same mirrored vertically.
        gaps = gaps.iter().rev().map(|b| (height - b.1, height - b.0)).collect();
    }
    // A part of the gap stays visible, so that the panel doesn't touch the edge of the screen.
    let visible_part = |gap: &(f64, f64)| ((gap.1 - gap.0) / 2.0).min(height * 0.04);
    if let Some(gap) = gaps.iter().find(|b| b.0 <= height && b.1 >= height) {
        return (gap.1 - visible_part(gap)).max(height * 0.2);
    }
    // The panel at the lower edge is only partly visible. Scrolling to its start shows all of it, if that is far enough down.
    if let Some(gap) = gaps.iter().rev().find(|b| b.1 < height && b.1 > height * 0.25) {
        return gap.1 - visible_part(gap);
    }
    // The panel is higher than the screen, so the rest of it is divided into equal steps.
    match gaps.iter().find(|b| b.0 > height) {
        Some(gap) if gap.0 + visible_part(gap) > height * 1.25 => {
            let rest = gap.0 + visible_part(gap) - height;
            rest / (rest / (height * 0.85)).ceil()
        }
        _ => step,
    }
}

/// How far it is until the next or previous page starts at the top of the screen. None if there is no such page around it.
fn distance_to_page(items: &[LongStripItem], is_forward: bool) -> Option<f64> {
    // A page that is only a little off is already there.
    const TOLERANCE: f64 = 4.0;
    if is_forward { items.iter().map(|item| item.top).find(|top| *top > TOLERANCE) } else { items.iter().rev().map(|item| -item.top).find(|distance| *distance > TOLERANCE) }
}

/// The gaps on and around the screen, as far as all pages are loaded. None if a page on the screen isn't.
fn gaps_near_screen(items: &[LongStripItem], height: f64) -> Option<Vec<(f64, f64)>> {
    let is_on_screen = |p: &&LongStripItem| p.bottom > 1.0 && p.top < height - 1.0;
    let first = items.iter().position(|p| is_on_screen(&p))?;
    let last = items.iter().rposition(|p| is_on_screen(&p))?;
    if items[first..=last].iter().any(|p| p.gaps.is_none()) {
        return None;
    }
    let first = items[..first].iter().rposition(|p| p.gaps.is_none()).map_or(0, |i| i + 1);
    let last = items[last..].iter().position(|p| p.gaps.is_none()).map_or(items.len(), |i| last + i) - 1;
    let mut gaps: Vec<(f64, f64)> = vec![];
    let mut end = items[first].top;
    for item in &items[first..=last] {
        let height = item.bottom - item.top;
        // The space between two pages is empty, too.
        let gap_before = (item.top > end + 0.5).then_some((end, item.top));
        let page_gaps = item.gaps.iter().flatten().map(|b| (item.top + b.start * height, item.top + b.end * height));
        for gap in gap_before.into_iter().chain(page_gaps) {
            match gaps.last_mut() {
                Some(before) if gap.0 - before.1 < 1.0 => before.1 = gap.1.max(before.1),
                _ => gaps.push(gap),
            }
        }
        end = item.bottom;
    }
    Some(gaps)
}

/// The transition between two chapters.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LongStripTransition {
    pub top: f64,
    pub bottom: f64,
}

/// Where a swipe stops that would move the top of the screen from `from` down to `to`. It stops with a transition in the middle of the screen,
/// so that the user doesn't get into the next chapter by accident. The next swipe continues.
#[uniffi::export]
pub fn snap_to_transition(transitions: Vec<LongStripTransition>, from: f64, to: f64, height: f64) -> f64 {
    let stops = transitions.iter().map(|b| (b.top + b.bottom - height) / 2.0);
    // A transition that is nearly in the middle was already visible.
    stops.filter(|stop| *stop > from + height * 0.1).fold(to, f64::min)
}

/// The distance from the middle of a page to the middle of its visible part, which is where the loading indicator goes.
/// `top` and `bottom` of the page are relative to the top of the screen. `room` is the smallest distance to both edges of the page.
#[uniffi::export]
pub fn visible_middle_offset(top: f64, bottom: f64, height: f64, room: f64) -> f64 {
    let max_offset = ((bottom - top) / 2.0 - room).max(0.0);
    ((top.max(0.0) + bottom.min(height)) / 2.0 - (top + bottom) / 2.0).clamp(-max_offset, max_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipes_stop_at_chapter_transitions() {
        let breaks = [5000.0, 9000.0].map(|top| LongStripTransition { top, bottom: top + 400.0 });
        let stop = |from, to| snap_to_transition(breaks.to_vec(), from, to, 1000.0);
        assert_eq!(stop(1000.0, 3000.0), 3000.0, "the swipe ends before the transition");
        assert_eq!(stop(1000.0, 20000.0), 4700.0);
        assert_eq!(stop(4700.0, 7000.0), 7000.0, "the next swipe continues");
        assert_eq!(stop(4650.0, 20000.0), 8700.0);
    }

    /// A page that starts at `top` and has these gaps.
    fn page(top: f64, height: f64, gaps: &[(f64, f64)]) -> LongStripItem {
        LongStripItem { top, bottom: top + height, gaps: Some(gaps.iter().map(|b| PageGap { start: b.0 / height, end: b.1 / height }).collect()) }
    }
    fn not_loaded(top: f64, height: f64) -> LongStripItem {
        LongStripItem { gaps: None, ..page(top, height, &[]) }
    }
    const STEP: f64 = 750.0;

    #[test]
    fn taps_stop_before_partly_visible_panels() {
        let next = |items: &[LongStripItem]| long_strip_scroll_distance(items.to_vec(), 1000.0, true, LongStripTap::default()).round();
        assert_eq!(next(&[page(0.0, 3000.0, &[(600.0, 700.0)])]), 660.0, "to the start of the panel at the lower edge");
        assert_eq!(next(&[page(0.0, 3000.0, &[(600.0, 700.0), (900.0, 1800.0)])]), 1760.0, "past an empty area");
        assert_eq!(next(&[page(0.0, 5000.0, &[(2500.0, 2600.0)])]), 770.0, "a tall panel in two equal steps");
        assert_eq!(next(&[page(0.0, 5000.0, &[(1100.0, 1200.0)])]), STEP, "nearly at the end of the panel");
        assert_eq!(next(&[page(-200.0, 700.0, &[]), page(500.0, 2000.0, &[])]), STEP, "no gap to stop at");
        assert_eq!(next(&[page(-200.0, 700.0, &[(650.0, 700.0)]), page(500.0, 2000.0, &[(0.0, 100.0)])]), 560.0, "gaps of two pages are combined");
        assert_eq!(next(&[page(0.0, 600.0, &[]), page(620.0, 2000.0, &[])]), 610.0, "the space between two pages is a gap");
        assert_eq!(next(&[page(0.0, 600.0, &[(500.0, 520.0)]), not_loaded(600.0, 900.0)]), STEP, "that page isn't loaded");
    }

    #[test]
    fn taps_can_go_from_page_to_page() {
        let short = [page(-300.0, 600.0, &[]), page(300.0, 600.0, &[]), page(900.0, 600.0, &[])];
        let scroll = |items: &[LongStripItem], is_forward, tap| long_strip_scroll_distance(items.to_vec(), 1000.0, is_forward, tap);
        assert_eq!([LongStripTap::Page, LongStripTap::FittingPage].map(|tap| (scroll(&short, true, tap), scroll(&short, false, tap))), [(300.0, 300.0); 2]);
        let at_top = [page(-600.0, 600.0, &[]), page(1.0, 600.0, &[]), page(601.0, 600.0, &[])];
        assert_eq!((scroll(&at_top, true, LongStripTap::Page), scroll(&at_top, false, LongStripTap::Page)), (601.0, 600.0), "a page at the top is behind the user");
        let tall = [page(0.0, 1900.0, &[]), page(1900.0, 1900.0, &[])];
        assert_eq!((scroll(&tall, true, LongStripTap::Page), scroll(&tall, true, LongStripTap::FittingPage)), (STEP, STEP));
        let near_end = [page(-700.0, 1900.0, &[]), page(1200.0, 1900.0, &[])];
        assert_eq!((scroll(&near_end, true, LongStripTap::Page), scroll(&near_end, true, LongStripTap::FittingPage)), (200.0, STEP), "to the end of the page, then on");
        let end = [page(-900.0, 1900.0, &[]), page(1000.0, 1900.0, &[])];
        assert_eq!((scroll(&end, true, LongStripTap::Page), scroll(&end, true, LongStripTap::FittingPage)), (1000.0, STEP));
        assert_eq!(scroll(&[page(0.0, 800.0, &[])], true, LongStripTap::Page), STEP, "the last page");
    }

    #[test]
    fn scrolling_back_mirrors_scrolling_forward() {
        let items = [page(-3000.0, 4000.0, &[(3300.0, 3400.0)])];
        // The gap is 300 below the top of the screen, and the panel above it ends at the lower edge.
        assert_eq!(long_strip_scroll_distance(items.to_vec(), 1000.0, false, LongStripTap::default()).round(), 660.0);
    }

    #[test]
    fn no_drawing_is_scrolled_past() {
        let mut seed = 7_u64;
        let mut random = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % limit) as f64
        };
        for _ in 0..300 {
            let mut gaps = vec![];
            let mut y = 0.0;
            while y < 9000.0 {
                let start = y + 50.0 + random(1800);
                y = start + random(500);
                gaps.push((start, y));
            }
            let mut top = 0.0;
            while top < 7000.0 {
                let step = long_strip_scroll_distance(vec![page(-top, 12_000.0, &gaps)], 1000.0, true, LongStripTap::default());
                assert!(step >= 200.0, "every tap scrolls");
                let (from, to) = (top + 1000.0, top + step);
                assert!(to <= from || gaps.iter().any(|b| b.0 <= from && b.1 >= to), "{from} to {to} was never visible");
                top += step;
            }
        }
    }

    #[test]
    fn the_loading_indicator_is_in_the_visible_part_of_a_page() {
        let at = |top: f64, bottom: f64| (top + bottom) / 2.0 + visible_middle_offset(top, bottom, 1000.0, 40.0);
        assert_eq!((at(0.0, 9000.0), at(-3000.0, 9000.0), at(-3000.0, 600.0), at(200.0, 800.0)), (500.0, 500.0, 300.0, 500.0));
        assert_eq!((at(980.0, 9000.0), at(2000.0, 9000.0), at(-9000.0, 10.0)), (1020.0, 2040.0, -30.0), "never across the edge of the page");
        assert_eq!(at(0.0, 50.0), 25.0, "in the middle of a page that is too small");
    }

    #[test]
    fn long_strips_have_a_maximum_width() {
        assert_eq!([(390.0, 844.0, 1.0), (1180.0, 820.0, 1.0), (844.0, 390.0, 1.0), (2400.0, 1080.0, 3.0)].map(|(w, h, p)| long_strip_width(w, h, p)), [390.0, 656.0, 500.0, 1500.0]);
    }
    #[test]
    fn pinching_changes_the_margins_of_the_series() {
        assert_eq!((margin_after_pinch(0.0, 0.8), margin_after_pinch(0.0, 0.97), margin_after_pinch(0.0, 0.1)), (Some(0.1), None, Some(MAX_MARGIN)));
        assert_eq!((margin_after_pinch(0.1, 1.2), margin_after_pinch(0.2, 1.7), margin_after_pinch(0.0, 1.05), margin_after_pinch(0.0, 1.5)), (Some(0.02), Some(0.0), None, None));
        assert_eq!(margin_after_pinch(0.1, 2.0), None, "a pinch that zooms in");
        let smallest = |padding, is_landscape| min_long_strip_pinch_scale(padding, MarginUsage::Portrait, is_landscape);
        assert_eq!((smallest(0.0, false), smallest(MAX_MARGIN, false), smallest(0.2, true)), (0.4, 1.0, 1.0));
        assert_eq!(margin_after_pinch(0.1, smallest(0.1, false)), Some(MAX_MARGIN));

        let core = crate::tests::Fixture::new().open();
        let series = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let all = || core.reader_options(ReaderScope::All).unwrap().side_padding;
        assert_eq!(core.pinch_long_strip(series(), 0.8, false).unwrap(), Some(ReaderNotice::MarginsChanged { current: 0.1, previous: 0.0, scope: series() }));
        assert_eq!((core.pinch_long_strip(series(), 1.0, false).unwrap(), all()), (None, 0.0), "only for this series");
        // The margins equal those of all series again, but another pinch still changes only this series.
        core.pinch_long_strip(series(), 1.25, false).unwrap().unwrap();
        assert_eq!(core.custom_reader_scope(series()).unwrap(), None);
        core.pinch_long_strip(series(), 0.8, false).unwrap().unwrap();
        assert_eq!((core.reader_options(series()).unwrap().side_padding, all()), (0.1, 0.0));
        core.change_reader(series(), "padding".into(), FormValue::Number { number: 0.2 }).unwrap();
        assert_eq!(core.custom_reader_scope(series()).unwrap(), Some(series()));
        let notice = core.pinch_long_strip(series(), 0.5, false).unwrap().unwrap();
        assert!(matches!(notice, ReaderNotice::MarginsChanged { scope: ReaderScope::Series { .. }, .. }));
        assert_eq!(notice.text(), "Side margins: 30% · This Series");
        assert_eq!((core.reader_options(series()).unwrap().side_padding > 0.2, all()), (true, 0.0));

        let set = |id: &str, value| core.change_reader(series(), id.into(), value).unwrap();
        set("paddingUse", FormValue::Text { text: "upright".into() });
        let now = || core.reader_options(series()).map(|o| (o.side_padding, o.side_padding_usage)).unwrap();
        let before = now();
        assert_eq!(core.pinch_long_strip(series(), 0.6, true).unwrap(), None);
        set("disablesZoomOut", FormValue::Toggle { is_on: true });
        assert_eq!(core.pinch_long_strip(series(), 0.9, false).unwrap(), None);
        set("disablesZoomOut", FormValue::Toggle { is_on: false });
        assert_eq!(now(), before, "margins are off in landscape");
        set("padding", FormValue::Number { number: 0.0 });
        assert!(core.pinch_long_strip(series(), 0.6, true).unwrap().is_some());
        assert_eq!(now(), (0.2, MarginUsage::Always), "without margins the setting for the orientation isn't visible");
    }
}
