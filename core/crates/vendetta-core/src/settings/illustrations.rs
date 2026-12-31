//! Small illustrations of the options of a setting. Both apps draw them inside the outline of a phone.

use std::collections::HashMap;

use crate::reader::chapter_transitions::ChapterTransitionStyle;
use crate::reader::inputs::zone;
use crate::settings::options::{CornerStyle, PageFit, ReaderBackground, ReaderMode, StatusLinePosition, TapSize, TapZones, TwoPageMode, WidePages};
use crate::settings::reader::ReaderOptions;
use crate::settings::styles::{CardLook, ControlLook, HeadingLook, MoreLook, SelectorLook, Style};
use crate::trackers::manifest::ThemeVariant;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum IllustrationColor {
    /// A page or a cover.
    Page,
    /// Parts of the screen that aren't the subject.
    Muted,
    Accent,
    Text,
    Forward,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ArrowDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Positions and sizes are fractions of the phone's screen. Anything outside of it is clipped.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum IllustrationShape {
    /// `radius` is a fraction of the screen's width.
    Block { x: f64, y: f64, width: f64, height: f64, radius: f64, color: IllustrationColor },
    /// The text is centered on this point.
    Arrow { x: f64, y: f64, direction: ArrowDirection },
    Label { x: f64, y: f64, text: String },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Illustration {
    /// Whether the phone is in landscape orientation.
    pub is_wide: bool,
    pub shapes: Vec<IllustrationShape>,
    /// Colors that replace the app's, by the names in `ThemeVariant.colors`. Empty for the app's colors.
    pub colors: HashMap<String, String>,
}

fn block(x: f64, y: f64, width: f64, height: f64, color: IllustrationColor) -> IllustrationShape {
    IllustrationShape::Block { x, y, width, height, radius: 0.04, color }
}
fn page(x: f64, y: f64, width: f64, height: f64) -> IllustrationShape {
    block(x, y, width, height, IllustrationColor::Page)
}
fn label(x: f64, y: f64, text: &str) -> IllustrationShape {
    IllustrationShape::Label { x, y, text: text.to_owned() }
}
fn illustration(shapes: Vec<IllustrationShape>) -> Illustration {
    Illustration { is_wide: false, shapes, colors: HashMap::new() }
}

pub(crate) trait Illustrated: Copy {
    fn illustration(self) -> Illustration;
}

impl Illustrated for ReaderMode {
    fn illustration(self) -> Illustration {
        let arrow = |x, y, heading| IllustrationShape::Arrow { x, y, direction: heading };
        illustration(match self {
            Self::Automatic => vec![page(0.2, 0.2, 0.6, 0.6), label(0.5, 0.5, "Auto")],
            // A part of the next page is visible at its edge.
            Self::RightToLeft => vec![block(-0.55, 0.22, 0.68, 0.5, IllustrationColor::Muted), page(0.2, 0.22, 0.68, 0.5), label(0.54, 0.47, "1"), arrow(0.5, 0.86, ArrowDirection::Left)],
            Self::LeftToRight => vec![page(0.12, 0.22, 0.68, 0.5), block(0.87, 0.22, 0.68, 0.5, IllustrationColor::Muted), label(0.46, 0.47, "1"), arrow(0.5, 0.86, ArrowDirection::Right)],
            Self::Vertical => vec![page(0.12, 0.1, 0.6, 0.5), block(0.12, 0.66, 0.6, 0.5, IllustrationColor::Muted), label(0.42, 0.35, "1"), label(0.42, 0.82, "2"), arrow(0.86, 0.5, ArrowDirection::Down)],
            Self::LongStrip => vec![page(0.12, -0.1, 0.6, 1.2), label(0.42, 0.2, "1"), label(0.42, 0.5, "2"), label(0.42, 0.8, "3"), arrow(0.86, 0.5, ArrowDirection::Down)],
            Self::LongStripWithGaps => vec![
                page(0.12, -0.1, 0.6, 0.42), page(0.12, 0.36, 0.6, 0.28), page(0.12, 0.68, 0.6, 0.42),
                label(0.42, 0.16, "1"), label(0.42, 0.5, "2"), label(0.42, 0.84, "3"), arrow(0.86, 0.5, ArrowDirection::Down),
            ],
        })
    }
}

impl Illustrated for PageFit {
    fn illustration(self) -> Illustration {
        illustration(match self {
            Self::Screen => vec![page(0.06, 0.18, 0.88, 0.64), label(0.5, 0.5, "1")],
            Self::Width => vec![page(0.0, 0.1, 1.0, 1.2), label(0.5, 0.5, "1"), IllustrationShape::Arrow { x: 0.5, y: 0.86, direction: ArrowDirection::Down }],
            Self::Height => vec![page(0.0, 0.0, 1.4, 1.0), label(0.5, 0.5, "1"), IllustrationShape::Arrow { x: 0.5, y: 0.86, direction: ArrowDirection::Right }],
            Self::Original => vec![page(0.24, 0.32, 0.52, 0.36), label(0.5, 0.5, "1:1")],
        })
    }
}

impl Illustrated for WidePages {
    fn illustration(self) -> Illustration {
        illustration(match self {
            Self::Whole => vec![page(0.03, 0.36, 0.465, 0.28), page(0.505, 0.36, 0.465, 0.28), label(0.265, 0.5, "1"), label(0.735, 0.5, "2")],
            Self::Halves => vec![page(0.04, 0.18, 1.84, 0.64), label(0.5, 0.5, "1"), IllustrationShape::Arrow { x: 0.5, y: 0.72, direction: ArrowDirection::Right }],
            Self::Zoom => vec![page(0.1, 0.0, 0.88, 1.0), page(1.0, 0.0, 0.9, 1.0), page(-0.8, 0.0, 0.88, 1.0), label(0.54, 0.5, "1"), IllustrationShape::Arrow { x: 0.54, y: 0.86, direction: ArrowDirection::Right }],
            Self::Split => vec![page(0.12, 0.1, 0.76, 0.52), block(0.12, 0.68, 0.76, 0.52, IllustrationColor::Muted), label(0.5, 0.36, "1"), label(0.5, 0.84, "2")],
            Self::Rotate => vec![page(0.12, 0.05, 0.76, 0.44), page(0.12, 0.51, 0.76, 0.44), label(0.5, 0.27, "1"), label(0.5, 0.73, "2"), IllustrationShape::Arrow { x: 0.5, y: 0.5, direction: ArrowDirection::Down }],
            Self::RotateLeft => vec![page(0.12, 0.05, 0.76, 0.44), page(0.12, 0.51, 0.76, 0.44), label(0.5, 0.27, "2"), label(0.5, 0.73, "1"), IllustrationShape::Arrow { x: 0.5, y: 0.5, direction: ArrowDirection::Up }],
        })
    }
}

/// Shows the end of one chapter and the beginning of the next.
impl Illustrated for ChapterTransitionStyle {
    fn illustration(self) -> Illustration {
        let bar = |y: f64, width: f64, color| IllustrationShape::Block { x: 0.5 - width / 2.0, y, width, height: 0.03, radius: 0.02, color };
        let pages = |end: f64, start: f64| vec![page(0.12, -0.1, 0.76, end + 0.1), page(0.12, start, 0.76, 1.1 - start), label(0.5, end / 2.0, "1"), label(0.5, (1.0 + start) / 2.0, "2")];
        let mut shapes = match self {
            Self::Card => pages(0.3, 0.7),
            Self::Line => pages(0.45, 0.55),
            Self::Off => pages(0.497, 0.503),
        };
        match self {
            Self::Card => shapes.extend([block(0.12, 0.35, 0.76, 0.3, IllustrationColor::Muted), bar(0.42, 0.3, IllustrationColor::Text), bar(0.48, 0.5, IllustrationColor::Text), bar(0.56, 0.4, IllustrationColor::Accent)]),
            Self::Line => shapes.push(bar(0.485, 0.6, IllustrationColor::Accent)),
            Self::Off => {}
        }
        illustration(shapes)
    }
}

impl Illustrated for TwoPageMode {
    fn illustration(self) -> Illustration {
        let one = vec![page(0.06, 0.18, 0.88, 0.64), label(0.5, 0.5, "1")];
        let two = |y: f64, height: f64| vec![page(0.04, y, 0.455, height), page(0.505, y, 0.455, height), label(0.27, 0.5, "1"), label(0.73, 0.5, "2")];
        match self {
            Self::Never => illustration(one),
            Self::Landscape => Illustration { is_wide: true, ..illustration(two(0.06, 0.88)) },
            // The line in the middle is the fold.
            Self::Unfolded => Illustration { is_wide: true, ..illustration([two(0.06, 0.88), vec![block(0.4925, 0.0, 0.015, 1.0, IllustrationColor::Accent)]].concat()) },
            Self::Always => illustration(two(0.33, 0.34)),
        }
    }
}

impl Illustrated for StatusLinePosition {
    fn illustration(self) -> Illustration {
        let (x, y) = match self {
            Self::Bottom => (0.34, 0.92),
            Self::BottomLeft => (0.08, 0.92),
            Self::BottomRight => (0.6, 0.92),
            Self::Top => (0.34, 0.05),
            Self::TopLeft => (0.08, 0.05),
            Self::TopRight => (0.6, 0.05),
        };
        illustration(vec![page(0.06, 0.18, 0.88, 0.64), block(x, y, 0.32, 0.03, IllustrationColor::Accent)])
    }
}

impl Illustrated for ReaderBackground {
    fn illustration(self) -> Illustration {
        let color = match self {
            Self::Black => "#000000",
            Self::Gray => "#2b2b2b",
            Self::White => "#ffffff",
            Self::System => "",
            Self::Page => "#5b4a7d",
        };
        let shapes = vec![page(0.1, 0.2, 0.8, 0.58)];
        if self == Self::Page {
            let colors = [("background", color), ("card", "#8f7cb8")].map(|(n, c)| (n.to_owned(), c.to_owned())).into();
            return Illustration { colors, ..illustration(shapes) };
        }
        let colors = [("background", color), ("card", "#8e8e93")].into_iter().filter(|_| !color.is_empty()).map(|(n, c)| (n.to_owned(), c.to_owned())).collect();
        Illustration { colors, ..illustration(shapes) }
    }
}

impl Illustrated for CornerStyle {
    fn illustration(self) -> Illustration {
        let radius = match self {
            Self::Tracker | Self::Small => 0.05,
            Self::Square => 0.0,
            Self::Large => 0.14,
        };
        let mut shapes: Vec<_> = [(0.08, 0.1), (0.54, 0.1), (0.08, 0.54), (0.54, 0.54)]
            .map(|(x, y)| IllustrationShape::Block { x, y, width: 0.38, height: 0.36, radius, color: IllustrationColor::Page })
            .into();
        if self == Self::Tracker {
            shapes.push(label(0.5, 0.5, "Auto"));
        }
        illustration(shapes)
    }
}

/// Shows a heading, some series, a selector and a button.
pub(crate) fn style(s: &Style) -> Illustration {
    let bar = |x: f64, y: f64, width: f64, color| IllustrationShape::Block { x, y, width, height: 0.03, radius: 0.02, color };
    let radius = if s.controls == ControlLook::Capsule { 0.08 } else { 0.02 };
    let corner = if s.controls == ControlLook::Capsule { 0.05 } else { 0.03 };
    let mut shapes = vec![];
    if s.heading == HeadingLook::Strip {
        shapes.push(IllustrationShape::Block { x: 0.0, y: 0.06, width: 1.0, height: 0.07, radius: 0.0, color: IllustrationColor::Muted });
    }
    shapes.push(bar(0.08, 0.08, 0.36, IllustrationColor::Text));
    if s.more == MoreLook::Link {
        shapes.push(bar(0.5, 0.08, 0.16, IllustrationColor::Accent));
    }
    // The selector.
    match s.selector {
        SelectorLook::Slider => shapes.extend([(0.0, IllustrationColor::Accent), (0.24, IllustrationColor::Muted)].map(|(x, color)| IllustrationShape::Block { x: 0.08 + x, y: 0.15, width: 0.22, height: 0.06, radius, color })),
        SelectorLook::Joined => shapes.extend([(0.0, IllustrationColor::Accent), (0.23, IllustrationColor::Muted)].map(|(x, color)| IllustrationShape::Block { x: 0.08 + x, y: 0.15, width: 0.22, height: 0.06, radius: 0.0, color })),
        SelectorLook::Underline => shapes.extend([bar(0.08, 0.16, 0.2, IllustrationColor::Text), bar(0.34, 0.16, 0.2, IllustrationColor::Muted), IllustrationShape::Block { x: 0.08, y: 0.2, width: 0.2, height: 0.012, radius: 0.0, color: IllustrationColor::Accent }]),
        SelectorLook::Folder => shapes.extend([
            IllustrationShape::Block { x: 0.08, y: 0.15, width: 0.84, height: 0.07, radius: 0.0, color: IllustrationColor::Muted },
            IllustrationShape::Block { x: 0.08, y: 0.15, width: 0.28, height: 0.07, radius: 0.0, color: IllustrationColor::Page },
            bar(0.12, 0.17, 0.2, IllustrationColor::Text),
        ]),
    }
    let width = 0.4;
    for x in [0.08, 0.52] {
        if s.card == CardLook::Boxed {
            shapes.push(IllustrationShape::Block { x: x - 0.02, y: 0.26, width: width + 0.04, height: 0.45, radius: corner, color: IllustrationColor::Muted });
        }
        shapes.push(IllustrationShape::Block { x, y: 0.27, width, height: 0.35, radius: corner, color: IllustrationColor::Page });
        shapes.push(match s.card {
            CardLook::Below => bar(x, 0.65, 0.3, IllustrationColor::Text),
            CardLook::Boxed => bar(x + 0.03, 0.655, 0.28, IllustrationColor::Text),
            CardLook::OnCover => bar(x + 0.04, 0.56, 0.28, IllustrationColor::Text),
        });
        if s.shows_score {
            shapes.push(IllustrationShape::Block { x: x + 0.24, y: 0.555, width: 0.13, height: 0.045, radius: 0.03, color: IllustrationColor::Text });
        }
        if s.shows_facts {
            shapes.push(IllustrationShape::Block { x: x + 0.03, y: 0.55, width: 0.3, height: 0.045, radius: 0.01, color: IllustrationColor::Accent });
        }
    }
    shapes.push(IllustrationShape::Block { x: 0.08, y: 0.8, width: 0.84, height: 0.1, radius, color: IllustrationColor::Accent });
    illustration(shapes)
}

/// Shows `count` covers in a row. 0 is automatic.
pub(crate) fn columns(count: u32) -> Illustration {
    let across = if count == 0 { 3 } else { count.min(6) };
    let (gap, edge) = (0.05, 0.08);
    let width = (1.0 - 2.0 * edge - gap * f64::from(across - 1)) / f64::from(across);
    // Covers have an aspect ratio of 2:3, and the height is relative to the taller side of the phone.
    let height = width * 1.5 * 0.6;
    let mut shapes = vec![];
    let mut y = 0.07;
    while y < 1.0 {
        for column in 0..across {
            shapes.push(IllustrationShape::Block { x: edge + f64::from(column) * (width + gap), y, width, height, radius: 0.03, color: IllustrationColor::Page });
        }
        y += height + gap * 0.6;
    }
    if count == 0 {
        shapes.push(label(0.5, 0.5, "Auto"));
    }
    illustration(shapes)
}

/// Shows the tap zones. `size` replaces the one in the options.
pub(crate) fn tap_zones(zones: TapZones, size: Option<TapSize>, o: &ReaderOptions, mode: ReaderMode) -> Illustration {
    let (own, swap, chosen) = if mode.is_long_strip() { (&o.custom_long_strip_tap_zones, o.long_strip_tap_inversion, o.long_strip_tap_size) } else { (&o.custom_page_tap_zones, o.page_tap_inversion, o.page_tap_size) };
    let size = size.unwrap_or(chosen);
    // All vertical and horizontal edges of the zones.
    let reach = size.reach();
    let mut down = [0.0, 0.2, reach, 1.0 - reach, 0.8, 1.0];
    down.sort_by(f64::total_cmp);
    let across = [0.0, reach, 1.0 - reach, 1.0];
    let mut shapes = vec![];
    for x in across.windows(2) {
        for y in down.windows(2).filter(|y| y[1] > y[0]) {
            let Some(color) = zone(zones, own, mode, swap, size, (x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0).zone_color() else { continue };
            shapes.push(IllustrationShape::Block { x: x[0], y: y[0], width: x[1] - x[0], height: y[1] - y[0], radius: 0.0, color });
        }
    }
    if zones == TapZones::Automatic {
        shapes.push(label(0.5, 0.5, "Auto"));
    }
    illustration(shapes)
}

#[uniffi::export]
impl ReaderOptions {
    /// The current tap zones, shown over the page for a moment after they changed.
    pub fn tap_zones_illustration(&self, mode: ReaderMode) -> Illustration {
        let zones = if mode.is_long_strip() { self.long_strip_tap_zones } else { self.page_tap_zones };
        let mut picture = tap_zones(zones, None, self, mode);
        picture.shapes.retain(|m| matches!(m, IllustrationShape::Block { .. }));
        picture
    }
}

/// Shows a page of the app in the colors of a theme.
pub(crate) fn theme(variant: Option<&ThemeVariant>) -> Illustration {
    let text = |x: f64, y: f64, width: f64, color| IllustrationShape::Block { x, y, width, height: 0.035, radius: 0.02, color };
    let mut shapes = vec![text(0.08, 0.1, 0.5, IllustrationColor::Text)];
    for x in [0.08, 0.38, 0.68] {
        shapes.push(page(x, 0.2, 0.25, 0.24));
        shapes.push(text(x, 0.47, 0.2, IllustrationColor::Muted));
    }
    shapes.push(text(0.08, 0.58, 0.36, IllustrationColor::Text));
    shapes.push(text(0.08, 0.65, 0.7, IllustrationColor::Muted));
    shapes.push(IllustrationShape::Block { x: 0.08, y: 0.78, width: 0.84, height: 0.11, radius: 0.09, color: IllustrationColor::Accent });
    Illustration { colors: variant.map(|v| v.colors.clone()).unwrap_or_default(), ..illustration(shapes) }
}

/// The preview in the theme editor.
#[uniffi::export]
pub fn theme_illustration(theme: ThemeVariant) -> Illustration {
    self::theme(Some(&theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::options::TapInversion;

    #[test]
    fn zones_over_a_page_are_those_that_count_there() {
        let options = ReaderOptions { page_tap_zones: TapZones::Automatic, long_strip_tap_zones: TapZones::Off, ..Default::default() };
        let page = options.tap_zones_illustration(ReaderMode::RightToLeft);
        assert!(!page.shapes.is_empty() && page.shapes.iter().all(|m| matches!(m, IllustrationShape::Block { .. })), "no words over a page");
        assert!(options.tap_zones_illustration(ReaderMode::LongStrip).shapes.is_empty());
        let turned = ReaderOptions { page_tap_inversion: TapInversion::Horizontal, ..options.clone() };
        assert_ne!(turned.tap_zones_illustration(ReaderMode::RightToLeft), page);
        assert_eq!(turned.tap_zones_illustration(ReaderMode::LongStrip), options.tap_zones_illustration(ReaderMode::LongStrip));
    }
}
