//! Chapters that a source lists but only opens for money or later. Most sources only say so with a lock in the name.

use std::collections::{HashMap, HashSet};

use crate::series::chapters::{Chapter, normalize_number};
use crate::sources::chapter_lists::SourceChapters;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::{FailedSource, SourceFault, SourceLink};
use crate::{CoreError, describe_error};

pub(crate) const LOCK_SIGNS: [char; 3] = ['🔒', '🔐', '🔏'];

impl SourceChapter {
    pub(crate) fn is_locked(&self) -> bool {
        self.name.contains(LOCK_SIGNS)
    }
}

/// Marks the chapters that are locked at every source that has them. The ones in `readable` are on this device.
pub(crate) fn mark_locked_chapters(chapters: &mut [Chapter], lists: &[SourceChapters], readable: &HashSet<String>) {
    let all = || lists.iter().flat_map(|(_, list)| list);
    if !all().any(SourceChapter::is_locked) {
        return;
    }
    let mut by_number: HashMap<String, Vec<&SourceChapter>> = HashMap::new();
    for chapter in all() {
        if let Some(number) = &chapter.number {
            by_number.entry(normalize_number(number)).or_default().push(chapter);
        }
    }
    for chapter in chapters.iter_mut().filter(|c| !readable.contains(&c.id)) {
        let Some(number) = chapter.original_number.as_ref().or(chapter.number.as_ref()) else { continue };
        let is_other_volume = |s: &SourceChapter| matches!((&chapter.volume, &s.volume), (Some(a), Some(b)) if normalize_number(a) != normalize_number(b));
        let mut releases = by_number.get(&normalize_number(number)).into_iter().flatten().filter(|s| !is_other_volume(s)).peekable();
        chapter.is_locked = releases.peek().is_some() && releases.all(|s| s.is_locked());
    }
}

/// Whether the lock is why the chapter didn't open. Someone who paid for it can still read it, so it is tried first.
pub(crate) fn is_caused_by_lock(error: &CoreError, chapter: &SourceChapter) -> bool {
    chapter.is_locked() && (matches!(error, CoreError::Source { fault: SourceFault::Forbidden, .. }) || describe_error(error.clone()).is_item_specific)
}

/// `site` is the website of the chapter, where one can sign in or buy it.
pub(crate) fn locked_error(link: &SourceLink, site: Option<String>) -> CoreError {
    let failed_source = FailedSource { backend: link.backend, id: link.source.clone(), name: link.source_name.clone(), site };
    CoreError::Source { fault: SourceFault::Locked, failed_source: Some(failed_source), reason: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::group_uploads;
    use serde_json::json;

    fn list(source: &str, names: &[(&str, &str)]) -> SourceChapters {
        let link = serde_json::from_value(json!({ "source": source, "source_name": source, "manga": "m", "title": "A", "place": "device" })).unwrap();
        (link, names.iter().map(|(number, name)| serde_json::from_value(json!({ "id": format!("{source}{number}"), "name": name, "number": number })).unwrap()).collect())
    }

    #[test]
    fn chapters_locked_everywhere_are_marked() {
        let mut chapters = group_uploads(serde_json::from_value(json!({ "uploads": (["5", "4", "3", "2"].map(|n| json!({ "id": n, "number": n }))) })).unwrap());
        let first = list("a", &[("5", "🔒 Chapter 5"), ("4", "Chapter 4 🔒"), ("3", "Chapter 3 🔐"), ("2", "Chapter 2")]);
        let mut locked = |lists: &[SourceChapters], readable: &[&str]| {
            mark_locked_chapters(&mut chapters, lists, &readable.iter().map(|id| (*id).to_owned()).collect());
            let ids: Vec<_> = chapters.iter().filter(|c| c.is_locked).map(|c| c.id.clone()).collect();
            chapters.iter_mut().for_each(|c| c.is_locked = false);
            ids.join(" ")
        };
        assert_eq!(locked(std::slice::from_ref(&first), &[]), "c5 c4 c3");
        assert_eq!(locked(std::slice::from_ref(&first), &["c4"]), "c5 c3", "a downloaded chapter opens");
        assert_eq!(locked(&[first, list("b", &[("4.0", "Chapter 4")])], &[]), "c5 c3", "another source has it for free");
        assert_eq!(locked(&[list("b", &[("5", "The Lock")])], &[]), "");
    }

    #[test]
    fn only_a_refusal_is_explained_by_the_lock() {
        let (link, chapters) = list("a", &[("5", "🔒 Chapter 5"), ("4", "Chapter 4")]);
        for refused in [CoreError::Http { status: 403 }, CoreError::source_fault(SourceFault::Forbidden), CoreError::source_fault(SourceFault::NotFound)] {
            assert_eq!([&chapters[0], &chapters[1]].map(|c| is_caused_by_lock(&refused, c)), [true, false], "{refused:?}");
        }
        assert!(!is_caused_by_lock(&CoreError::Network { reason: "No network".into(), is_offline: true }, &chapters[0]));
        let details = describe_error(locked_error(&link, Some("https://site.example/5".into())));
        assert_eq!((details.title.as_str(), details.suggested_action.unwrap().label.as_str()), ("Locked at a", "Open Website"));
    }
}
