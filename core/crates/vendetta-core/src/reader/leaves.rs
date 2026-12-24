//! Which pages fill the screen together.

use crate::model::ReadingDirection;
use crate::settings::options::*;
use crate::settings::reader::ReaderOptions;
use crate::sources::matching::words;

/// Pages below this are two in one picture.
const WIDE: f64 = 0.9;
/// Pages above this are pieces of a strip.
const TALL: f64 = 2.2;

/// What is known of a page.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageShape {
    /// Its height divided by its width, once that is known.
    pub shape: Option<f64>,
    /// The reader wants it to, although it would fit next to another.
    pub stands_alone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LeafPart {
    Whole,
    Left,
    Right,
    /// On its side, so that a wide page fills the screen.
    Rotated,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LeafPiece {
    /// Its place in the chapter, from 0.
    pub page: u32,
    pub part: LeafPart,
}

/// The pages of a chapter as they are turned: one, half of one, or two next to each other. All in reading order.
#[uniffi::export]
pub fn arrange_pages(pages: Vec<PageShape>, options: ReaderOptions, mode: ReaderMode, is_landscape: bool) -> Vec<Vec<LeafPiece>> {
    let whole = |page: usize| LeafPiece { page: page as u32, part: LeafPart::Whole };
    let in_pairs = mode != ReaderMode::Vertical && (options.spread == TwoPages::Always || options.spread == TwoPages::Landscape && is_landscape);
    let mut leaves = vec![];
    // One that could still get another next to it.
    let mut waiting: Option<usize> = None;
    for (i, page) in pages.iter().enumerate() {
        if page.shape.is_some_and(|s| s < WIDE) {
            leaves.extend(waiting.take().map(|w| vec![whole(w)]));
            if options.wide == WidePages::Split && !in_pairs {
                let from_right = (mode == ReaderMode::RightToLeft) != options.splits_backwards;
                let parts = if from_right { [LeafPart::Right, LeafPart::Left] } else { [LeafPart::Left, LeafPart::Right] };
                leaves.extend(parts.map(|part| vec![LeafPiece { page: i as u32, part }]));
            } else {
                let part = if options.wide == WidePages::Rotate && !is_landscape { LeafPart::Rotated } else { LeafPart::Whole };
                leaves.push(vec![LeafPiece { page: i as u32, part }]);
            }
        } else if !in_pairs || i == 0 && options.cover_alone || page.stands_alone {
            leaves.extend(waiting.take().map(|w| vec![whole(w)]));
            leaves.push(vec![whole(i)]);
        } else if let Some(first) = waiting.take() {
            leaves.push(vec![whole(first), whole(i)]);
        } else {
            waiting = Some(i);
        }
    }
    leaves.extend(waiting.map(|w| vec![whole(w)]));
    leaves
}

/// What "Automatic" comes down to. `tallest` is the height of a page divided by its width, for trackers that don't know the direction.
#[uniffi::export]
pub fn usual_mode(direction: Option<ReadingDirection>, tallest: Option<f64>) -> ReaderMode {
    match direction {
        Some(ReadingDirection::RightToLeft) => ReaderMode::RightToLeft,
        Some(ReadingDirection::LeftToRight) => ReaderMode::LeftToRight,
        Some(ReadingDirection::Vertical) => ReaderMode::Strip,
        None if tallest.is_some_and(|t| t > TALL) => ReaderMode::Strip,
        None => ReaderMode::RightToLeft,
    }
}

/// The direction that genres such as "Manhwa" give away, for sources, which never tell it themselves.
pub(crate) fn direction_of(genres: &[String]) -> Option<ReadingDirection> {
    let has = |names: &[&str]| genres.iter().any(|g| names.contains(&words(g).as_str()));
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

    #[test]
    fn pages_find_their_partners() {
        let shape = |c: char| PageShape { shape: Some(if c == 'w' { 0.7 } else { 1.4 }), stands_alone: c == 'a' };
        let show = |pages: &str, options: &ReaderOptions, mode, landscape| {
            let leaves = arrange_pages(pages.chars().map(shape).collect(), options.clone(), mode, landscape);
            leaves.iter().map(|l| l.iter().map(|p| format!("{}{}", p.page, match p.part { LeafPart::Whole => "", LeafPart::Left => "l", LeafPart::Right => "r", LeafPart::Rotated => "o" })).collect::<Vec<_>>().join("+")).collect::<Vec<_>>().join(" ")
        };
        let pairs = ReaderOptions { spread: TwoPages::Always, cover_alone: true, wide: WidePages::Split, splits_backwards: false, ..Default::default() };
        assert_eq!(show("ppppp", &pairs, ReaderMode::RightToLeft, false), "0 1+2 3+4");
        assert_eq!(show("ppwppap", &pairs, ReaderMode::RightToLeft, false), "0 1 2 3+4 5 6");
        assert_eq!(show("ppp", &pairs, ReaderMode::Vertical, true), "0 1 2");
        let single = ReaderOptions { spread: TwoPages::Landscape, ..pairs };
        assert_eq!(show("pwp", &single, ReaderMode::RightToLeft, false), "0 1r 1l 2");
        assert_eq!(show("pwp", &single, ReaderMode::LeftToRight, false), "0 1l 1r 2");
        assert_eq!(show("pwp", &ReaderOptions { splits_backwards: true, ..single.clone() }, ReaderMode::LeftToRight, false), "0 1r 1l 2");
        assert_eq!(show("pw", &ReaderOptions { wide: WidePages::Rotate, ..single }, ReaderMode::LeftToRight, false), "0 1o");
    }

    #[test]
    fn genres_tell_the_direction() {
        let of = |genres: &[&str]| direction_of(&genres.iter().map(|g| g.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["Action", "Manhwa"]), Some(ReadingDirection::Vertical));
        assert_eq!(of(&["Long-Strip"]), Some(ReadingDirection::Vertical));
        assert_eq!(of(&["Comic", "Drama"]), Some(ReadingDirection::LeftToRight));
        assert_eq!(of(&["Manga", "Drama"]), None);
    }
}
