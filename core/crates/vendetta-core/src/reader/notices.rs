//! Short notices in the reader. All of them are shown in the same place, one at a time.

use crate::library::library_prompts::LibraryPrompt;
use crate::reader::favorites::FavoritePage;
use crate::reader::hidden_pages::ImageHash;
use crate::reader::repeated_parts::RepeatedPart;
use crate::series::chapters::Chapter;
use crate::settings::layers::ReaderScope;
use crate::t;
use crate::{ReaderMode, SourceLink};

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReaderNotice {
    EraseHint,
    ContentHidden { hashes: Vec<ImageHash> },
    /// The pattern stays on the page on which it was marked, because it covers a drawing there.
    EraseSkipped { hash: ImageHash },
    /// The pages have the shape of a long strip, although the tracker suggests `alternative_mode`.
    LongStripDetected { alternative_mode: ReaderMode },
    /// The user picked another source for this chapter.
    SourceChanged { link: SourceLink },
    /// The source `wanted` that the user picked didn't open the chapter, so the pages are from `shown`.
    SourceNotChanged { wanted: SourceLink, shown: SourceLink },
    /// The next chapter began without a visible transition.
    ChapterStarted { chapter: String },
    FavoriteAdded { page: FavoritePage },
    /// A pinch changed the margins of long strips in `scope`.
    MarginsChanged { current: f64, previous: f64, scope: ReaderScope },
    FavoriteRemoved,
    /// Other chapters contain these parts of `chapter`, too. The text names it, as the next chapter may be open before this notice is shown.
    PartsRepeated { chapter: Chapter, parts: Vec<RepeatedPart> },
    /// The user hid the pages `page_indices` of a chapter with `page_count` pages.
    /// If the user was looking at one of them, it is `current_page`, and Undo returns to it.
    PagesSkipped { chapter: String, page_count: u32, page_indices: Vec<u32>, current_page: Option<u32> },
    /// The user chose a page as the cover. Without a `previous` one, the series had the tracker's cover.
    CoverChanged { previous: Option<String> },
    Copied,
    /// Asks at the end of `chapter` whether to change the library.
    Prompt { kind: LibraryPrompt, chapter: Chapter },
}

#[uniffi::export]
impl ReaderNotice {
    pub fn text(&self) -> String {
        match self {
            Self::EraseHint => t::reader::RUB_TO_ERASE.get(),
            Self::ContentHidden { .. } => t::reader::IS_HIDDEN_EVERYWHERE.get(),
            Self::EraseSkipped { .. } => t::reader::IT_STAYS_OVER_DRAWINGS.get(),
            Self::LongStripDetected { .. } => t::reader::READS_AS_STRIP.get(),
            Self::SourceChanged { link } => return t::reader::reads_from(&link.source_name),
            Self::SourceNotChanged { wanted, shown } => return t::reader::source_not_changed(&shown.source_name, &wanted.source_name),
            Self::ChapterStarted { chapter } => return chapter.clone(),
            Self::Prompt { kind, chapter } => return kind.text(chapter),
            Self::FavoriteAdded { .. } => t::reader::PAGE_KEPT.get(),
            Self::MarginsChanged { current: now, scope, .. } => {
                let text = t::reader::side_margins_now(format!("{:.0}%", now * 100.0));
                return match scope {
                    ReaderScope::All => text,
                    ReaderScope::Kind { kind } => format!("{text} · {}", kind.label()),
                    ReaderScope::Series { .. } => format!("{text} · {}", t::reader::THIS_SERIES.get()),
                };
            }
            Self::FavoriteRemoved => t::reader::PAGE_DROPPED.get(),
            Self::PartsRepeated { chapter, .. } => return t::reader::end_repeats(&chapter.name),
            Self::PagesSkipped { .. } => t::reader::HIDDEN_HERE.get(),
            Self::CoverChanged { .. } => t::reader::COVER_CHANGED.get(),
            Self::Copied => t::reader::COPIED.get(),
        }
        .to_owned()
    }
    /// The label of the button. A notice without one closes when it is tapped.
    pub fn action_label(&self) -> Option<String> {
        match self {
            Self::EraseHint | Self::SourceNotChanged { .. } | Self::ChapterStarted { .. } | Self::FavoriteRemoved | Self::Copied => None,
            Self::ContentHidden { .. } | Self::EraseSkipped { .. } | Self::LongStripDetected { .. } | Self::FavoriteAdded { .. } | Self::PagesSkipped { .. } | Self::MarginsChanged { .. }
            | Self::CoverChanged { .. } => Some(t::undo::UNDO.get().to_owned()),
            Self::PartsRepeated { .. } => Some(t::reader::HIDE_IT_EVERYWHERE.get().to_owned()),
            Self::SourceChanged { .. } => Some(t::reader::ALWAYS.get().to_owned()),
            Self::Prompt { .. } => Some(t::filters::YES.get().to_owned()),
        }
    }
    /// The label of the button to decline a question.
    pub fn decline_label(&self) -> Option<String> {
        matches!(self, Self::Prompt { .. }).then(|| t::filters::NO.get().to_owned())
    }
    pub fn symbol(&self) -> Option<String> {
        match self {
            Self::EraseHint => Some("eraser".to_owned()),
            Self::FavoriteAdded { .. } => Some("heart".to_owned()),
            Self::ContentHidden { .. } | Self::EraseSkipped { .. } | Self::LongStripDetected { .. } | Self::SourceChanged { .. } | Self::SourceNotChanged { .. } | Self::ChapterStarted { .. } | Self::FavoriteRemoved
            | Self::PagesSkipped { .. } | Self::PartsRepeated { .. } | Self::MarginsChanged { .. } | Self::CoverChanged { .. } | Self::Copied | Self::Prompt { .. } => None,
        }
    }
    /// How long the notice is shown.
    pub fn duration_seconds(&self) -> f64 {
        match self {
            // An unanswered question is asked again another time.
            Self::Prompt { .. } => 15.0,
            Self::EraseHint | Self::PartsRepeated { .. } => 8.0,
            Self::ContentHidden { .. } | Self::EraseSkipped { .. } | Self::LongStripDetected { .. } | Self::SourceChanged { .. } | Self::SourceNotChanged { .. } | Self::PagesSkipped { .. } | Self::CoverChanged { .. } => 6.0,
            Self::FavoriteAdded { .. } | Self::MarginsChanged { .. } => 4.0,
            Self::ChapterStarted { .. } | Self::FavoriteRemoved | Self::Copied => 2.5,
        }
    }
}

