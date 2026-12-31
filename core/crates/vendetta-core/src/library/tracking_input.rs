//! What the texts in the form for a series mean.

use crate::Tracking;
use crate::library::details::TrackingDetails;

/// The fields of the form that are typed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackingInput {
    pub chapter: String,
    pub volume: String,
    pub rereads: String,
    pub note: String,
}

/// How the user counts the chapters of a series.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ChapterCounting {
    /// The chapter that the user started with, or 0.
    pub first_chapter: u32,
    pub offset: i32,
}

/// The chapter or volume that was typed. `None` if the field is empty.
#[uniffi::export]
pub fn parse_chapter_input(text: &str) -> Option<String> {
    // Keyboards in many regions type a comma.
    Some(text.trim().replace(',', ".")).filter(|label| !label.is_empty())
}

/// The offset that was typed. 0 if it isn't a number.
fn parse_offset_input(text: &str) -> i32 {
    text.trim().parse().unwrap_or(0)
}

/// Explains the offset that was typed.
#[uniffi::export]
pub fn chapter_offset_input_text(offset: &str) -> String {
    crate::series::chapter_offset::chapter_offset_text(parse_offset_input(offset))
}

#[uniffi::export]
impl Tracking {
    /// The progress with what was typed. All other fields stay.
    pub fn with_input(&self, input: TrackingInput) -> Self {
        let chapter = parse_chapter_input(&input.chapter);
        // A note that wasn't touched stays as it is, with the empty lines that it may have.
        let note = if input.note == self.note.as_deref().unwrap_or_default() {
            self.note.clone()
        } else {
            Some(input.note.trim().to_owned()).filter(|note| !note.is_empty())
        };
        Self {
            volume: parse_chapter_input(&input.volume).filter(|_| chapter.is_some()),
            chapter,
            rereads: input.rereads.trim().parse().ok().filter(|count| *count > 0),
            note,
            ..self.clone()
        }
    }
}

#[uniffi::export]
impl TrackingDetails {
    /// The counting to save. `None` if what was typed changes nothing.
    pub fn changed_counting(&self, first_chapter: &str, offset: &str) -> Option<ChapterCounting> {
        let new = ChapterCounting { first_chapter: first_chapter.trim().parse().unwrap_or(0), offset: parse_offset_input(offset) };
        (new != ChapterCounting { first_chapter: self.first_chapter, offset: self.chapter_offset.unwrap_or(0) }).then_some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(chapter: &str, volume: &str, rereads: &str, note: &str) -> TrackingInput {
        TrackingInput { chapter: chapter.into(), volume: volume.into(), rereads: rereads.into(), note: note.into() }
    }

    #[test]
    fn typed_progress_replaces_only_its_fields() {
        let before = Tracking { chapter: Some("4".into()), volume: Some("1".into()), score: Some(8.0), rereads: Some(2), note: Some("good\n".into()), ..Default::default() };
        assert_eq!(before.with_input(input("4", "1", "2", "good\n")), before, "an untouched form changes nothing");
        let after = before.with_input(input(" 10,5 ", "2", "0", " better \n"));
        assert_eq!(after, Tracking { chapter: Some("10.5".into()), volume: Some("2".into()), rereads: None, note: Some("better".into()), ..before.clone() });
        let emptied = before.with_input(input(" ", "2", "many", " "));
        assert_eq!(emptied, Tracking { score: Some(8.0), ..Default::default() }, "a volume needs a chapter");
        assert_eq!(emptied.with_input(input("", "", "", "")).note, None);
    }

    #[test]
    fn the_counting_is_only_saved_when_it_changes() {
        let details = TrackingDetails { options: Default::default(), tracker_name: String::new(), lists: vec![], first_chapter: 5, chapter_offset: Some(-3), last_read_date: None };
        assert_eq!(details.changed_counting("5", " -3 "), None);
        assert_eq!(details.changed_counting("", "-3"), Some(ChapterCounting { first_chapter: 0, offset: -3 }));
        assert_eq!(details.changed_counting("5", "x"), Some(ChapterCounting { first_chapter: 5, offset: 0 }));
        assert_eq!(TrackingDetails { first_chapter: 0, chapter_offset: None, ..details }.changed_counting("", ""), None);
    }
}
