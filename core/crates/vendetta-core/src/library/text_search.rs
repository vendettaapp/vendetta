//! Searching and sorting the library, and the comparison of texts for both.

use std::cmp::Ordering;
use std::collections::HashMap;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::LibraryEntry;
use crate::library::order::{LibraryPositions, ShelfOrder};
use crate::library::view::*;

/// Parses a label such as "12.5". The last one if there are several.
pub(crate) fn parse_number(label: Option<&str>) -> Option<f64> {
    let label = label?;
    label.parse().ok().filter(|n: &f64| n.is_finite()).or_else(|| range(label).map(|(_, last)| last))
}
/// The first and the last chapter of a release with several, such as "41-43".
pub(crate) fn range(label: &str) -> Option<(f64, f64)> {
    let (first, last) = label.split_once(['-', '–'])?;
    let parse = |end: &str| end.trim().parse().ok().filter(|n: &f64| n.is_finite());
    Some((parse(first)?, parse(last)?)).filter(|(first, last)| first < last)
}

/// Replaces typographic quotes, dashes and spaces, which phone keyboards insert, by the ASCII characters that most sites use.
pub(crate) fn normalize_punctuation(text: &str) -> String {
    text.chars().map(|c| match c {
        '‘' | '’' | '‛' | '′' => '\'',
        '“' | '”' | '„' | '″' => '"',
        '‐'..='―' | '−' => '-',
        c if c.is_whitespace() => ' ',
        c => c,
    }).collect()
}

/// Normalizes case, accents and punctuation for searching and sorting.
pub(crate) fn normalize_text(text: &str) -> String {
    normalize_punctuation(text).nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

/// Compares texts with digits as numbers: "Part 2" comes before "Part 10".
pub(crate) fn compare_natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let digits = |text: &mut std::iter::Peekable<std::str::Chars>| {
                    let digits: String = std::iter::from_fn(|| text.next_if(char::is_ascii_digit)).collect();
                    digits.trim_start_matches('0').to_owned()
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
            // Spaces and punctuation come before digits, and digits before letters.
            (x, y) => return x.map(|c| (c.is_alphanumeric(), c)).cmp(&y.map(|c| (c.is_alphanumeric(), c))),
        }
    }
}

/// Whether `text` starts with `word` when up to two typos are allowed, depending on the length of the word.
pub(crate) fn is_fuzzy_prefix(word: &[char], text: &[char]) -> bool {
    let max_typos = match word.len() {
        0..=3 => return false,
        4..=7 => 1,
        _ => 2,
    };
    // The edit distance of all prefixes, with two swapped letters as one typo.
    let mut before_previous: Vec<usize> = vec![];
    let mut previous: Vec<usize> = (0..=word.len()).collect();
    for (i, c) in text.iter().take(word.len() + max_typos).enumerate() {
        let mut current = vec![i + 1];
        for (j, letter) in word.iter().enumerate() {
            let mut distance = (previous[j] + usize::from(c != letter)).min(previous[j + 1] + 1).min(current[j] + 1);
            if i > 0 && j > 0 && *c == word[j - 1] && text[i - 1] == *letter {
                distance = distance.min(before_previous[j - 1] + 1);
            }
            current.push(distance);
        }
        if current[word.len()] <= max_typos {
            return true;
        }
        before_previous = std::mem::replace(&mut previous, current);
    }
    false
}

/// Removes punctuation, because titles such as "Re:Zero" or "Dr. STONE" are usually typed without it.
fn without_punctuation(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect()
}

/// Keeps the entries that have all words of `text` in their titles, genres, facets or `notes`, in any order. A word after a minus
/// excludes entries. Typos are allowed if nothing matches exactly.
pub(crate) fn retain_matches(entries: &mut Vec<&LibraryEntry>, text: &str, notes: &HashMap<String, String>) {
    let text = normalize_text(text);
    let (excluded, wanted): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|w| w.len() > 1 && w.starts_with('-'));
    if wanted.is_empty() && excluded.is_empty() {
        return;
    }
    let searchable: Vec<(String, String)> = entries.iter().map(|e| {
        let titles = std::iter::once(&e.item.title).chain(&e.item.other_titles).chain(notes_of(e, notes)).map(|t| normalize_text(t)).collect::<Vec<_>>().join("\n");
        let tags = e.item.genres.iter().chain(e.item.facets.values()).map(|t| normalize_text(t)).collect::<Vec<_>>().join("\n");
        // Titles with and without punctuation, because "spider man" and "spiderman" both mean "Spider-Man".
        (format!("{titles}\n{}", without_punctuation(&titles)), tags)
    }).collect();
    fn words(text: &str) -> impl Iterator<Item = &str> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
    }
    let contains_word = |(titles, tags): &(String, String), word: &str| {
        let bare_word = without_punctuation(word);
        titles.contains(word) || !bare_word.is_empty() && titles.contains(&bare_word) || words(tags).any(|w| w.starts_with(word))
    };
    let contains_similar_word = |(titles, _): &(String, String), word: &str| {
        let word: Vec<char> = word.chars().collect();
        words(titles).any(|w| is_fuzzy_prefix(&word, &w.chars().collect::<Vec<_>>()))
    };
    let mut matches: Vec<bool> = searchable.iter().map(|entry| wanted.iter().all(|w| contains_word(entry, w))).collect();
    if !matches.contains(&true) {
        // "re zero" or "onepiece": the search text can have other spaces than the title.
        let join_letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let joined_words = join_letters(&wanted.concat());
        matches = searchable.iter().map(|(titles, _)| joined_words.chars().count() > 3 && titles.lines().any(|t| join_letters(t).contains(&joined_words))).collect();
    }
    if !matches.contains(&true) {
        matches = searchable.iter().map(|entry| wanted.iter().all(|w| contains_word(entry, w) || contains_similar_word(entry, w))).collect();
    }
    let mut matches = matches.into_iter().zip(&searchable).map(|(matches, entry)| matches && !excluded.iter().any(|w| contains_word(entry, &w[1..])));
    entries.retain(|_| matches.next() == Some(true));
}

