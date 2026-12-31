//! Which chapters are open in the reader, what is between them, and the way back after a jump.
//! The apps hold the open chapters with their pages, because their views observe them.

use crate::library::Tracking;
use crate::reader::chapter_transitions::ChapterTransition;
use crate::reader::session::{Navigation, PageLocation, ReadingPosition, ReadingSession, SessionChapter, visible_index};
use crate::series::chapters::Chapter;
use crate::settings::reader::ReaderOptions;
use crate::sources::SourceLink;
use crate::ReaderMode;

/// A chapter in the reader.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OpenChapter {
    pub id: String,
    /// Whether its pages are loaded.
    pub is_ready: bool,
}

/// The transition between two chapters. A side is `None` if no chapter is open there.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReaderTransition {
    pub before: Option<String>,
    pub after: Option<String>,
    pub shows: ChapterTransition,
}

#[uniffi::export]
impl ReaderTransition {
    /// The index of the same transition among `others`, after another chapter was opened.
    pub fn index_among(&self, others: Vec<ReaderTransition>) -> Option<u32> {
        others.iter().position(|other| self.is_same(other)).map(|i| i as u32)
    }
}

impl ReaderTransition {
    fn is_same(&self, other: &ReaderTransition) -> bool {
        self.before.is_some() && self.before == other.before || self.after.is_some() && self.after == other.after
    }
}

/// What the reader shows one after the other.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReaderPart {
    /// The pages of an open chapter, as an index among the open chapters.
    Pages { chapter: u32 },
    Transition { transition: ReaderTransition },
}

/// The position before a jump.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReturnPosition {
    pub chapter: Chapter,
    /// Among the visible pages, from 0.
    pub page: u32,
    /// Among all pages of the source, as it is stored.
    pub position: ReadingPosition,
}

#[uniffi::export]
impl ReturnPosition {
    /// Whether the way back would lead to the current page. It is hidden then.
    pub fn is_at(&self, chapter: String, page: u32) -> bool {
        self.chapter.id == chapter && self.page == page
    }
    /// The visible page of the open `chapter` to return to, from 0. If that page was hidden meanwhile, it is the next one.
    /// `None` if it is another chapter, or the same one with other pages, which has to be loaded again.
    pub fn page_in(&self, chapter: SessionChapter) -> Option<u32> {
        let is_same = chapter.id == self.chapter.id && [0, chapter.page_count].contains(&self.position.page_count) && !chapter.visible_pages.is_empty();
        is_same.then(|| visible_index(&chapter.visible_pages, self.position.page) as u32)
    }
}

