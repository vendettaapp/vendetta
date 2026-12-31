//! Changing the progress by whole chapters, for users who also read on paper or elsewhere.

use crate::library::text_search::parse_number;
use crate::library::volumes::counts_on;
use crate::series::chapter_numbers::is_date_number;
use crate::t;
use crate::{LibraryEntry, Tracking, TrackingStatus};

/// The menu item that marks the next chapter as read.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NextChapterStep {
    pub label: String,
    pub tracking: Tracking,
}

/// Moves the chapter of a text field by whole chapters. The result is empty below the first chapter, and labels that aren't numbers don't change.
#[uniffi::export]
pub fn step_chapter(chapter: &str, by: i32) -> String {
    let chapter = chapter.trim().replace(',', ".");
    let Some(current) = parse_number(Some(if chapter.is_empty() { "0" } else { &chapter })) else { return chapter };
    // From 10.5, the next chapter is 11 and the previous one is 10.
    let next = if by < 0 { current.ceil() } else { current.floor() } + f64::from(by);
    if next < 1.0 { String::new() } else { format!("{next:.0}") }
}

impl LibraryEntry {
    /// Whether the user is rereading the series, also on a tracker that has no such status.
    pub(crate) fn is_rereading(&self) -> bool {
        self.previous_tracking.is_some() || self.tracking.status == TrackingStatus::Rereading
    }
    /// The ids of the series on all trackers that have it.
    pub(crate) fn all_ids(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.item.id).chain(&self.other_ids)
    }
}

#[uniffi::export]
impl LibraryEntry {
    /// The step to the chapter after the last read one, or `None` if there is no further chapter.
    pub fn next_chapter_step(&self) -> Option<NextChapterStep> {
        let current = &self.tracking;
        // After a date, nobody knows the next one.
        let has_dates = self.last_read_date.is_some() || is_date_number(current.chapter.as_deref()) || is_date_number(self.item.chapter.as_deref());
        if matches!(current.status, TrackingStatus::Completed | TrackingStatus::Dropped) || has_dates {
            return None;
        }
        let status = if current.status == TrackingStatus::Rereading { current.status } else { TrackingStatus::Reading };
        if let Some(volumes) = &self.volumes {
            // A tracker whose numbers count on would go back to a lower one.
            let next = volumes.next_chapter().filter(|_| !counts_on(&volumes.released, current))?;
            let tracking = Tracking { status, chapter: Some(next.chapter.to_string()), volume: Some(next.volume.to_string()), ..current.clone() };
            return Some(NextChapterStep { label: t::library::volume_chapter_was_read(next.chapter, next.volume), tracking });
        }
        // The next chapter could be the first one of the next volume.
        if current.volume.is_some() {
            return None;
        }
        let read = current.chapter.as_deref().unwrap_or_default();
        let next = step_chapter(read, 1);
        let next = match parse_number(self.item.chapter.as_deref()) {
            Some(latest) if latest <= parse_number(Some(read)).unwrap_or(0.0) => return None,
            // The latest chapter can be a fraction, such as 12.5 after 12.
            Some(latest) if parse_number(Some(&next)).is_some_and(|n| n > latest) => self.item.chapter.clone()?,
            _ => next,
        };
        Some(NextChapterStep { label: t::library::chapter_was_read(&next), tracking: Tracking { status, chapter: Some(next), ..current.clone() } }).filter(|n| n.tracking.chapter != current.chapter)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use super::*;

    #[test]
    fn steps_are_whole_numbers() {
        for (from, by, expected) in [("", 1, "1"), ("12", 1, "13"), ("10.5", 1, "11"), ("10,5", -1, "10"), ("1", -1, ""), ("3", -5, ""), ("7", 10, "17"), ("Extra", 1, "Extra")] {
            assert_eq!(step_chapter(from, by), expected, "{from} {by}");
        }
    }

    #[test]
    fn next_step_stops_at_latest_chapter() {
        let next = |status: &str, read: Option<&str>, latest: Option<&str>| {
            let entry: LibraryEntry = serde_json::from_value(json!({ "item": { "id": "a", "title": "A", "chapter": latest }, "tracking": { "status": status, "chapter": read, "score": 8.0 } })).unwrap();
            entry.next_chapter_step().map(|n| (n.label, n.tracking))
        };
        let (label, tracking) = next("planned", Some("12"), Some("20")).unwrap();
        assert_eq!((label.as_str(), tracking.status, tracking.chapter.as_deref(), tracking.score), ("Mark Chapter 13 as Read", TrackingStatus::Reading, Some("13"), Some(8.0)));
        assert_eq!(next("reading", Some("12"), Some("12.5")).unwrap().1.chapter.as_deref(), Some("12.5"));
        assert_eq!(next("reading", None, None).unwrap().1.chapter.as_deref(), Some("1"));
        assert_eq!([next("reading", Some("20"), Some("20")), next("completed", Some("3"), Some("9")), next("reading", Some("Extra"), None)], [None, None, None]);
        assert_eq!([next("reading", Some("20240131"), None), next("reading", None, Some("20240131"))], [None, None], "nobody knows the next date");
    }
}
