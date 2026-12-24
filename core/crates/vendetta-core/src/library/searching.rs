//! Comparing, sorting and searching texts.

use std::cmp::Ordering;
use std::collections::HashMap;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::LibraryEntry;
use crate::library::view::*;

/// A number from a label such as "12.5".
pub(crate) fn number(label: Option<&str>) -> Option<f64> {
    label?.parse().ok().filter(|n: &f64| n.is_finite())
}

/// Text without case and accents, so that both don't matter to searching and sorting.
pub(crate) fn plain(text: &str) -> String {
    text.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

/// Where digits compare as numbers: "Part 2" comes before "Part 10".
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let digits = |of: &mut std::iter::Peekable<std::str::Chars>| {
                    let all: String = std::iter::from_fn(|| of.next_if(char::is_ascii_digit)).collect();
                    all.trim_start_matches('0').to_owned()
                };
                let (x, y) = (digits(&mut a), digits(&mut b));
                let order = x.len().cmp(&y.len()).then(x.cmp(&y));
                if order.is_ne() {
                    return order;
                }
            }
            (x, y) if x == y => {
                if x.is_none() {
                    return Ordering::Equal;
                }
                a.next();
                b.next();
            }
            // Spaces and signs before digits, and those before letters.
            (x, y) => return x.map(|c| (c.is_alphanumeric(), c)).cmp(&y.map(|c| (c.is_alphanumeric(), c))),
        }
    }
}

/// Whether two words are the same but for a slip or two of the finger. `text` may go on.
pub(crate) fn is_close(word: &[char], text: &[char]) -> bool {
    let slips = match word.len() {
        0..=3 => return false,
        4..=7 => 1,
        _ => 2,
    };
    // The distance of all beginnings, with swapped neighbours counting as one slip.
    let mut before: Vec<usize> = vec![];
    let mut last: Vec<usize> = (0..=word.len()).collect();
    for (i, c) in text.iter().take(word.len() + slips).enumerate() {
        let mut now = vec![i + 1];
        for (j, w) in word.iter().enumerate() {
            let mut least = (last[j] + usize::from(c != w)).min(last[j + 1] + 1).min(now[j] + 1);
            if i > 0 && j > 0 && *c == word[j - 1] && text[i - 1] == *w {
                least = least.min(before[j - 1] + 1);
            }
            now.push(least);
        }
        if now[word.len()] <= slips {
            return true;
        }
        before = std::mem::replace(&mut last, now);
    }
    false
}

/// Finds words in any order in titles, genres and types, and leaves out what comes after a minus. Forgives typos when nothing fits as it is.
pub(crate) fn search(entries: &mut Vec<&LibraryEntry>, text: &str) {
    let text = plain(text);
    let (without, wanted): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|w| w.len() > 1 && w.starts_with('-'));
    if wanted.is_empty() && without.is_empty() {
        return;
    }
    let facts: Vec<(String, String)> = entries.iter().map(|e| {
        let titles = std::iter::once(&e.item.title).chain(&e.item.other_titles).map(|t| plain(t)).collect::<Vec<_>>().join("\n");
        let more = e.item.genres.iter().chain(e.item.facets.values()).map(|t| plain(t)).collect::<Vec<_>>().join("\n");
        (titles, more)
    }).collect();
    fn words(text: &str) -> impl Iterator<Item = &str> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
    }
    let has = |(titles, more): &(String, String), word: &str| titles.contains(word) || words(more).any(|w| w.starts_with(word));
    let nearly = |(titles, _): &(String, String), word: &str| {
        let word: Vec<char> = word.chars().collect();
        words(titles).any(|w| is_close(&word, &w.chars().collect::<Vec<_>>()))
    };
    let mut fits: Vec<bool> = facts.iter().map(|f| wanted.iter().all(|w| has(f, w))).collect();
    if !fits.contains(&true) {
        fits = facts.iter().map(|f| wanted.iter().all(|w| has(f, w) || nearly(f, w))).collect();
    }
    let mut fits = fits.into_iter().zip(&facts).map(|(fits, f)| fits && !without.iter().any(|w| has(f, &w[1..])));
    entries.retain(|_| fits.next() == Some(true));
}

/// Nobody looks for "The One" under T.
pub(crate) fn sortable(title: &str) -> String {
    let title = plain(title);
    match ["the ", "a ", "an "].iter().find_map(|article| title.strip_prefix(article)) {
        Some(rest) if !rest.trim().is_empty() => rest.to_owned(),
        _ => title,
    }
}

pub(crate) fn sort(entries: &mut [&LibraryEntry], by: LibrarySort, is_reversed: bool) {
    let titles: HashMap<&str, String> = entries.iter().map(|e| (e.item.id.as_str(), sortable(&e.item.title))).collect();
    // ISO 8601 dates sort as text.
    entries.sort_by(|a, b| {
        let first = match by {
            LibrarySort::Updated => b.updated_at.cmp(&a.updated_at),
            LibrarySort::Read => b.read_at.cmp(&a.read_at),
            LibrarySort::Added => b.added_at.cmp(&a.added_at),
            LibrarySort::Released => b.item.updated_at.cmp(&a.item.updated_at),
            LibrarySort::Unread => b.unread.cmp(&a.unread),
            LibrarySort::Score => b.tracking.score.unwrap_or(0.0).total_cmp(&a.tracking.score.unwrap_or(0.0)),
            LibrarySort::Title => Ordering::Equal,
        };
        let title = |e: &LibraryEntry| titles[e.item.id.as_str()].clone();
        first.then_with(|| natural(&title(a), &title(b))).then_with(|| a.item.id.cmp(&b.item.id))
    });
    if is_reversed {
        entries.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_in_order() {
        let mut titles = ["Part 10", "part 2", "Élan", "Zebra", "Eland", "Part 002b"];
        titles.sort_by(|a, b| natural(&plain(a), &plain(b)));
        assert_eq!(titles, ["Élan", "Eland", "part 2", "Part 002b", "Part 10", "Zebra"]);
    }
}