#[uniffi::export]
impl ReadingSession {
    /// The parts of the reader for the open chapters, which are in reading order.
    pub fn parts(&self, open_chapters: Vec<OpenChapter>, options: ReaderOptions, mode: ReaderMode, tracking: Option<Tracking>) -> Vec<ReaderPart> {
        let state = self.state();
        let transition = |before: Option<&OpenChapter>, after: Option<&OpenChapter>, shows| ReaderPart::Transition {
            transition: ReaderTransition { before: before.map(|c| c.id.clone()), after: after.map(|c| c.id.clone()), shows },
        };
        let mut parts = vec![];
        let mut next_position = None;
        for (index, chapter) in open_chapters.iter().enumerate().filter(|(_, c)| c.is_ready) {
            let position = state.chapter_index_near(&chapter.id, next_position);
            if parts.is_empty() {
                let previous = index.checked_sub(1).map(|i| &open_chapters[i]);
                let has_previous = || position.and_then(|p| state.neighbor(p, false, options.skips_read, options.skips_filtered, tracking.as_ref())).is_some();
                if previous.is_some() || has_previous() {
                    parts.push(transition(previous, Some(chapter), ChapterTransition::Card));
                }
            }
            parts.push(ReaderPart::Pages { chapter: index as u32 });
            let next = open_chapters.get(index + 1);
            next_position = next.and_then(|next| state.chapter_index_near(&next.id, position));
            let shows = match next {
                Some(next) => options.chapter_transition(mode, state.missing_count(position, next_position), next.is_ready),
                None => Some(ChapterTransition::Card),
            };
            parts.extend(shows.map(|shows| transition(Some(chapter), next, shows)));
        }
        parts
    }
    /// The chapter to open behind or before `chapter`, as an index in the chapter list. `None` if there is none,
    /// or if `chapter` isn't at that end of the open chapters, so that a neighbor is open already.
    pub fn chapter_to_open(&self, open_chapters: Vec<String>, chapter: String, is_next: bool) -> Option<u32> {
        let state = self.state();
        let outermost = if is_next { open_chapters.last() } else { open_chapters.first() };
        let index = state.chapter_index(&chapter).filter(|_| outermost == Some(&chapter))?;
        let options = &state.conditions.options;
        state.neighbor(index, is_next, options.skips_read, options.skips_filtered, state.conditions.tracking.as_ref()).map(|i| i as u32)
    }
    /// Where the way back leads after the next jump. `last` is where it leads now, `current` the current position, or `None` while the chapter loads.
    /// Several jumps in a row lead back to where the first one began, unless the user went on reading in between.
    pub fn jump_start(&self, last: Option<ReturnPosition>, current: Option<ReturnPosition>) -> Option<ReturnPosition> {
        if self.state().navigation == Navigation::Reading { current.or(last) } else { last.or(current) }
    }
    /// The visible point of a page, from 0 to 1. `offset` is that of the current page. A page above it is visible at its end, one below at its start.
    pub fn visible_center(&self, location: PageLocation, offset: f64) -> f64 {
        let state = self.state();
        // Newer chapters have a lower index.
        let order = if location.chapter == state.current {
            (location.page as usize).cmp(&state.page)
        } else {
            state.chapter_index(&state.current).cmp(&state.chapter_index(&location.chapter))
        };
        match order {
            std::cmp::Ordering::Less => 1.0,
            std::cmp::Ordering::Equal => offset,
            std::cmp::Ordering::Greater => 0.0,
        }
    }
}

/// The sources in the order in which a chapter is loaded from them. `first` is the one that the user picked, or that the last chapter came from.
#[uniffi::export]
pub fn source_order(links: Vec<SourceLink>, first: Option<SourceLink>) -> Vec<SourceLink> {
    let others: Vec<_> = links.into_iter().filter(|link| first.as_ref() != Some(link)).collect();
    first.into_iter().chain(others).collect()
}

