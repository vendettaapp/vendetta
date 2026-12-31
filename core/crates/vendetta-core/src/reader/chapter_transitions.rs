//! What is shown between two chapters.

use serde::{Deserialize, Serialize};

use crate::reader::notices::ReaderNotice;
use crate::settings::options::choices;
use crate::settings::reader::{ReaderOptions, from_former_switch};
use crate::sources::chapter_matching::shares_group;
use crate::{ReaderMode, t};

choices! {
    ChapterTransitionStyle { #[default] Card = t::chapter_breaks::CARD, Line = t::chapter_breaks::LINE, Off = t::chapter_breaks::OFF }
}

/// Reads the setting of old versions, where transitions could only be on (card) or off.
pub(crate) fn deserialize_transition_style<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<ChapterTransitionStyle, D::Error> {
    from_former_switch(from, |on| if on { ChapterTransitionStyle::Card } else { ChapterTransitionStyle::Off })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChapterTransition {
    /// Shows the finished and the next chapter with all actions for them.
    Card,
    /// Shows only the name of the next chapter.
    Line,
}

impl ReaderOptions {
    /// The transition to show, or none if the next chapter follows directly. `missing_count` is how many chapters are missing
    /// in between, `are_both_loaded` whether the pages of both are.
    pub(crate) fn chapter_transition(&self, mode: ReaderMode, missing_count: u32, are_both_loaded: bool) -> Option<ChapterTransition> {
        match self.chapter_transitions {
            // The user has to know about missing chapters, loading and errors.
            _ if missing_count > 0 || !are_both_loaded => Some(ChapterTransition::Card),
            ChapterTransitionStyle::Card => Some(ChapterTransition::Card),
            ChapterTransitionStyle::Line => mode.is_long_strip().then_some(ChapterTransition::Line),
            ChapterTransitionStyle::Off => None,
        }
    }
}

#[uniffi::export]
impl ReaderOptions {
    /// The notice at the start of a chapter if no transition is shown, with the groups of both chapters if they differ.
    pub fn chapter_start_notice(&self, mode: ReaderMode, chapter: String, previous_group: Option<String>, group: Option<String>) -> Option<ReaderNotice> {
        self.chapter_transition(mode, 0, true).is_none().then(|| ReaderNotice::ChapterStarted { chapter: chapter_start_text(chapter, previous_group, group) })
    }
}

/// The name of a chapter, with its group if that changed.
#[uniffi::export]
pub fn chapter_start_text(chapter: String, previous_group: Option<String>, group: Option<String>) -> String {
    match group.filter(|g| has_group_changed(previous_group, Some(g.clone()))) {
        Some(group) => format!("{chapter} · {group}"),
        None => chapter,
    }
}

/// Whether none of the groups of the last chapter have worked on this one. The text may also contain several groups.
#[uniffi::export]
pub fn has_group_changed(previous_group: Option<String>, group: Option<String>) -> bool {
    previous_group.zip(group).is_some_and(|(previous_group, group)| !shares_group(&previous_group, &group))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::layers::{OLD_READER_KEY, ReaderScope};
    use crate::tests::Fixture;

    #[test]
    fn cards_replace_other_styles_for_missing_or_loading_chapters() {
        let transition = |style, mode, missing, are_ready| ReaderOptions { chapter_transitions: style, ..Default::default() }.chapter_transition(mode, missing, are_ready);
        let (pages, long_strip) = (ReaderMode::LeftToRight, ReaderMode::LongStrip);
        assert_eq!([pages, long_strip].map(|m| transition(ChapterTransitionStyle::Card, m, 0, true)), [Some(ChapterTransition::Card); 2]);
        assert_eq!([pages, long_strip].map(|m| transition(ChapterTransitionStyle::Line, m, 0, true)), [None, Some(ChapterTransition::Line)]);
        assert_eq!([pages, long_strip].map(|m| transition(ChapterTransitionStyle::Off, m, 0, true)), [None; 2]);
        for style in [ChapterTransitionStyle::Line, ChapterTransitionStyle::Off] {
            assert_eq!([transition(style, long_strip, 1, true), transition(style, long_strip, 0, false)], [Some(ChapterTransition::Card); 2]);
        }
    }

    #[test]
    fn the_chapter_name_is_shown_without_a_transition() {
        let some = |s: &str| Some(s.to_owned());
        let notice = |style, mode| ReaderOptions { chapter_transitions: style, ..Default::default() }.chapter_start_notice(mode, "Chapter 2".into(), some("Some Scans"), some("Others"));
        assert_eq!(notice(ChapterTransitionStyle::Card, ReaderMode::LongStrip), None);
        assert_eq!(notice(ChapterTransitionStyle::Line, ReaderMode::LongStrip), None);
        assert_eq!(notice(ChapterTransitionStyle::Line, ReaderMode::Vertical), Some(ReaderNotice::ChapterStarted { chapter: "Chapter 2 · Others".into() }));
        assert_eq!(chapter_start_text("Chapter 2".into(), some("Some Scans"), some("Others & some scans")), "Chapter 2", "one of the groups is the same");
        assert_eq!([chapter_start_text("2".into(), None, some("Others")), chapter_start_text("2".into(), some("Others"), None)], ["2", "2"], "an unknown group is no change");
    }

    #[test]
    fn the_old_switch_for_transitions_is_still_read() {
        let fixture = Fixture::new();
        let core = fixture.open();
        for (old, new) in [("true", ChapterTransitionStyle::Card), ("false", ChapterTransitionStyle::Off), ("\"line\"", ChapterTransitionStyle::Line)] {
            core.store.set_setting(OLD_READER_KEY, Some(&format!(r#"{{ "all": {{ "showsTurns": {old} }} }}"#))).unwrap();
            core.migrate_settings().unwrap();
            assert_eq!(core.reader_options(ReaderScope::All).unwrap().chapter_transitions, new);
        }
    }
}
