//! Finds the chapter of a source that belongs to a chapter of the tracker. If the match isn't certain, there is no result, so that the
//! user can choose the chapter.

use serde::{Deserialize, Serialize};

use crate::library::organization::{GroupChoice, GroupRule};
use crate::series::chapters::{Chapter, normalize_number};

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
    /// Data that the provider needs to open the chapter.
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ChapterMatch {
    /// The match is certain.
    Found { index: u32 },
    /// The user has to choose. `nearest` is the index of the chapter with the closest number, if there is one.
    Unmatched { nearest: Option<u32> },
}

/// An earlier choice of the user: the number at the tracker and the number at the source.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterChoice {
    pub tracker_chapter: String,
    pub source_chapter: String,
}

/// `choices` are the user's earlier choices for this series and source, newest last. `rules` start with the most preferred group, and
/// `previous_group` is the group of the previously read chapter. A `chapter_offset` that the user has set replaces the one learned from the choices.
pub fn match_chapter(chapter: &Chapter, source: &[SourceChapter], choices: &[ChapterChoice], rules: &[GroupRule], previous_group: Option<&str>, chapter_offset: i32) -> ChapterMatch {
    if let Some(label) = chapter.source_number().filter(|_| chapter_offset != 0 && chapter.original_number.is_none()) {
        let at_source = Chapter { number: Some(label.to_owned()), title: None, ..chapter.clone() };
        return match_chapter(&at_source, source, &[], rules, previous_group, 0);
    }
    // The source still has the number that the user corrected.
    if let Some(label) = &chapter.original_number {
        let original = Chapter { number: Some(label.clone()), original_number: None, title: None, ..chapter.clone() };
        let result = match_chapter(&original, source, choices, rules, previous_group, chapter_offset);
        if chapter.number.is_none() || matches!(result, ChapterMatch::Found { .. }) {
            return result;
        }
    }
    let found = |index: usize| ChapterMatch::Found { index: index as u32 };
    let title_key = chapter.title.as_deref().map(comparison_key).filter(|t| !t.is_empty());
    let has_same_title = |s: &SourceChapter| title_key.as_ref().is_some_and(|t| comparison_key(&s.name) == *t);

    let Some(label) = &chapter.number else {
        // A chapter without a number, such as "Oneshot" or "Volume 3", only matches an equal volume or title.
        let is_same_volume = |s: &SourceChapter| s.number.is_none() && chapter.volume.is_some() && is_same_number(&s.volume, &chapter.volume);
        let mut matches = source.iter().enumerate().filter(|(_, s)| is_same_volume(s) || has_same_title(s));
        return match (matches.next(), matches.next()) {
            (Some((i, _)), None) => found(i),
            (first, _) => ChapterMatch::Unmatched { nearest: first.map(|(i, _)| i as u32) },
        };
    };

    let offset = if chapter_offset == 0 { learned_offset(choices) } else { -1000 * i64::from(chapter_offset) };
    let number = match (parse_thousandths(label), offset) {
        (Some(n), offset) if offset != 0 => format_thousandths(n + offset),
        _ => normalize_number(label),
    };
    let has_same_number = |s: &SourceChapter| s.number.as_deref().is_some_and(|n| normalize_number(n) == number);
    // The tracker only has a volume if the number alone isn't unique.
    let is_other_volume = |s: &SourceChapter| chapter.volume.is_some() && s.volume.is_some() && !is_same_number(&s.volume, &chapter.volume);
    let has_unknown_volume = |s: &SourceChapter| chapter.volume.is_some() && s.volume.is_none();
    let mut matches: Vec<_> = source.iter().enumerate().filter(|(_, s)| has_same_number(s) && !is_other_volume(s)).collect();
    let is_certain = !matches.iter().all(|(_, s)| has_unknown_volume(s)) || matches.len() == 1;
    if is_certain {
        matches.sort_by_key(|(_, s)| {
            let has_same_group = s.group.as_ref().is_some_and(|g| {
                chapter.uploads.iter().flat_map(|u| &u.groups).any(|group| comparison_key(&group.name) == comparison_key(g))
            });
            let rule = s.group.as_ref().and_then(|g| rules.iter().enumerate().find(|(_, r)| credits_group(g, &r.group)));
            // The rules start with the most preferred group.
            let group_rank = match rule {
                Some((rank, GroupRule { choice: GroupChoice::Prefer, .. })) => rank,
                Some((_, GroupRule { choice: GroupChoice::Show, .. })) | None => rules.len(),
                Some((_, GroupRule { choice: GroupChoice::Hide, .. })) => rules.len() + 1,
            };
            // The group of the previous chapter translates names the same way.
            let continues_group = previous_group.zip(s.group.as_deref()).is_some_and(|(previous, g)| shares_group(previous, g));
            (has_unknown_volume(s), group_rank, !continues_group, !has_same_group)
        });
        if let Some((i, _)) = matches.first() {
            return found(*i);
        }
    }

    // The source may have the title but no number.
    let mut with_same_title = source.iter().enumerate().filter(|(_, s)| s.number.is_none() && has_same_title(s));
    if let (Some((i, _)), None) = (with_same_title.next(), with_same_title.next()) {
        return found(i);
    }
    let nearest = parse_thousandths(&number).and_then(|target| {
        let distances = source.iter().enumerate().filter_map(|(i, s)| Some((i, (parse_thousandths(s.number.as_deref()?)? - target).abs())));
        distances.min_by_key(|(_, distance)| *distance).map(|(i, _)| i as u32)
    });
    ChapterMatch::Unmatched { nearest }
}

