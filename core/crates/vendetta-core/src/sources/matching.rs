//! Finds a tracker's chapter in a reading source. The tracker's list stays in charge; this only answers "which of the
//! source's chapters is that?", and admits when it isn't sure so that the reader can choose.

use serde::{Deserialize, Serialize};

use crate::library::shelf::{GroupChoice, GroupRule};
use crate::series::chapters::{Chapter, plain_number};

/// A chapter as a reading source lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SourceChapter {
    pub id: String,
    pub name: String,
    pub number: Option<String>,
    pub volume: Option<String>,
    pub group: Option<String>,
    /// Seconds since 1970.
    pub released_at: Option<i64>,
    /// What its provider wants back to open it.
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ChapterMatch {
    /// Open this one.
    Found { index: u32 },
    /// Let the reader choose. `nearest` is where to start looking, if anywhere is better than elsewhere.
    Unsure { nearest: Option<u32> },
}

/// A choice the reader made earlier: the tracker's number and the source's.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterChoice {
    pub tracker: String,
    pub source: String,
}

/// `choices` are the reader's earlier ones for this series and source, newest last.
pub fn match_chapter(chapter: &Chapter, source: &[SourceChapter], choices: &[ChapterChoice], rules: &[GroupRule]) -> ChapterMatch {
    let found = |index: usize| ChapterMatch::Found { index: index as u32 };
    let title = chapter.title.as_deref().map(words).filter(|t| !t.is_empty());
    let same_title = |s: &SourceChapter| title.as_ref().is_some_and(|t| words(&s.name) == *t);

    let Some(label) = &chapter.number else {
        // "Oneshot" or "Volume 3": only an equal name says the same.
        let volume = |s: &SourceChapter| s.number.is_none() && chapter.volume.is_some() && same(&s.volume, &chapter.volume);
        let mut matches = source.iter().enumerate().filter(|(_, s)| volume(s) || same_title(s));
        return match (matches.next(), matches.next()) {
            (Some((i, _)), None) => found(i),
            (first, _) => ChapterMatch::Unsure { nearest: first.map(|(i, _)| i as u32) },
        };
    };

    let shift = shift(choices);
    let wanted = match (value(label), shift) {
        (Some(n), shift) if shift != 0 => thousandths(n + shift),
        _ => plain_number(label),
    };
    let numbered = |s: &SourceChapter| s.number.as_deref().is_some_and(|n| plain_number(n) == wanted);
    // The tracker names a volume only when the number alone doesn't settle it.
    let other_volume = |s: &SourceChapter| chapter.volume.is_some() && s.volume.is_some() && !same(&s.volume, &chapter.volume);
    let unclear = |s: &SourceChapter| chapter.volume.is_some() && s.volume.is_none();
    let mut matches: Vec<_> = source.iter().enumerate().filter(|(_, s)| numbered(s) && !other_volume(s)).collect();
    let is_clear = !matches.iter().all(|(_, s)| unclear(s)) || matches.len() == 1;
    if is_clear {
        matches.sort_by_key(|(_, s)| {
            let same_group = s.group.as_ref().is_some_and(|g| {
                chapter.uploads.iter().flat_map(|u| &u.groups).any(|known| words(&known.name) == words(g))
            });
            let rule = s.group.as_ref().and_then(|g| rules.iter().find(|r| made_by(g, &r.group)).map(|r| r.choice));
            let taste = match rule {
                Some(GroupChoice::Prefer) => 0,
                Some(GroupChoice::Show) | None => 1,
                Some(GroupChoice::Hide) => 2,
            };
            (unclear(s), taste, !same_group)
        });
        if let Some((i, _)) = matches.first() {
            return found(*i);
        }
    }

    // A source without numbers can still have the title.
    let mut titled = source.iter().enumerate().filter(|(_, s)| s.number.is_none() && same_title(s));
    if let (Some((i, _)), None) = (titled.next(), titled.next()) {
        return found(i);
    }
    let nearest = value(&wanted).and_then(|wanted| {
        let distances = source.iter().enumerate().filter_map(|(i, s)| Some((i, (value(s.number.as_deref()?)? - wanted).abs())));
        distances.min_by_key(|(_, distance)| *distance).map(|(i, _)| i as u32)
    });
    ChapterMatch::Unsure { nearest }
}

/// Sources write several groups in one text.
fn made_by(label: &str, group: &str) -> bool {
    let group = words(group);
    words(label) == group || label.split([',', '&', '/', '|', '+']).any(|part| words(part) == group)
}

/// How far ahead the source counts, in thousandths. One odd pick proves nothing; two that agree do.
fn shift(choices: &[ChapterChoice]) -> i64 {
    let mut last = choices.iter().rev().filter_map(|c| Some(value(&c.source)? - value(&c.tracker)?));
    match (last.next(), last.next()) {
        (Some(a), Some(b)) if a == b => a,
        _ => 0,
    }
}

/// Whole thousandths, because 0.1 + 0.2 isn't 0.3 in floating point.
fn value(label: &str) -> Option<i64> {
    let n: f64 = plain_number(label).parse().ok()?;
    (n.is_finite() && n < 1e9).then_some((n * 1000.0).round() as i64)
}
fn thousandths(n: i64) -> String {
    plain_number(&format!("{}{}.{:03}", if n < 0 { "-" } else { "" }, n.abs() / 1000, n.abs() % 1000))
}