impl ReaderNotice {
    /// Whether the notice is a hint and not the result of an action.
    fn is_hint(&self) -> bool {
        match self {
            Self::EraseHint | Self::PartsRepeated { .. } => true,
            Self::ContentHidden { .. } | Self::EraseSkipped { .. } | Self::LongStripDetected { .. } | Self::SourceChanged { .. } | Self::SourceNotChanged { .. } | Self::ChapterStarted { .. } | Self::FavoriteAdded { .. } | Self::FavoriteRemoved
            | Self::PagesSkipped { .. } | Self::MarginsChanged { .. } | Self::CoverChanged { .. } | Self::Copied | Self::Prompt { .. } => false,
        }
    }
}

/// What to say once a chapter is open after the user picked the source `wanted`. The source `preferred` comes first for the series.
#[uniffi::export]
pub fn source_notice(wanted: SourceLink, shown: SourceLink, preferred: Option<SourceLink>) -> Option<ReaderNotice> {
    if wanted != shown { Some(ReaderNotice::SourceNotChanged { wanted, shown }) } else { Some(ReaderNotice::SourceChanged { link: wanted }).filter(|_| preferred != Some(shown)) }
}

/// Adds a notice to the queue. The first one is shown, and the next one after it closes. The result of an action is shown immediately and
/// replaces that of an earlier action, while hints wait at the end.
#[uniffi::export]
pub fn queue_notice(notices: Vec<ReaderNotice>, notice: ReaderNotice) -> Vec<ReaderNotice> {
    // The start of a chapter must not replace a notice with a button, such as Undo.
    if matches!(notice, ReaderNotice::ChapterStarted { .. }) && notices.first().is_some_and(|n| n.action_label().is_some()) {
        return notices;
    }
    let mut queue: Vec<_> = notices.into_iter().filter(|n| *n != notice && (n.is_hint() || notice.is_hint())).collect();
    queue.insert(if notice.is_hint() { queue.len() } else { 0 }, notice);
    queue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_about_repeated_parts_names_the_chapter() {
        let chapter = Chapter { name: "Chapter 2".into(), ..Chapter::default() };
        assert_eq!(ReaderNotice::PartsRepeated { chapter, parts: vec![] }.text(), "The end of Chapter 2 also appears in other chapters");
    }
    #[test]
    fn a_source_that_did_not_open_is_named() {
        let link = |name: &str| -> SourceLink { serde_json::from_value(serde_json::json!({ "source": name, "source_name": name, "manga": "m", "title": "A" })).unwrap() };
        let text = |wanted, shown, preferred| source_notice(link(wanted), link(shown), Some(link(preferred))).map(|notice| notice.text());
        assert_eq!(text("A", "B", "B").as_deref(), Some("A didn't open this chapter. These pages are from B."));
        assert_eq!((text("A", "A", "B").as_deref(), text("A", "A", "A")), (Some("Reading from A"), None));
    }
    #[test]
    fn hints_queue_behind_action_results() {
        let hidden = |aspect| ReaderNotice::ContentHidden { hashes: vec![ImageHash { bits: vec![1], aspect_ratio: aspect }] };
        let after = |notices: &[ReaderNotice]| notices.iter().fold(vec![], |queue, n| queue_notice(queue, n.clone()));
        assert_eq!(after(&[ReaderNotice::EraseHint, hidden(1.0)]), [hidden(1.0), ReaderNotice::EraseHint], "the result of an action is shown first");
        assert_eq!(after(&[hidden(1.0), ReaderNotice::EraseHint]), [hidden(1.0), ReaderNotice::EraseHint], "a hint waits");
        assert_eq!(after(&[hidden(1.0), hidden(2.0)]), [hidden(2.0)], "only the last action can be undone");
        assert_eq!(after(&[ReaderNotice::EraseHint, ReaderNotice::EraseHint]), [ReaderNotice::EraseHint]);
        let chapter_started = ReaderNotice::ChapterStarted { chapter: "Chapter 2".into() };
        assert_eq!(after(&[hidden(1.0), chapter_started.clone()]), [hidden(1.0)], "the notice with Undo stays");
        let prompt = ReaderNotice::Prompt { kind: LibraryPrompt::Add, chapter: Chapter::default() };
        let repeated = ReaderNotice::PartsRepeated { chapter: Chapter::default(), parts: vec![] };
        assert_eq!(after(&[prompt.clone(), repeated.clone()]), [prompt.clone(), repeated], "one question after the other");
        assert_eq!(after(&[prompt.clone(), chapter_started.clone()]), [prompt.clone()], "a question stays");
        assert!(prompt.action_label().is_some() && prompt.decline_label().is_some() && hidden(1.0).decline_label().is_none());
        assert_eq!(after(&[ReaderNotice::EraseHint, chapter_started.clone()]), [chapter_started, ReaderNotice::EraseHint]);
    }
}