/// Whether a source's label, which can list several groups, contains the group.
fn credits_group(label: &str, group: &str) -> bool {
    let group = comparison_key(group);
    comparison_key(label) == group || label.split([',', '&', '/', '|', '+']).any(|part| comparison_key(part) == group)
}

/// Whether two labels have a group in common.
pub(crate) fn shares_group(a: &str, b: &str) -> bool {
    comparison_key(a) == comparison_key(b) || a.split([',', '&', '/', '|', '+']).any(|one| !comparison_key(one).is_empty() && credits_group(b, one))
}

/// All releases of the chapter at `index`, including itself. Empty if there is only one.
pub(crate) fn releases_of_chapter(chapters: &[SourceChapter], index: usize) -> Vec<SourceChapter> {
    let target = &chapters[index];
    let is_other_volume = |c: &SourceChapter| c.volume.is_some() && target.volume.is_some() && !is_same_number(&c.volume, &target.volume);
    let mut releases: Vec<SourceChapter> = vec![];
    for (i, chapter) in chapters.iter().enumerate() {
        // Some sources list a release twice.
        let is_same = target.number.is_some() && is_same_number(&chapter.number, &target.number) && !is_other_volume(chapter);
        if (i == index || is_same) && releases.iter().all(|c| c.id != chapter.id) {
            releases.push(chapter.clone());
        }
    }
    if releases.len() > 1 { releases } else { vec![] }
}

#[uniffi::export]
impl SourceChapter {
    /// Tells the releases of one chapter apart: the group, or the name if there is none.
    pub fn release_label(&self) -> String {
        self.group.clone().unwrap_or_else(|| self.name.clone())
    }
}

/// How far the source's numbers are ahead of the tracker's, in thousandths. It takes the last two choices with the same difference: a
/// single one can be an exception.
pub(crate) fn learned_offset(choices: &[ChapterChoice]) -> i64 {
    let mut shifts = choices.iter().rev().filter_map(|c| Some(parse_thousandths(&c.source_chapter)? - parse_thousandths(&c.tracker_chapter)?));
    match (shifts.next(), shifts.next()) {
        (Some(a), Some(b)) if a == b => a,
        _ => 0,
    }
}

/// A chapter number in thousandths. Integers avoid rounding errors when numbers are added and compared.
fn parse_thousandths(label: &str) -> Option<i64> {
    let n: f64 = normalize_number(label).parse().ok()?;
    (n.is_finite() && n < 1e9).then_some((n * 1000.0).round() as i64)
}
fn format_thousandths(n: i64) -> String {
    normalize_number(&format!("{}{}.{:03}", if n < 0 { "-" } else { "" }, n.abs() / 1000, n.abs() % 1000))
}

fn is_same_number(a: &Option<String>, b: &Option<String>) -> bool {
    a.as_deref().map(normalize_number) == b.as_deref().map(normalize_number)
}

