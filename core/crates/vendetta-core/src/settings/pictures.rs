//! Small drawings that show what a choice does. Both apps draw them from here, inside the outline of a phone.

use std::collections::HashMap;

use crate::settings::options::{Corners, PageFit, ReaderBackdrop, ReaderMode, TapSize, TapSwap, TapZones, TwoPages, WidePages};
use crate::settings::styles::{CardLook, ControlLook, HeadingLook, MoreLook, SelectorLook, Style};
use crate::trackers::manifest::ThemeVariant;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum Tone {
    /// A page or a cover.
    Page,
    /// What is there without being looked at.
    Quiet,
    Accent,
    Text,
    Forward,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum Heading {
    Left,
    Right,
    Up,
    Down,
}

/// Places and sizes go from 0 to 1 across the phone's screen. What reaches past it is cut off.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Mark {
    /// `radius` is a part of the screen's width.
    Block { x: f64, y: f64, width: f64, height: f64, radius: f64, tone: Tone },
    /// Around this point.
    Arrow { x: f64, y: f64, heading: Heading },
    Label { x: f64, y: f64, text: String },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Picture {
    /// The phone lies on its side.
    pub is_wide: bool,
    pub marks: Vec<Mark>,
    /// Behind it all, and instead of the app's own, by the names in `ThemeVariant.colors`. Empty for the app's.
    pub colors: HashMap<String, String>,
}

fn block(x: f64, y: f64, width: f64, height: f64, tone: Tone) -> Mark {
    Mark::Block { x, y, width, height, radius: 0.04, tone }
}
fn page(x: f64, y: f64, width: f64, height: f64) -> Mark {
    block(x, y, width, height, Tone::Page)
}
fn label(x: f64, y: f64, text: &str) -> Mark {
    Mark::Label { x, y, text: text.to_owned() }
}
fn picture(marks: Vec<Mark>) -> Picture {
    Picture { is_wide: false, marks, colors: HashMap::new() }
}

pub(crate) trait Pictured: Copy {
    fn picture(self) -> Picture;
}

impl Pictured for ReaderMode {
    fn picture(self) -> Picture {
        let arrow = |x, y, heading| Mark::Arrow { x, y, heading };
        picture(match self {
            Self::Automatic => vec![page(0.2, 0.2, 0.6, 0.6), label(0.5, 0.5, "Auto")],
            // The page that comes next looks in from its side.
            Self::RightToLeft => vec![block(-0.55, 0.22, 0.68, 0.5, Tone::Quiet), page(0.2, 0.22, 0.68, 0.5), label(0.54, 0.47, "1"), arrow(0.5, 0.86, Heading::Left)],
            Self::LeftToRight => vec![page(0.12, 0.22, 0.68, 0.5), block(0.87, 0.22, 0.68, 0.5, Tone::Quiet), label(0.46, 0.47, "1"), arrow(0.5, 0.86, Heading::Right)],
            Self::Vertical => vec![page(0.12, 0.1, 0.6, 0.5), block(0.12, 0.66, 0.6, 0.5, Tone::Quiet), label(0.42, 0.35, "1"), label(0.42, 0.82, "2"), arrow(0.86, 0.5, Heading::Down)],
            Self::Strip => vec![page(0.12, -0.1, 0.6, 1.2), label(0.42, 0.2, "1"), label(0.42, 0.5, "2"), label(0.42, 0.8, "3"), arrow(0.86, 0.5, Heading::Down)],
            Self::StripWithGaps => vec![
                page(0.12, -0.1, 0.6, 0.42), page(0.12, 0.36, 0.6, 0.28), page(0.12, 0.68, 0.6, 0.42),
                label(0.42, 0.16, "1"), label(0.42, 0.5, "2"), label(0.42, 0.84, "3"), arrow(0.86, 0.5, Heading::Down),
            ],
        })
    }
}

impl Pictured for PageFit {
    fn picture(self) -> Picture {
        picture(match self {
            Self::Screen => vec![page(0.06, 0.18, 0.88, 0.64), label(0.5, 0.5, "1")],
            Self::Width => vec![page(0.0, 0.1, 1.0, 1.2), label(0.5, 0.5, "1"), Mark::Arrow { x: 0.5, y: 0.86, heading: Heading::Down }],
            Self::Height => vec![page(0.0, 0.0, 1.4, 1.0), label(0.5, 0.5, "1"), Mark::Arrow { x: 0.5, y: 0.86, heading: Heading::Right }],
            Self::Original => vec![page(0.24, 0.32, 0.52, 0.36), label(0.5, 0.5, "1:1")],
        })
    }
}

impl Pictured for WidePages {
    fn picture(self) -> Picture {
        picture(match self {
            Self::Whole => vec![page(0.03, 0.36, 0.465, 0.28), page(0.505, 0.36, 0.465, 0.28), label(0.265, 0.5, "1"), label(0.735, 0.5, "2")],
            Self::Zoom => vec![page(0.1, 0.0, 0.88, 1.0), page(1.0, 0.0, 0.9, 1.0), page(-0.8, 0.0, 0.88, 1.0), label(0.54, 0.5, "1"), Mark::Arrow { x: 0.54, y: 0.86, heading: Heading::Right }],
            Self::Split => vec![page(0.12, 0.1, 0.76, 0.52), block(0.12, 0.68, 0.76, 0.52, Tone::Quiet), label(0.5, 0.36, "1"), label(0.5, 0.84, "2")],
            Self::Rotate => vec![page(0.12, 0.05, 0.76, 0.44), page(0.12, 0.51, 0.76, 0.44), label(0.5, 0.27, "1"), label(0.5, 0.73, "2"), Mark::Arrow { x: 0.5, y: 0.5, heading: Heading::Down }],
        })
    }
}

impl Pictured for TwoPages {
    fn picture(self) -> Picture {
        let one = vec![page(0.06, 0.18, 0.88, 0.64), label(0.5, 0.5, "1")];
        let two = |y: f64, height: f64| vec![page(0.04, y, 0.455, height), page(0.505, y, 0.455, height), label(0.27, 0.5, "1"), label(0.73, 0.5, "2")];
        match self {
            Self::Never => picture(one),
            Self::Landscape => Picture { is_wide: true, ..picture(two(0.06, 0.88)) },
            Self::Always => picture(two(0.33, 0.34)),
        }
    }
}

impl Pictured for ReaderBackdrop {
    fn picture(self) -> Picture {
        let color = match self {
            Self::Black => "#000000",
            Self::Gray => "#2b2b2b",
            Self::White => "#ffffff",
            Self::System => "",
            Self::Page => "#5b4a7d",
        };
        let marks = vec![page(0.1, 0.2, 0.8, 0.58)];
        if self == Self::Page {
            let colors = [("background", color), ("card", "#8f7cb8")].map(|(n, c)| (n.to_owned(), c.to_owned())).into();
            return Picture { colors, ..picture(marks) };
        }
        let colors = [("background", color), ("card", "#8e8e93")].into_iter().filter(|_| !color.is_empty()).map(|(n, c)| (n.to_owned(), c.to_owned())).collect();
        Picture { colors, ..picture(marks) }
    }
}

impl Pictured for Corners {
    fn picture(self) -> Picture {
        let radius = match self {
            Self::Tracker | Self::Small => 0.05,
            Self::Square => 0.0,
            Self::Large => 0.14,
        };
        let mut marks: Vec<_> = [(0.08, 0.1), (0.54, 0.1), (0.08, 0.54), (0.54, 0.54)]
            .map(|(x, y)| Mark::Block { x, y, width: 0.38, height: 0.36, radius, tone: Tone::Page })
            .into();
        if self == Self::Tracker {
            marks.push(label(0.5, 0.5, "Auto"));
        }
        picture(marks)
    }
}

/// A heading, some series, a choice and a button.
pub(crate) fn style(s: &Style) -> Picture {
    let bar = |x: f64, y: f64, width: f64, tone| Mark::Block { x, y, width, height: 0.03, radius: 0.02, tone };
    let radius = if s.controls == ControlLook::Capsule { 0.08 } else { 0.02 };
    let corner = if s.controls == ControlLook::Capsule { 0.05 } else { 0.03 };
    let mut marks = vec![];
    if s.heading == HeadingLook::Strip {
        marks.push(Mark::Block { x: 0.0, y: 0.06, width: 1.0, height: 0.07, radius: 0.0, tone: Tone::Quiet });
    }
    marks.push(bar(0.08, 0.08, 0.36, Tone::Text));
    if s.more == MoreLook::Link {
        marks.push(bar(0.5, 0.08, 0.16, Tone::Accent));
    }
    // The choice.
    match s.selector {
        SelectorLook::Slider => marks.extend([(0.0, Tone::Accent), (0.24, Tone::Quiet)].map(|(x, tone)| Mark::Block { x: 0.08 + x, y: 0.15, width: 0.22, height: 0.06, radius, tone })),
        SelectorLook::Joined => marks.extend([(0.0, Tone::Accent), (0.23, Tone::Quiet)].map(|(x, tone)| Mark::Block { x: 0.08 + x, y: 0.15, width: 0.22, height: 0.06, radius: 0.0, tone })),
        SelectorLook::Underline => marks.extend([bar(0.08, 0.16, 0.2, Tone::Text), bar(0.34, 0.16, 0.2, Tone::Quiet), Mark::Block { x: 0.08, y: 0.2, width: 0.2, height: 0.012, radius: 0.0, tone: Tone::Accent }]),
        SelectorLook::Folder => marks.extend([
            Mark::Block { x: 0.08, y: 0.15, width: 0.84, height: 0.07, radius: 0.0, tone: Tone::Quiet },
            Mark::Block { x: 0.08, y: 0.15, width: 0.28, height: 0.07, radius: 0.0, tone: Tone::Page },
            bar(0.12, 0.17, 0.2, Tone::Text),
        ]),
    }
    let width = 0.4;
    for x in [0.08, 0.52] {
        if s.card == CardLook::Boxed {
            marks.push(Mark::Block { x: x - 0.02, y: 0.26, width: width + 0.04, height: 0.45, radius: corner, tone: Tone::Quiet });
        }
        marks.push(Mark::Block { x, y: 0.27, width, height: 0.35, radius: corner, tone: Tone::Page });
        marks.push(match s.card {
            CardLook::Below => bar(x, 0.65, 0.3, Tone::Text),
            CardLook::Boxed => bar(x + 0.03, 0.655, 0.28, Tone::Text),
            CardLook::OnCover => bar(x + 0.04, 0.56, 0.28, Tone::Text),
        });
        if s.shows_score {
            marks.push(Mark::Block { x: x + 0.24, y: 0.555, width: 0.13, height: 0.045, radius: 0.03, tone: Tone::Text });
        }
        if s.shows_facts {
            marks.push(Mark::Block { x: x + 0.03, y: 0.55, width: 0.3, height: 0.045, radius: 0.01, tone: Tone::Accent });
        }
    }
    marks.push(Mark::Block { x: 0.08, y: 0.8, width: 0.84, height: 0.1, radius, tone: Tone::Accent });
    picture(marks)
}

/// `count` covers next to each other. 0 is for as many as fit.
pub(crate) fn columns(count: u32) -> Picture {
    let across = if count == 0 { 3 } else { count.min(6) };
    let (gap, edge) = (0.05, 0.08);
    let width = (1.0 - 2.0 * edge - gap * f64::from(across - 1)) / f64::from(across);
    // The phone is higher than wide, and covers have two to three.
    let height = width * 1.5 * 0.6;
    let mut marks = vec![];
    let mut y = 0.07;
    while y < 1.0 {
        for column in 0..across {
            marks.push(Mark::Block { x: edge + f64::from(column) * (width + gap), y, width, height, radius: 0.03, tone: Tone::Page });
        }
        y += height + gap * 0.6;
    }
    if count == 0 {
        marks.push(label(0.5, 0.5, "Auto"));
    }
    picture(marks)
}

pub(crate) fn taps(zones: TapZones, swap: TapSwap, size: TapSize, mode: ReaderMode) -> Picture {
    // Where any of the shapes has an edge.
    let reach = size.reach();
    let mut down = [0.0, 0.2, reach, 1.0 - reach, 0.8, 1.0];
    down.sort_by(f64::total_cmp);
    let across = [0.0, reach, 1.0 - reach, 1.0];
    let mut marks = vec![];
    for x in across.windows(2) {
        for y in down.windows(2).filter(|y| y[1] > y[0]) {
            let tone = match zones.step(mode, swap, size, (x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0) {
                0 => continue,
                step if step > 0 => Tone::Forward,
                _ => Tone::Back,
            };
            marks.push(Mark::Block { x: x[0], y: y[0], width: x[1] - x[0], height: y[1] - y[0], radius: 0.0, tone });
        }
    }
    if zones == TapZones::Automatic {
        marks.push(label(0.5, 0.5, "Auto"));
    }
    picture(marks)
}

/// A page of the app in these colours.
pub(crate) fn theme(variant: Option<&ThemeVariant>) -> Picture {
    let text = |x: f64, y: f64, width: f64, tone| Mark::Block { x, y, width, height: 0.035, radius: 0.02, tone };
    let mut marks = vec![text(0.08, 0.1, 0.5, Tone::Text)];
    for x in [0.08, 0.38, 0.68] {
        marks.push(page(x, 0.2, 0.25, 0.24));
        marks.push(text(x, 0.47, 0.2, Tone::Quiet));
    }
    marks.push(text(0.08, 0.58, 0.36, Tone::Text));
    marks.push(text(0.08, 0.65, 0.7, Tone::Quiet));
    marks.push(Mark::Block { x: 0.08, y: 0.78, width: 0.84, height: 0.11, radius: 0.09, tone: Tone::Accent });
    Picture { colors: variant.map(|v| v.colors.clone()).unwrap_or_default(), ..picture(marks) }
}

/// For the screen where a theme is made, while it changes.
#[uniffi::export]
pub fn theme_picture(theme: ThemeVariant) -> Picture {
    self::theme(Some(&theme))
}