fn notes_of<'a>(entry: &'a LibraryEntry, notes: &'a HashMap<String, String>) -> impl Iterator<Item = &'a String> {
    entry.all_ids().filter_map(|id| notes.get(id))
}

/// The title without an English article at its start, for sorting.
pub(crate) fn title_sort_key(title: &str) -> String {
    let title = normalize_text(title);
    match ["the ", "a ", "an "].iter().find_map(|article| title.strip_prefix(article)) {
        Some(rest) if !rest.trim().is_empty() => rest.to_owned(),
        _ => title,
    }
}

pub(crate) fn sort_entries(entries: &mut [&LibraryEntry], order: &ShelfOrder, positions: &LibraryPositions) {
    let titles: HashMap<&str, String> = entries.iter().map(|e| (e.item.id.as_str(), title_sort_key(&e.item.title))).collect();
    // ISO 8601 dates sort as text.
    entries.sort_by(|a, b| {
        let by_sort = match order.sort {
            LibrarySort::Updated => b.updated_at.cmp(&a.updated_at),
            LibrarySort::Read => b.read_at.cmp(&a.read_at),
            LibrarySort::Added => b.added_at.cmp(&a.added_at),
            LibrarySort::Released => b.item.updated_at.cmp(&a.item.updated_at),
            LibrarySort::Unread => b.unread_count.cmp(&a.unread_count),
            LibrarySort::Score => b.tracking.score.unwrap_or(0.0).total_cmp(&a.tracking.score.unwrap_or(0.0)),
            LibrarySort::Title => Ordering::Equal,
            LibrarySort::Manual => positions.manual_position(a).cmp(&positions.manual_position(b)),
        };
        let title = |e: &LibraryEntry| titles[e.item.id.as_str()].clone();
        by_sort.then_with(|| compare_natural(&title(a), &title(b))).then_with(|| a.item.id.cmp(&b.item.id))
    });
    if order.is_reversed {
        entries.reverse();
    }
    entries.sort_by_key(|e| !positions.is_pinned(e));
}

/// Restores the `order` of a previous view. New entries go after the entry that they follow in `sorted`.
pub(crate) fn preserve_order(sorted: &mut Vec<&LibraryEntry>, order: &[String]) {
    let positions: HashMap<&str, usize> = order.iter().enumerate().map(|(position, id)| (id.as_str(), position)).collect();
    let position = |e: &LibraryEntry| positions.get(e.item.id.as_str()).copied();
    let mut known: Vec<_> = sorted.iter().copied().filter(|e| position(e).is_some()).collect();
    // Most entries are new, so the previous order doesn't matter.
    if known.len() * 2 < sorted.len() {
        return;
    }
    known.sort_by_key(|e| position(e));
    for (index, entry) in sorted.iter().enumerate().filter(|(_, e)| position(e).is_none()) {
        let previous = index.checked_sub(1).and_then(|i| known.iter().position(|e| e.item.id == sorted[i].item.id));
        known.insert(previous.map_or(0, |i| i + 1), entry);
    }
    *sorted = known;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_punctuation() {
        let entry = |title: &str| serde_json::from_value::<LibraryEntry>(serde_json::json!({ "item": { "id": title, "title": title }, "tracking": { "status": "reading" } })).unwrap();
        let all = ["Re:Zero", "Dr. STONE", "One Piece", "Spider-Man", "Zeroth"].map(entry);
        for (text, found) in [("rezero", "Re:Zero"), ("re zero", "Re:Zero"), ("re:zero", "Re:Zero"), ("dr stone", "Dr. STONE"), ("onepiece", "One Piece"), ("spiderman", "Spider-Man"), ("spider - man", "Spider-Man"), ("?", "")] {
            let mut shown = all.iter().collect();
            retain_matches(&mut shown, text, &HashMap::new());
            assert_eq!(shown.iter().map(|e| e.item.id.as_str()).collect::<String>(), found, "{text}");
        }
    }

    #[test]
    fn titles_sort_naturally() {
        let mut titles = ["Part 10", "part 2", "Élan", "Zebra", "Eland", "Part 002b"];
        titles.sort_by(|a, b| compare_natural(&normalize_text(a), &normalize_text(b)));
        assert_eq!(titles, ["Élan", "Eland", "part 2", "Part 002b", "Part 10", "Zebra"]);
    }

    #[test]
    fn punctuation_variants_are_equal() {
        assert_eq!(normalize_punctuation("Don’t “Go” – Now\u{3000}Then"), "Don't \"Go\" - Now Then");
        assert_eq!(normalize_text("Don’t"), normalize_text("DON'T"));
    }
}