/// The name of a page that the user shares or saves. `page` counts from 0.
#[uniffi::export]
pub fn shared_page_name(series: &str, chapter: Option<String>, page: u32) -> String {
    match chapter {
        Some(chapter) => format!("{series} {chapter} {}", page + 1),
        None => format!("{series} {}", page + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::chapter_transitions::ChapterTransitionStyle;
    use crate::reader::session::SessionConditions;
    use crate::sources::SourceBackend;

    /// Chapters 1 to 4 and 7, with the last one first. The filter leaves out chapter 3.
    fn session() -> ReadingSession {
        let chapters = [7, 4, 3, 2, 1].map(chapter).to_vec();
        ReadingSession::new(chapters, vec![], vec![], vec!["c3".into()], None, false)
    }
    fn chapter(number: u32) -> Chapter {
        serde_json::from_value(serde_json::json!({ "id": format!("c{number}"), "number": number.to_string(), "name": format!("Chapter {number}"), "uploads": [] })).unwrap()
    }
    fn pages(id: &str, visible_pages: Vec<u32>, page_count: u32) -> SessionChapter {
        SessionChapter { id: id.into(), visible_pages, page_count, was_entered_from_end: false, rebuilder: None }
    }
    fn conditions(skips_filtered: bool) -> SessionConditions {
        SessionConditions { options: ReaderOptions { skips_filtered, ..Default::default() }, ..Default::default() }
    }
    /// The parts in short: `2` are the pages of chapter 2, `1|2` is a card between 1 and 2, `1-2` a line, and `|2` a card before the first open chapter.
    fn parts(open: &[(&str, bool)], style: ChapterTransitionStyle, skips_filtered: bool) -> String {
        let open_chapters = open.iter().map(|(id, is_ready)| OpenChapter { id: format!("c{id}"), is_ready: *is_ready }).collect();
        let options = ReaderOptions { chapter_transitions: style, skips_filtered, ..Default::default() };
        let number = |id: &Option<String>| id.as_deref().unwrap_or("c")[1..].to_owned();
        let parts = session().parts(open_chapters, options, ReaderMode::LongStrip, None).into_iter().map(|part| match part {
            ReaderPart::Pages { chapter } => open[chapter as usize].0.to_owned(),
            ReaderPart::Transition { transition: t } => format!("{}{}{}", number(&t.before), if t.shows == ChapterTransition::Card { "|" } else { "-" }, number(&t.after)),
        });
        parts.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn transitions_are_between_and_around_the_open_chapters() {
        use ChapterTransitionStyle::{Card, Line, Off};
        assert_eq!(parts(&[("2", false)], Card, false), "", "nothing is loaded yet");
        assert_eq!(parts(&[("2", true)], Card, false), "|2 2 2|");
        assert_eq!(parts(&[("1", true)], Card, false), "1 1|", "nothing comes before the first chapter");
        assert_eq!(parts(&[("1", true), ("2", true)], Card, false), "1 1|2 2 2|");
        assert_eq!(parts(&[("1", true), ("2", true)], Line, false), "1 1-2 2 2|", "the end is always a card");
        assert_eq!(parts(&[("1", true), ("2", true)], Off, false), "1 2 2|");
        assert_eq!(parts(&[("1", true), ("2", false)], Off, false), "1 1|2", "the next chapter is loading");
        assert_eq!(parts(&[("1", false), ("2", true)], Off, false), "1|2 2 2|", "the previous chapter is loading");
        assert_eq!(parts(&[("4", true), ("7", true)], Off, false), "|4 4 4|7 7 7|", "chapters are missing in between");
    }
    #[test]
    fn a_transition_stays_the_same_when_a_chapter_opens() {
        let transition = |before: &str, after: &str| ReaderTransition { before: Some(before.to_owned()).filter(|c| !c.is_empty()), after: Some(after.to_owned()).filter(|c| !c.is_empty()), shows: ChapterTransition::Card };
        let others = || vec![transition("", "c1"), transition("c1", "c2"), transition("c2", "")];
        let index = |before, after| transition(before, after).index_among(others());
        assert_eq!([index("", "c1"), index("c1", ""), index("", "c2"), index("c2", "c3")], [Some(0), Some(1), Some(1), Some(2)]);
        assert_eq!([index("c3", ""), index("", "c3")], [None, None], "an unknown side is no match");
    }
    #[test]
    fn chapters_open_only_at_the_ends() {
        let session = session();
        let open = |open: &[&str], chapter: &str, is_next| session.chapter_to_open(open.iter().map(|c| (*c).to_owned()).collect(), chapter.into(), is_next).map(|i| [7, 4, 3, 2, 1][i as usize]);
        session.set_conditions(conditions(false));
        assert_eq!((open(&["c2"], "c2", true), open(&["c2"], "c2", false)), (Some(3), Some(1)));
        assert_eq!((open(&["c2", "c3"], "c2", true), open(&["c1", "c2"], "c2", false)), (None, None), "the neighbor is open");
        assert_eq!((open(&["c7"], "c7", true), open(&["c1"], "c1", false)), (None, None), "the ends of the series");
        assert_eq!((open(&["c2"], "c9", true), open(&[], "c2", true)), (None, None), "a chapter that is no longer in the list");
        session.set_conditions(conditions(true));
        assert_eq!((open(&["c2"], "c2", true), open(&["c4"], "c4", false)), (Some(4), Some(2)), "without filtered chapters");
    }
    #[test]
    fn the_way_back_finds_the_page_after_others_were_hidden() {
        let back = ReturnPosition { chapter: chapter(2), page: 5, position: ReadingPosition { page: 5, page_count: 10, page_offset: 0.3 } };
        assert!(back.is_at("c2".into(), 5) && !back.is_at("c2".into(), 4) && !back.is_at("c1".into(), 5));
        let page_in = |visible_pages: &[u32], count| back.page_in(pages("c2", visible_pages.to_vec(), count));
        assert_eq!(page_in(&[0, 1, 2, 3, 4, 5, 6], 10), Some(5));
        assert_eq!(page_in(&[0, 3, 5, 6], 10), Some(2), "pages before it are hidden");
        assert_eq!(page_in(&[0, 3, 8, 9], 10), Some(2), "the page is hidden, so it is the next one");
        assert_eq!(page_in(&[0, 3], 10), Some(1), "nothing after it is left");
        assert_eq!((page_in(&[0, 1, 2], 12), page_in(&[], 10)), (None, None), "another version of the chapter");
        assert_eq!(back.page_in(pages("c1", vec![0, 1], 10)), None);
    }
    #[test]
    fn several_jumps_lead_back_to_the_first_one() {
        let session = session();
        let at = |page| Some(ReturnPosition { chapter: chapter(2), page, position: ReadingPosition { page, page_count: 10, page_offset: 0.0 } });
        let start = |last, current| session.jump_start(last, current).map(|p| p.page);
        let reach = |id: &str, page| session.page_reached(PageLocation { chapter: id.into(), page }, 0.0, None, 0.0).ends_way_back;
        session.start(pages("c1", (0..10).collect(), 10), None, 0.0);
        session.add_chapter(pages("c2", (0..10).collect(), 10));
        assert_eq!((start(None, at(1)), start(None, None)), (Some(1), None));
        session.start_skimming();
        assert!(!reach("c1", 7) && !reach("c2", 0) && !reach("c1", 7), "jumping over the end of a chapter isn't reading");
        assert_eq!(start(at(1), at(7)), Some(1));
        session.stop_skimming();
        assert!(!reach("c1", 8), "the way back stays within the chapter");
        assert_eq!(start(at(1), at(8)), Some(8), "the user went on reading there");
        assert_eq!(start(at(1), None), Some(1), "the next chapter is still loading");
        assert!(reach("c2", 0));
    }
    #[test]
    fn pages_beside_the_current_one_are_visible_at_the_near_end() {
        let session = session();
        session.start(pages("c2", (0..10).collect(), 10), Some(ReadingPosition { page: 4, page_count: 10, page_offset: 0.5 }), 0.0);
        let center = |chapter: &str, page| session.visible_center(PageLocation { chapter: chapter.into(), page }, 0.3);
        assert_eq!([center("c2", 3), center("c2", 4), center("c2", 5)], [1.0, 0.3, 0.0]);
        assert_eq!([center("c1", 9), center("c3", 0)], [1.0, 0.0], "in the chapters around it");
    }
    #[test]
    fn the_picked_source_comes_first() {
        let link = |id: &str| SourceLink { backend: SourceBackend::Device, source: "7".into(), source_name: "One".into(), manga: id.into(), title: "A".into(), cover: None, detail: None };
        let ids = |links: Vec<SourceLink>| links.into_iter().map(|l| l.manga).collect::<String>();
        let all = vec![link("a"), link("b"), link("c")];
        assert_eq!([ids(source_order(all.clone(), None)), ids(source_order(all.clone(), Some(link("c")))), ids(source_order(all, Some(link("d"))))], ["abc", "cab", "dabc"]);
    }

    #[test]
    fn a_shared_page_is_named_after_its_place() {
        assert_eq!(shared_page_name("Series", Some("Chapter 3".into()), 0), "Series Chapter 3 1");
        assert_eq!(shared_page_name("Series", None, 11), "Series 12");
    }
}
