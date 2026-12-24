//! When the next chapter should come out, and finding one in a long list.

use crate::dates::{date_of, read_day};
use crate::library::searching::{number, plain};
use crate::series::chapters::Chapter;
use crate::store::now;
use crate::t;
use crate::texts::Text;

const WEEKDAYS: [Text; 7] = [t::dates::THURSDAY, t::dates::FRIDAY, t::dates::SATURDAY, t::dates::SUNDAY, t::dates::MONDAY, t::dates::TUESDAY, t::dates::WEDNESDAY];
const MONTHS: [Text; 12] = [t::dates::JANUARY, t::dates::FEBRUARY, t::dates::MARCH, t::dates::APRIL, t::dates::MAY, t::dates::JUNE, t::dates::JULY, t::dates::AUGUST, t::dates::SEPTEMBER, t::dates::OCTOBER, t::dates::NOVEMBER, t::dates::DECEMBER];
/// How many of the newest chapters say something about the rhythm.
const LOOKED_AT: usize = 9;

/// `chapters` are newest first. Nothing without a clear rhythm, or when that ended.
fn expected(chapters: &[Chapter], today: i64) -> Option<String> {
    let mut days: Vec<i64> = chapters.iter().filter(|c| c.number.is_some()).take(LOOKED_AT).filter_map(|c| read_day(c.released_at.as_deref()?)).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    // Several on one day are one release.
    days.dedup();
    let gaps: Vec<i64> = days.windows(2).map(|d| d[0] - d[1]).collect();
    if gaps.len() < 3 {
        return None;
    }
    let mut sorted = gaps.clone();
    sorted.sort_unstable();
    let usual = sorted[sorted.len() / 2];
    let is_usual = |gap: &&i64| (**gap - usual).abs() <= 1 + usual / 5;
    if usual > 45 || gaps.iter().filter(is_usual).count() * 3 < gaps.len() * 2 {
        return None;
    }
    let next = days[0] + usual;
    Some(match next - today {
        // It probably stopped for a while.
        late if late < -usual.max(3) => return None,
        ..=0 => t::dates::NEXT_CHAPTER_EXPECTED_ANY_DAY_NOW.get().to_owned(),
        1 => t::dates::NEXT_CHAPTER_EXPECTED_AROUND_TOMORROW.get().to_owned(),
        2..=6 => t::dates::expected_on_weekday(WEEKDAYS[next.rem_euclid(7) as usize]),
        _ => {
            let (_, month, day) = date_of(next);
            // Some count all days of a month but the first.
            let day = match (day, crate::texts::spoken_language().as_str()) {
                (1, "fr") => "1er".to_owned(),
                (1, "it" | "pt-BR") => "1º".to_owned(),
                _ => day.to_string(),
            };
            t::dates::expected_on_date(day, MONTHS[month as usize - 1])
        }
    })
}

/// A line about when to come back. `chapters` are newest first.
#[uniffi::export]
pub fn next_chapter_expected(chapters: Vec<Chapter>) -> Option<String> {
    expected(&chapters, now().div_euclid(86400))
}

/// The one that someone means by a number or a part of its title. `chapters` are newest first.
#[uniffi::export]
pub fn find_chapter(chapters: Vec<Chapter>, text: String) -> Option<String> {
    let wanted = plain(text.trim());
    if wanted.is_empty() {
        return None;
    }
    let id = |c: &Chapter| Some(c.id.clone());
    if let Some(wanted) = number(Some(&wanted)) {
        let all = || chapters.iter().filter_map(|c| Some((number(c.number.as_deref())?, c)));
        // The one before it, when there is no such chapter.
        let exact = all().find(|(n, _)| *n == wanted);
        return exact.or_else(|| all().filter(|(n, _)| *n < wanted).max_by(|a, b| a.0.total_cmp(&b.0))).or_else(|| all().last()).and_then(|(_, c)| id(c));
    }
    chapters.iter().find(|c| plain(&c.name).contains(&wanted) || c.title.as_deref().is_some_and(|t| plain(t).contains(&wanted))).and_then(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter(name: &str, released_at: &str) -> Chapter {
        Chapter { id: format!("c{name}"), number: Some(name.into()), volume: None, title: None, name: format!("Chapter {name}"), subtitle: None, released_at: Some(released_at.into()), uploads: vec![], language: String::new() }
    }

    #[test]
    fn weeks_begin_where_they_do() {
        assert_eq!(WEEKDAYS[read_day("2026-12-23").unwrap().rem_euclid(7) as usize].english(), "Wednesday");
    }

    #[test]
    fn weekly_ones_have_a_day() {
        let weekly = [("6", "2026-12-20"), ("5.5", "2026-12-13"), ("5", "2026-12-13"), ("4", "2026-12-06"), ("3", "2026-11-28"), ("2", "2026-11-22")].map(|(n, d)| chapter(n, d));
        let on = |date: &str| expected(&weekly, read_day(date).unwrap());
        assert_eq!(on("2026-12-23").as_deref(), Some("Next chapter expected around Sunday"));
        assert_eq!(on("2026-12-26").as_deref(), Some("Next chapter expected around tomorrow"));
        assert_eq!(on("2026-12-29").as_deref(), Some("Next chapter expected any day now"));
        assert_eq!(on("2027-02-01"), None);
        assert_eq!(on("2026-12-20").as_deref(), Some("Next chapter expected around 27 December"));
        let odd = [("5", "2026-12-20"), ("4", "2026-12-18"), ("3", "2026-11-28"), ("2", "2026-07-01"), ("1", "2026-06-30")].map(|(n, d)| chapter(n, d));
        assert_eq!(expected(&odd, read_day("2026-12-21").unwrap()), None);
    }

    #[test]
    fn finds_chapters() {
        let mut all = vec![chapter("12", "x"), chapter("10.5", "x"), chapter("10", "x"), chapter("2", "x")];
        all[1].title = Some("The Café".into());
        let find = |text: &str| find_chapter(all.clone(), text.into());
        for (text, id) in [("10", "c10"), ("11", "c10.5"), ("99", "c12"), ("1", "c2"), ("cafe", "c10.5")] {
            assert_eq!(find(text).as_deref(), Some(id), "{text}");
        }
        assert_eq!(find("nothing"), None);
    }
}
