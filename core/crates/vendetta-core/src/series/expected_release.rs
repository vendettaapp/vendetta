//! Estimates when the next chapter will be released, and finds chapters in a long list.

use crate::dates::{date_from_days, parse_day};
use crate::library::text_search::{parse_number, normalize_text};
use crate::model::Publication;
use crate::series::chapters::Chapter;
use crate::series::form::SeriesAnswer;
use crate::store::now;
use crate::t;
use crate::texts::Text;
use crate::Vendetta;

const WEEKDAYS: [Text; 7] = [t::dates::THURSDAY, t::dates::FRIDAY, t::dates::SATURDAY, t::dates::SUNDAY, t::dates::MONDAY, t::dates::TUESDAY, t::dates::WEDNESDAY];
const MONTHS: [Text; 12] = [t::dates::JANUARY, t::dates::FEBRUARY, t::dates::MARCH, t::dates::APRIL, t::dates::MAY, t::dates::JUNE, t::dates::JULY, t::dates::AUGUST, t::dates::SEPTEMBER, t::dates::OCTOBER, t::dates::NOVEMBER, t::dates::DECEMBER];
/// The number of recent releases that the estimate is based on.
const RECENT_RELEASES: usize = 9;

/// The usual number of days between releases. `days` are different and sorted newest first. `None` if the releases are irregular.
pub(crate) fn release_interval(days: &[i64]) -> Option<i64> {
    let gaps: Vec<i64> = days.iter().take(RECENT_RELEASES).zip(days.iter().take(RECENT_RELEASES).skip(1)).map(|(a, b)| a - b).collect();
    if gaps.len() < 3 {
        return None;
    }
    let mut sorted = gaps.clone();
    sorted.sort_unstable();
    let interval = sorted[sorted.len() / 2];
    let is_regular = |gap: &&i64| (**gap - interval).abs() <= 1 + interval / 5;
    (interval <= 45 && gaps.iter().filter(is_regular).count() * 3 >= gaps.len() * 2).then_some(interval)
}

/// `chapters` are sorted newest first. `None` if the releases are irregular or have stopped.
fn estimate_release(chapters: &[Chapter], today: i64) -> Option<String> {
    let mut days: Vec<i64> = chapters.iter().filter(|c| c.number.is_some()).take(RECENT_RELEASES).filter_map(|c| parse_day(c.released_at.as_deref()?)).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    // Several chapters on one day count as one release.
    days.dedup();
    let interval = release_interval(&days)?;
    let next_day = days[0] + interval;
    Some(match next_day - today {
        // The series is probably on a break.
        overdue if overdue < -interval.max(3) => return None,
        ..=0 => t::dates::NEXT_CHAPTER_EXPECTED_ANY_DAY_NOW.get().to_owned(),
        1 => t::dates::NEXT_CHAPTER_EXPECTED_AROUND_TOMORROW.get().to_owned(),
        2..=6 => t::dates::expected_on_weekday(WEEKDAYS[next_day.rem_euclid(7) as usize]),
        _ => {
            let (_, month, day) = date_from_days(next_day);
            // Some languages use an ordinal only for the first day of a month.
            let day = match (day, crate::texts::current_language().as_str()) {
                (1, "fr") => "1er".to_owned(),
                (1, "it" | "pt-BR") => "1º".to_owned(),
                _ => day.to_string(),
            };
            t::dates::expected_on_date(day, MONTHS[month as usize - 1])
        }
    })
}

#[uniffi::export]
impl Vendetta {
    /// The text that says when the next chapter is expected. `chapters` are sorted newest first.
    pub fn expected_release_text(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Option<String> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let status = self.cached::<SeriesAnswer>(&tracker, "series", (series,)).and_then(|(page, _)| page.status());
        // A completed series would otherwise be expected to continue for one more interval.
        if matches!(status, Some(Publication::Completed | Publication::Cancelled | Publication::Hiatus)) {
            return None;
        }
        estimate_release(&chapters, now().div_euclid(86400))
    }
}

/// Where "Go to Chapter" leads.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FoundChapter {
    pub id: Option<String>,
    /// Says that nothing matches, or which chapter is meant instead.
    pub note: Option<String>,
}

/// Finds the chapter for a number or a part of a title that the user typed. `chapters` are sorted newest first.
#[uniffi::export]
pub fn find_chapter(chapters: Vec<Chapter>, text: String) -> FoundChapter {
    let query = normalize_text(text.trim());
    if query.is_empty() {
        return FoundChapter::default();
    }
    let Some(chapter) = nearest_match(&chapters, &query) else {
        return FoundChapter { id: None, note: Some(t::chapter_options::NO_CHAPTER_FOUND.get().into()) };
    };
    let is_other = parse_number(Some(&query)).is_some_and(|wanted| parse_number(chapter.number.as_deref()) != Some(wanted));
    FoundChapter { id: Some(chapter.id.clone()), note: is_other.then(|| t::chapter_options::nearest_chapter(&chapter.name, text.trim())) }
}
fn nearest_match<'a>(chapters: &'a [Chapter], query: &str) -> Option<&'a Chapter> {
    if let Some(wanted_number) = parse_number(Some(query)) {
        let numbered = || chapters.iter().filter_map(|chapter| Some((parse_number(chapter.number.as_deref())?, chapter)));
        // If there is no chapter with this number, use the one before it.
        let exact = numbered().find(|(n, _)| *n == wanted_number);
        return exact.or_else(|| numbered().filter(|(n, _)| *n < wanted_number).max_by(|a, b| a.0.total_cmp(&b.0))).or_else(|| numbered().last()).map(|(_, chapter)| chapter);
    }
    chapters.iter().find(|chapter| normalize_text(&chapter.name).contains(query) || chapter.title.as_deref().is_some_and(|t| normalize_text(t).contains(query)))
}

