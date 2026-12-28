//! Parses file names: "Paper Boats v02 c010 (2020).cbz" is chapter 10 of "Paper Boats", in volume 2.

use crate::series::chapters::normalize_number;

#[derive(Debug, Default, PartialEq)]
pub struct ParsedFileName {
    pub series: String,
    pub volume: Option<String>,
    pub number: Option<String>,
    /// The text after the numbers.
    pub title: String,
}

/// Longer words come first, because the first match counts. A single letter must be directly followed by a digit.
const VOLUME_WORDS: &[&str] = &["volumen", "volume", "tome", "tomo", "band", "tom", "vol", "том", "v"];
const CHAPTER_WORDS: &[&str] = &[
    "chapter", "chapitre", "kapitel", "capítulo", "capitulo", "capitolo", "rozdział", "розділ", "глава", "episode", "chap", "ch", "ep", "c", "#",
];

/// Parses a file name without its extension.
pub fn parse_file_name(name: &str) -> ParsedFileName {
    let name = remove_brackets(&name.replace('_', " "));
    let (mut volume, mut number) = (None, None);
    let (mut start, mut end) = (name.len(), 0);
    let mut i = 0;
    while let Some(c) = name[i..].chars().next() {
        let is_edge = !name[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        if let Some((label, kind, length)) = parse_marked_number(&name[i..], is_edge)
            && let slot = if kind == NumberKind::Volume { &mut volume } else { &mut number }
            && slot.is_none()
        {
            *slot = Some(label);
            (start, end) = (start.min(i), i + length);
            i += length;
        } else {
            i += c.len_utf8();
        }
    }
    let trim_both = |series: &str, title: &str| (trim_separators(series), trim_separators(title));
    let (series, title) = if start == name.len() {
        // No word or sign marks a number.
        match parse_unmarked_number(&name) {
            Some((at, length, label)) => {
                number = Some(label);
                trim_both(&name[..at], &name[at + length..])
            }
            None => trim_both(&name, ""),
        }
    } else {
        let mut rest = &name[end..];
        if number.is_none() && let Some((at, length, label)) = parse_unmarked_number(rest).filter(|(at, ..)| trim_separators(&rest[..*at]).is_empty()) {
            number = Some(label);
            rest = &rest[at + length..];
        }
        trim_both(&name[..start], rest)
    };
    ParsedFileName { series, title, volume: volume.map(|v| normalize_number(&v)), number: number.map(|n| normalize_number(&n)) }
}

#[derive(PartialEq, Clone, Copy)]
enum NumberKind {
    Volume,
    Chapter,
}

/// Parses a number after a word such as "Vol.", or before a sign as in "第3巻". Also returns the length of the whole match in bytes.
fn parse_marked_number(text: &str, is_edge: bool) -> Option<(String, NumberKind, usize)> {
    for (words, kind) in [(VOLUME_WORDS, NumberKind::Volume), (CHAPTER_WORDS, NumberKind::Chapter)] {
        for word in words {
            let Some(skipped) = strip_word(text, word).filter(|_| is_edge || *word == "#") else { continue };
            let digits = leading_number(skipped);
            // "v2019" is the year of the first release.
            let is_year = kind == NumberKind::Volume && digits.len() == 4 && digits.starts_with(['1', '2']);
            let next = skipped[digits.len()..].chars().next();
            // "c012v2" is a corrected version of 12.
            if digits.is_empty() || is_year || next.is_some_and(|c| c.is_alphabetic() && !matches!(c, 'v' | 'V' | 'c' | 'C')) {
                continue;
            }
            let mut length = text.len() - skipped.len() + digits.len();
            // "c001-005" is a range, of which the first number is used.
            if let Some(more) = text[length..].strip_prefix('-').map(self::leading_number).filter(|d| !d.is_empty()) {
                length += 1 + more.len();
            }
            if kind == NumberKind::Chapter && let Some(more) = text[length..].strip_prefix(['v', 'V']).map(self::leading_number).filter(|d| !d.is_empty()) {
                length += 1 + more.len();
            }
            return Some((digits.to_owned(), kind, length));
        }
    }
    let (digits, kind, rest) = split_signed_number(text)?;
    Some((digits.to_owned(), kind, text.len() - rest.len()))
}

/// The text after a word for chapters or volumes. It should start with the number.
fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    // Counts characters, because lower case can have a different length in bytes.
    let length: usize = text.chars().take(word.chars().count()).map(char::len_utf8).sum();
    let after = Some(&text[length..]).filter(|_| text[..length].to_lowercase() == *word)?;
    Some(if word.chars().count() == 1 { after } else { after.trim_start_matches(['.', ' ', '-']) })
}