/// Only the letters and digits of a text in lower case, to compare titles and names without regard to punctuation.
pub fn comparison_key(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::{ReleaseGroup, Upload};

    fn match_chapter(chapter: &Chapter, source: Vec<SourceChapter>, choices: Vec<ChapterChoice>) -> ChapterMatch {
        super::match_chapter(chapter, &source, &choices, &[], None, 0)
    }

    fn chapter(number: Option<&str>, volume: Option<&str>, title: Option<&str>, group: &str) -> Chapter {
        let text = |t: Option<&str>| t.map(str::to_owned);
        let upload = Upload {
            id: "u".into(), number: None, volume: None, title: None, groups: vec![ReleaseGroup { name: group.into(), page: None }],
            ..Default::default()
        };
        Chapter { id: "c".into(), number: text(number), volume: text(volume), title: text(title), name: String::new(), subtitle: None, released_at: None, uploads: vec![upload], ..Default::default() }
    }
    /// Chapters from "volume/number/name/group". Empty parts become `None`.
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
        ChapterMatch::Unmatched { nearest }
    }

    #[test]
    fn numbers_match_in_any_notation() {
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
    fn releases_are_of_one_chapter() {
        let of = |id: &str, number: Option<&str>, volume: Option<&str>| SourceChapter {
            id: id.into(), name: id.into(), number: number.map(Into::into), volume: volume.map(Into::into), group: None, released_at: None, detail: None,
        };
        let all = [of("a", Some("3"), Some("1")), of("b", Some("3.0"), None), of("c", Some("3"), Some("2")), of("b", Some("3"), None), of("d", None, None), of("e", None, None)];
        let ids = |index| releases_of_chapter(&all, index).into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(0), ["a", "b"], "volumes can start over");
        assert_eq!(ids(3), ["a", "b", "c"]);
        assert_eq!(ids(4), [""; 0], "chapters without a number have no other releases");
    }

    #[test]
    fn the_same_group_is_preferred() {
        let list = source(&["/5/x/Other Comics", "/5/x/some-scans"]);
        assert_eq!(match_chapter(&chapter(Some("5"), None, None, "Some Scans"), list, vec![]), found(1));
    }

    #[test]
    fn previous_group_is_preferred() {
        let list = source(&["/5/x/Fast", "/5/x/Some Scans & Other", "/5/x/Good"]);
        let five = chapter(Some("5"), None, None, "Fast");
        let after = |last, rules: &[GroupRule]| super::match_chapter(&five, &list, &[], rules, last, 0);
        assert_eq!(after(Some("some scans"), &[]), found(1), "one of a joint release");
        assert_eq!(after(Some("Another, Other"), &[]), found(1));
        assert_eq!(after(Some("Unknown"), &[]), found(0));
        let good = GroupRule { group: "Good".into(), choice: GroupChoice::Prefer, is_global: false };
        assert_eq!(after(Some("Other"), &[good]), found(2), "the user's rules come first");
    }

    #[test]
    fn group_rules_come_before_the_same_group() {
        let list = source(&["/5/x/Fast", "/5/x/Other", "/5/x/Good, Other"]);
        let rule = |group: &str, choice| GroupRule { group: group.into(), choice, is_global: false };
        let five = chapter(Some("5"), None, None, "Fast");
        let pick = |rules: &[GroupRule]| super::match_chapter(&five, &list, &[], rules, None, 0);
        assert_eq!(pick(&[rule("good", GroupChoice::Prefer)]), found(2));
        assert_eq!(pick(&[rule("Fast", GroupChoice::Hide)]), found(1));
        let [good, other] = ["Good", "Other"].map(|g| rule(g, GroupChoice::Prefer));
        assert_eq!((pick(&[good.clone(), other.clone()]), pick(&[other, good])), (found(2), found(1)), "their order counts");
        assert_eq!(pick(&[rule("Missing", GroupChoice::Prefer), rule("Good", GroupChoice::Prefer)]), found(2), "the second preferred group, as the first has no release");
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
    fn two_equal_choices_set_the_offset() {
        let choice = |tracker: &str, source: &str| ChapterChoice { tracker_chapter: tracker.into(), source_chapter: source.into() };
        let list = source(&["/11/x/", "/10/x/", "/9.5/x/"]);
        let ten = chapter(Some("10"), None, None, "");
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9")]), found(1));
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9"), choice("9", "10")]), found(0));
        assert_eq!(match_chapter(&ten, list.clone(), vec![choice("8", "9"), choice("9", "10"), choice("5", "5")]), found(1));
        assert_eq!(match_chapter(&ten, list, vec![choice("8.5", "8"), choice("9.3", "8.8")]), found(2));
    }
}