/// Finds the chapters that match a part of a number or a title, in list order, with an exact match of the number first. Titles that the user
/// hides as spoilers must already be removed from `chapters`.
#[uniffi::export]
pub fn search_chapters(chapters: Vec<Chapter>, text: String) -> Vec<String> {
    let query = normalize_text(text.trim());
    let query_number = parse_number(Some(&query));
    let is_exact = |c: &Chapter| query_number.is_some() && parse_number(c.number.as_deref()) == query_number;
    let matches_query = |c: &&Chapter| {
        let contains_query = |text: Option<&str>| text.is_some_and(|text| normalize_text(text).contains(&query));
        // A number is only compared with chapter numbers and not with volumes or titles that contain a year.
        if query_number.is_some() { contains_query(c.number.as_deref()) } else { contains_query(Some(&c.name)) || contains_query(c.subtitle.as_deref()) }
    };
    let mut results: Vec<&Chapter> = chapters.iter().filter(matches_query).collect();
    results.sort_by_key(|c| !is_exact(c));
    results.into_iter().map(|c| c.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use super::*;

    fn chapter(name: &str, released_at: &str) -> Chapter {
        Chapter { id: format!("c{name}"), number: Some(name.into()), volume: None, title: None, name: format!("Chapter {name}"), subtitle: None, released_at: Some(released_at.into()), ..Default::default() }
    }

    #[test]
    fn weekdays_are_in_the_right_order() {
        assert_eq!(WEEKDAYS[parse_day("2026-12-23").unwrap().rem_euclid(7) as usize].english(), "Wednesday");
    }

    #[test]
    fn only_regular_releases_get_an_estimate() {
        let weekly = [("6", "2026-12-20"), ("5.5", "2026-12-13"), ("5", "2026-12-13"), ("4", "2026-12-06"), ("3", "2026-11-28"), ("2", "2026-11-22")].map(|(n, d)| chapter(n, d));
        let text_on = |date: &str| estimate_release(&weekly, parse_day(date).unwrap());
        assert_eq!(text_on("2026-12-23").as_deref(), Some("Next chapter expected around Sunday"));
        assert_eq!(text_on("2026-12-26").as_deref(), Some("Next chapter expected around tomorrow"));
        assert_eq!(text_on("2026-12-29").as_deref(), Some("Next chapter expected any day now"));
        assert_eq!(text_on("2027-02-01"), None);
        assert_eq!(text_on("2026-12-20").as_deref(), Some("Next chapter expected around December 27"));
        let irregular = [("5", "2026-12-20"), ("4", "2026-12-18"), ("3", "2026-11-28"), ("2", "2026-07-01"), ("1", "2026-06-30")].map(|(n, d)| chapter(n, d));
        assert_eq!(estimate_release(&irregular, parse_day("2026-12-21").unwrap()), None);
    }

    #[test]
    fn a_series_that_has_ended_has_no_expected_release() {
        let core = crate::tests::Fixture::new().open();
        let today = now().div_euclid(86400);
        let format_day = |n: i64| {
            let (year, month, day) = date_from_days(n);
            format!("{year:04}-{month:02}-{day:02}")
        };
        let weekly: Vec<_> = (0..6).map(|n| chapter(&(9 - n).to_string(), &format_day(today - 1 - 7 * n))).collect();
        let text_for = |status: &str| {
            core.cache_response("test", "series", ("a",), &json!({ "id": "a", "title": "A", "status": status })).unwrap();
            core.expected_release_text("test".into(), "a".into(), weekly.clone())
        };
        assert!(text_for("releasing").is_some());
        assert_eq!([text_for("completed"), text_for("cancelled"), text_for("hiatus")], [None, None, None]);
    }

    #[test]
    fn chapters_are_found_by_number_and_title() {
        let mut chapters = vec![chapter("12", "x"), chapter("10.5", "x"), chapter("10", "x"), chapter("2", "x")];
        chapters[1].title = Some("The Café".into());
        let find = |text: &str| find_chapter(chapters.clone(), text.into());
        for (text, id, note) in [("10", "c10", None), ("11", "c10.5", Some("There is no chapter 11. The nearest is Chapter 10.5.")), ("99", "c12", Some("There is no chapter 99. The nearest is Chapter 12.")),
            ("1", "c2", Some("There is no chapter 1. The nearest is Chapter 2.")), ("cafe", "c10.5", None)] {
            assert_eq!(find(text), FoundChapter { id: Some(id.into()), note: note.map(Into::into) }, "{text}");
        }
        assert_eq!((find("nothing").id, find("nothing").note.as_deref()), (None, Some("No chapter has this number or title.")));
        assert_eq!(find(" "), FoundChapter::default());
        chapters[1].subtitle = chapters[1].title.clone();
        chapters.insert(0, chapter("112", "x"));
        let search = |text: &str| search_chapters(chapters.clone(), text.into()).join(" ");
        for (text, ids) in [("12", "c12 c112"), ("1", "c112 c12 c10.5 c10"), ("cafe", "c10.5"), ("10.5", "c10.5"), (" ", "c112 c12 c10.5 c10 c2"), ("nothing", "")] {
            assert_eq!(search(text), ids, "{text}");
        }
    }
}