fn same(a: &Option<String>, b: &Option<String>) -> bool {
    a.as_deref().map(plain_number) == b.as_deref().map(plain_number)
}

/// Only letters and digits, so that punctuation doesn't matter.
pub fn words(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::{ReleaseGroup, Upload};

    fn match_chapter(chapter: &Chapter, source: Vec<SourceChapter>, choices: Vec<ChapterChoice>) -> ChapterMatch {
        super::match_chapter(chapter, &source, &choices, &[])
    }

    fn chapter(number: Option<&str>, volume: Option<&str>, title: Option<&str>, group: &str) -> Chapter {
        let text = |t: Option<&str>| t.map(str::to_owned);
        let upload = Upload {
            id: "u".into(), number: None, volume: None, title: None, groups: vec![ReleaseGroup { name: group.into(), page: None }],
            official: false, released_at: None, url: None, stats: vec![],
        };
        Chapter { id: "c".into(), number: text(number), volume: text(volume), title: text(title), name: String::new(), subtitle: None, released_at: None, uploads: vec![upload], language: String::new() }
    }
    /// Written as "volume/number/name/group"; empty parts are missing.
    fn source(list: &[&str]) -> Vec<SourceChapter> {
        let part = |s: &str| (!s.is_empty()).then(|| s.to_owned());
        list.iter()
            .map(|s| {
                let p: Vec<_> = s.split('/').collect();
                SourceChapter { id: (*s).into(), volume: part(p[0]), number: part(p[1]), name: p[2].into(), group: part(p[3]), released_at: None, detail: None }
            })
            .collect()
    }
    fn found(index: u32) -> ChapterMatch {
        ChapterMatch::Found { index }
    }
    fn unsure(nearest: Option<u32>) -> ChapterMatch {
        ChapterMatch::Unsure { nearest }
    }

    #[test]
    fn numbers_match_however_they_are_written() {
        let list = source(&["/12.0/Chapter 12/", "/11.50/x/", "2/011/x/"]);
        assert_eq!(match_chapter(&chapter(Some("12"), None, None, ""), list.clone(), vec![]), found(0));
        assert_eq!(match_chapter(&chapter(Some("11.5"), None, None, ""), list.clone(), vec![]), found(1));
        assert_eq!(match_chapter(&chapter(Some("11"), None, None, ""), list, vec![]), found(2));
    }

    #[test]
    fn a_missing_chapter_starts_at_the_nearest() {
        let list = source(&["/14/x/", "/11/x/", "/3/x/"]);
        assert_eq!(match_chapter(&chapter(Some("12"), None, None, ""), list, vec![]), unsure(Some(1)));
        assert_eq!(match_chapter(&chapter(Some("12"), None, None, ""), vec![], vec![]), unsure(None));
    }

    #[test]
    fn the_same_group_is_preferred() {
        let list = source(&["/5/x/Other Comics", "/5/x/some-scans"]);
        assert_eq!(match_chapter(&chapter(Some("5"), None, None, "Some Scans"), list, vec![]), found(1));
    }

    #[test]
    fn group_rules_come_before_the_same_group() {
        let list = source(&["/5/x/Fast", "/5/x/Other", "/5/x/Good, Other"]);
        let rule = |group: &str, choice| GroupRule { group: group.into(), choice, everywhere: false };
        let five = chapter(Some("5"), None, None, "Fast");
        let pick = |rules: &[GroupRule]| super::match_chapter(&five, &list, &[], rules);
        assert_eq!(pick(&[rule("good", GroupChoice::Prefer)]), found(2));
        assert_eq!(pick(&[rule("Fast", GroupChoice::Hide)]), found(1));
    }

    #[test]
    fn volumes_decide_when_numbers_restart() {
        let list = source(&["2/1/x/", "1/1/x/"]);
        assert_eq!(match_chapter(&chapter(Some("1"), Some("1"), None, ""), list, vec![]), found(1));
        let list = source(&["/1/x/", "/1/y/"]);
        assert_eq!(match_chapter(&chapter(Some("1"), Some("3"), None, ""), list, vec![]), unsure(Some(0)));
    }

    #[test]
    fn titles_help_when_there_is_no_number() {
        let list = source(&["//Side Story: Rain!/", "//Afterword/"]);
        assert_eq!(match_chapter(&chapter(None, None, Some("Side story - rain"), ""), list.clone(), vec![]), found(0));
        assert_eq!(match_chapter(&chapter(Some("7"), None, Some("Afterword"), ""), list.clone(), vec![]), found(1));
        assert_eq!(match_chapter(&chapter(None, None, Some("Epilogue"), ""), list, vec![]), unsure(None));
    }

    #[test]
    fn two_equal_choices_teach_a_shift() {
        let choice = |tracker: &str, source: &str| ChapterChoice { tracker: tracker.into(), source: source.into() };
        let list = source(&["/11/x/", "/10/x/", "/9.5/x/"]);
        let ten = chapter(Some("10"), None, None, "");
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9")]), found(1));
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9"), choice("9", "10")]), found(0));
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9"), choice("9", "10"), choice("5", "5")]), found(1));
        assert_eq!(match_chapter(&ten, list, vec![choice("8.5", "8"), choice("9.3", "8.8")]), found(2));
    }
}