/// Splits "第3巻 雨" into the number, what it counts, and the rest. With the first sign, there can be spaces around the number.
fn split_signed_number(text: &str) -> Option<(&str, NumberKind, &str)> {
    let after_sign = text.strip_prefix(['第', '제']).map(str::trim_start);
    let digits = leading_number(after_sign.unwrap_or(text));
    let after = &after_sign.unwrap_or(text)[digits.len()..];
    let mut rest = if after_sign.is_some() { after.trim_start() } else { after }.chars();
    let kind = match rest.next().filter(|_| !digits.is_empty())? {
        '巻' | '卷' | '권' => NumberKind::Volume,
        '話' | '话' | '章' | '回' | '화' => NumberKind::Chapter,
        _ => return None,
    };
    Some((digits, kind, rest.as_str()))
}

/// Splits "Chapter 12 - Rain" and "第12話 雨" into the number and the rest, if the text starts with a number of a chapter or volume.
pub(crate) fn split_marked_number(text: &str) -> Option<(&str, &str)> {
    let after_word = VOLUME_WORDS.iter().chain(CHAPTER_WORDS).find_map(|word| {
        let after = strip_word(text, word)?;
        Some(leading_number(after)).filter(|digits| !digits.is_empty()).map(|digits| (digits, &after[digits.len()..]))
    });
    after_word.or_else(|| split_signed_number(text).map(|(digits, _, rest)| (digits, rest)))
}

/// The number at the start of the text.
pub(crate) fn leading_number(text: &str) -> &str {
    let mut end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    if end > 0 && let Some(more) = text[end..].strip_prefix('.') {
        let decimal_count = more.find(|c: char| !c.is_ascii_digit()).unwrap_or(more.len());
        if decimal_count > 0 {
            end += 1 + decimal_count;
        }
    }
    &text[..end]
}

/// Parses a number without a word: "Paper Boats 012", "012 - Rain", but not "7 Seeds" or "Paper Boats 2020". Returns the index and length
/// of the match, and the number.
fn parse_unmarked_number(text: &str) -> Option<(usize, usize, String)> {
    let words: Vec<(usize, &str)> = text.split(' ').scan(0, |at, w| {
        let start = *at;
        *at += w.len() + 1;
        Some((start, w))
    }).filter(|(_, w)| !w.is_empty()).collect();
    let is_dash = |i: usize| words.get(i).is_none_or(|(_, w)| w.chars().all(|c| !c.is_alphanumeric()));
    let parse_word = |i: usize| {
        let (at, word) = words[i];
        let label = leading_number(word);
        let is_whole_word = word[label.len()..].chars().all(|c| matches!(c, '.' | ',' | ':' | '-'));
        let is_year = label.len() == 4 && label.starts_with(['1', '2']) && i > 0;
        (!label.is_empty() && is_whole_word && !is_year && (is_dash(i + 1) || label.len() < word.len())).then(|| (at, word.len(), label.to_owned()))
    };
    (0..words.len()).find_map(parse_word)
}

/// Removes text in brackets, such as the group and the year.
fn remove_brackets(text: &str) -> String {
    let mut depth = 0;
    let outside: String = text.chars().filter(|c| {
        match c {
            '(' | '[' | '{' | '【' => depth += 1,
            ')' | ']' | '}' | '】' => {
                depth -= 1;
                return false;
            }
            _ => {}
        }
        depth <= 0
    }).collect();
    // Returns the text unchanged if nothing else is left, or if a bracket isn't closed.
    if depth != 0 || trim_separators(&outside).is_empty() { text.to_owned() } else { outside }
}
pub(crate) fn trim_separators(text: &str) -> String {
    let is_separator = |c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '_' | ',' | ':' | '.' | '~');
    text.trim_matches(is_separator).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name of a chapter as sources write it: "Vol.1 Ch.3 - Rain".
