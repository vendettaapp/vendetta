//! Puts the chapters of a source in order. The chapter list, the next chapter and the reader rely on the newest one being first, but some sources
//! start with the oldest one, or list the chapters of one group after those of another.

use crate::all_sources::restarts_in_volumes;
use crate::library::text_search::parse_number;
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::sources::chapter_matching::SourceChapter;

/// A chapter below this many lower ones is in the wrong place. Fewer can be a mistake in the number of a single one.
const MIN_LOWER_ABOVE: usize = 3;

/// Returns the chapters with the newest first. Those that are in order already stay exactly where the source has them.
pub(crate) fn newest_first(mut chapters: Vec<SourceChapter>) -> Vec<SourceChapter> {
    if starts_with_oldest(&chapters) {
        chapters.reverse();
    }
    // The numbers alone say nothing about the order if they restart in every volume.
    let has_volumes = restarts_in_volumes(&chapters);
    let place = |c: &SourceChapter| {
        let number = parse_number(c.number.as_deref()).filter(|n| *n < CHAPTER_NUMBER_LIMIT)?;
        Some((if has_volumes { parse_number(c.volume.as_deref())? } else { 0.0 }, number))
    };
    let mut sorted: Vec<(Option<(f64, f64)>, SourceChapter)> = Vec::with_capacity(chapters.len());
    let mut last = None;
    for chapter in chapters {
        let own = place(&chapter);
        let is_lower = |(other, _): &(Option<(f64, f64)>, SourceChapter)| other.is_some() && *other < own;
        let is_misplaced = own.is_some() && last.is_some() && last < own && sorted.iter().filter(|other| is_lower(other)).nth(MIN_LOWER_ABOVE - 1).is_some();
        if is_misplaced {
            let index = sorted.iter().position(is_lower).unwrap_or(sorted.len());
            sorted.insert(index, (own, chapter));
        } else {
            last = own.or(last);
            sorted.push((own, chapter));
        }
    }
    sorted.into_iter().map(|(_, chapter)| chapter).collect()
}

fn starts_with_oldest(chapters: &[SourceChapter]) -> bool {
    let numbers: Vec<_> = chapters.iter().filter_map(|c| parse_number(c.number.as_deref())).collect();
    let rising_count = numbers.windows(2).filter(|pair| pair[0] < pair[1]).count();
    // Numbers can start over, so the dates are asked as well.
    let mut dates = chapters.iter().filter_map(|c| c.released_at);
    let ends_with_older = dates.next().zip(dates.next_back()).is_some_and(|(first, last)| first > last);
    rising_count > 0 && rising_count * 2 >= numbers.len() && !ends_with_older
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chapters from "volume/number/day". Empty parts are unknown.
    fn sorted(list: &[&str]) -> Vec<String> {
        let part = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let chapters = list.iter().map(|text| {
            let parts: Vec<_> = text.split('/').collect();
            SourceChapter { id: (*text).into(), name: String::new(), volume: part(parts[0]), number: part(parts[1]), group: None, released_at: parts[2].parse().ok(), detail: None }
        });
        newest_first(chapters.collect()).into_iter().map(|c| c.id).collect()
    }

    #[test]
    fn lists_that_start_with_the_oldest_are_turned_around() {
        assert_eq!(sorted(&["/1/", "/2/", "/2.5/", "//", "/3/"]), ["/3/", "//", "/2.5/", "/2/", "/1/"]);
        assert_eq!(sorted(&["1/1/", "1/2/", "1/3/", "2/1/", "2/2/"]), ["2/2/", "2/1/", "1/3/", "1/2/", "1/1/"]);
        assert_eq!(sorted(&["/1/1", "/2/2"]), ["/2/2", "/1/1"]);
    }

    #[test]
    fn lists_in_order_stay_as_they_are() {
        for list in [
            &["/12/", "/11.5/", "//", "/11/", "/11/", "/10/"][..],
            // A wrong number, and a date as the number.
            &["/115/", "/114/", "/13/", "/112/", "/111/"],
            &["/12/", "/11/", "/20240131/", "/10/", "/9/", "/8/"],
            &["2/2/", "2/1/", "1/3/", "1/2/", "1/1/"],
            // A second season without volumes, which only the dates tell.
            &["/1/9", "/8/7"],
            &["//", "//"],
        ] {
            assert_eq!(sorted(list), list);
        }
    }

    #[test]
    fn groups_that_are_listed_one_after_another_are_merged() {
        assert_eq!(sorted(&["/4/a", "/3/a", "/2/a", "/1/a", "/6/b", "/5/b", "/4/b"]), ["/6/b", "/5/b", "/4/a", "/4/b", "/3/a", "/2/a", "/1/a"]);
        assert_eq!(sorted(&["/5/", "/4/", "/3/", "/2/", "/1/", "/3.5/"]), ["/5/", "/4/", "/3.5/", "/3/", "/2/", "/1/"], "an extra at the end");
        assert_eq!(sorted(&["2/2/", "2/1/", "1/3/", "1/2/", "1/1/", "2/3/", "1/4/"]), ["2/3/", "2/2/", "2/1/", "1/4/", "1/3/", "1/2/", "1/1/"]);
    }
}
