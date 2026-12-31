//! What the small tiles of the chapter grid say.

use crate::dates::{DateParts, date_from_days, date_text, days_from_date};
use crate::library::text_search::parse_number;
use crate::series::chapter_numbers::is_date_number;
use crate::series::chapters::Chapter;

/// A small tile shows this many characters.
const SMALL_TILE_LENGTH: usize = 6;
/// A wide tile shows this many letters.
const WIDE_TILE_WIDTH: usize = 13;

/// How many letters are as wide as the text. Chinese, Japanese and Korean characters take the room of two.
fn width(text: &str) -> usize {
    text.chars().map(|c| if c >= '\u{1100}' { 2 } else { 1 }).sum()
}

/// The year, month and day in a number such as 20240131 or 240131.
fn date_in(number: &str) -> Option<(i64, i64, i64)> {
    let whole = parse_number(Some(number)).filter(|n| is_date_number(Some(number)) && n.fract() == 0.0)? as i64;
    let (year, month, day) = (whole / 10_000, whole / 100 % 100, whole % 100);
    let year = if year < 100 { year + 2000 } else { year };
    // Some numbers this high are ids, or days that don't exist.
    let is_date = (1900..2100).contains(&year) && (1..=12).contains(&month) && date_from_days(days_from_date(year, month, day)) == (year, month, day);
    is_date.then_some((year, month, day))
}

/// The date with its year, for a chapter number that is one.
pub(crate) fn number_as_date(number: &str) -> Option<String> {
    date_in(number).map(|date| date_text(date, DateParts::WithYear))
}

/// The labels of the tiles, and whether they need wide tiles. With `names_volumes`, a number that restarts in each volume shows its volume.
pub(super) fn tile_labels(chapters: &[&Chapter], names_volumes: bool) -> (Vec<String>, bool) {
    let dates: Vec<_> = chapters.iter().map(|c| c.number.as_deref().and_then(date_in)).collect();
    let mut years = dates.iter().flatten().map(|(year, ..)| year);
    let has_several_years = years.next().is_some_and(|first| years.any(|year| year != first));
    let mut parts = if has_several_years { DateParts::WithYear } else { DateParts::DayAndMonth };
    // Each tile would shrink its own date otherwise, and they would all have different sizes.
    if dates.iter().flatten().any(|date| width(&date_text(*date, parts)) > WIDE_TILE_WIDTH) {
        parts = DateParts::Numbers;
    }
    let labels: Vec<_> = chapters.iter().zip(&dates).map(|(chapter, date)| match (date, &chapter.volume, &chapter.number) {
        (Some(date), ..) => date_text(*date, parts),
        (None, Some(volume), Some(number)) if names_volumes => format!("{volume}-{number}"),
        (None, _, Some(number)) => number.clone(),
        (None, _, None) => chapter.name.clone(),
    }).collect();
    // "Dec 24" is short, but many languages need more for it.
    let has_dates = dates.iter().any(Option::is_some);
    // A cut number could be any of several chapters. A few extras with long names aren't worth the room that wide tiles take.
    let is_long = |label: &String| label.chars().count() > SMALL_TILE_LENGTH;
    let has_long_numbers = chapters.iter().zip(&labels).any(|(chapter, label)| chapter.number.is_some() && is_long(label));
    let is_wide = has_dates || has_long_numbers || labels.iter().filter(|label| is_long(label)).count() * 2 > labels.len();
    (labels, is_wide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::group_uploads;
    use serde_json::json;

    fn labels_of(numbers: &[&str]) -> (String, bool) {
        let uploads: Vec<_> = numbers.iter().map(|n| if n.contains(' ') { json!({ "id": n, "title": n }) } else { json!({ "id": n, "number": n }) }).collect();
        let chapters = group_uploads(serde_json::from_value(json!({ "uploads": uploads })).unwrap());
        let (labels, is_wide) = tile_labels(&chapters.iter().collect::<Vec<_>>(), false);
        (labels.join(", "), is_wide)
    }

    #[test]
    fn dates_are_short_and_name_the_year_where_it_matters() {
        assert_eq!(labels_of(&["20261226", "20261219", "20260102"]), ("12-26, 12-19, 01-02".into(), true));
        assert_eq!(labels_of(&["20270102", "20261226", "20260102"]), ("2027-01-02, 2026-12-26, 2026-01-02".into(), true));
        assert_eq!(labels_of(&["240131", "57", "56"]), ("01-31, 57, 56".into(), true));
        assert_eq!(labels_of(&["20261340", "20260230", "20261226.5"]).0, "20261340, 20260230, 20261226.5", "these aren't days");
    }

    #[test]
    fn dates_that_fill_a_wide_tile_are_measured() {
        let fits = |text: &str| width(text) <= WIDE_TILE_WIDTH;
        assert!(["Dec 24, 2026", "24. Dez. 2026", "24 juil. 2026", "12월 24일", "12月24日", "24 груд."].into_iter().all(fits));
        assert!(!["24 груд. 2026 р.", "24 de dez. de 2026", "2026年12月24日", "2026년 12월 24일"].into_iter().any(fits));
    }

    #[test]
    fn long_labels_get_wide_tiles() {
        assert_eq!(labels_of(&["1204.5", "1204", "12-13"]), ("1204.5, 1204, 12-13".into(), false));
        assert!(labels_of(&["1204.25", "1204"]).1);
        assert!(!labels_of(&["3", "2", "1", "A long name"]).1, "one extra doesn't change the others");
        assert!(labels_of(&["The end", "The beginning", "1"]).1);
    }
}