pub fn chapter_label(volume: Option<&str>, number: Option<&str>, title: &str) -> String {
    let numbers: Vec<_> = volume.map(|v| format!("Vol.{v}")).into_iter().chain(number.map(|n| format!("Ch.{n}"))).collect();
    [numbers.join(" "), title.trim().to_owned()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" - ")
}

/// A key that sorts numbers by value, so that "2" comes before "10".
pub fn natural_sort_key(name: &str) -> Vec<(u64, String)> {
    let mut parts = vec![(0, String::new())];
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            // Numbers start at 1, so that the start of the text (0) sorts before them.
            parts.push((rest[..end].parse::<u64>().unwrap_or(u64::MAX - 1).saturating_add(1), String::new()));
            rest = &rest[end..];
        } else {
            parts.last_mut().expect("starts with one").1.extend(c.to_lowercase());
            rest = &rest[c.len_utf8()..];
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_parsed() {
        // Series, volume, number, title.
        for (name, expected) in [
            ("Paper Boats v02 c010 (2020) (Digital) [Group]", ["Paper Boats", "2", "10", ""]),
            ("Paper Boats v01 (2003) (Digital)", ["Paper Boats", "1", "", ""]),
            ("Paper Boats - Chapter 12.5 - Rain", ["Paper Boats", "", "12.5", "Rain"]),
            ("Vol.03 Ch.012 - Rain", ["", "3", "12", "Rain"]),
            ("Paper_Boats_c001-005", ["Paper Boats", "", "1", ""]),
            ("Paper Boats 012", ["Paper Boats", "", "12", ""]),
            ("Paper Boats 012 - Rain", ["Paper Boats", "", "12", "Rain"]),
            ("Paper Boats #7", ["Paper Boats", "", "7", ""]),
            ("Paper Boats v2 013", ["Paper Boats", "2", "13", ""]),
            ("Paper Boats v2019 #3", ["Paper Boats v2019", "", "3", ""]),
            ("012 - Rain", ["", "", "12", "Rain"]),
            ("012", ["", "", "12", ""]),
            ("7 Seeds", ["7 Seeds", "", "", ""]),
            ("7 Seeds 03", ["7 Seeds", "", "3", ""]),
            ("20th Century Boats v05", ["20th Century Boats", "5", "", ""]),
            ("Paper Boats 2020", ["Paper Boats 2020", "", "", ""]),
            ("Chance v1", ["Chance", "1", "", ""]),
            ("Paper Boats c012v2", ["Paper Boats", "", "12", ""]),
            ("紙の船 第3巻", ["紙の船", "3", "", ""]),
            ("紙の船 第12話 雨", ["紙の船", "", "12", "雨"]),
            ("Бумажные кораблики том 2 глава 12", ["Бумажные кораблики", "2", "12", ""]),
            ("紙の船 第 3 卷 第 12 話", ["紙の船", "3", "12", ""]),
            ("종이배 12화", ["종이배", "", "12", ""]),
            ("(One) Boat", ["Boat", "", "", ""]),
            ("(One)", ["(One)", "", "", ""]),
        ] {
            let parsed = parse_file_name(name);
            assert_eq!([parsed.series, parsed.volume.unwrap_or_default(), parsed.number.unwrap_or_default(), parsed.title], expected, "{name}");
        }
    }

    #[test]
    fn pages_sort_naturally() {
        let mut names = vec!["p10.jpg", "p2.jpg", "P1.jpg", "p02b.jpg", "cover.jpg"];
        names.sort_by_key(|n| natural_sort_key(n));
        assert_eq!(names, ["cover.jpg", "P1.jpg", "p2.jpg", "p02b.jpg", "p10.jpg"]);
    }
}
