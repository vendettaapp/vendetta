//! What the name of a file says: "Paper Boats v02 c010 (2020).cbz" is chapter 10 of "Paper Boats", in volume 2.

use crate::series::chapters::plain_number;

#[derive(Debug, Default, PartialEq)]
pub struct Named {
    pub series: String,
    pub volume: Option<String>,
    pub number: Option<String>,
    /// What comes after the numbers.
    pub title: String,
}

/// Longer ones first. Those of one letter only count right before a digit.
const VOLUMES: &[&str] = &["volume", "tome", "band", "vol", "v"];
const CHAPTERS: &[&str] = &["chapter", "chapitre", "kapitel", "capítulo", "capitulo", "episode", "chap", "ch", "ep", "c", "#"];

/// `name` comes without its ending.
pub fn named(name: &str) -> Named {
    let name = without_brackets(&name.replace('_', " "));
    let (mut volume, mut number) = (None, None);
    let (mut start, mut end) = (name.len(), 0);
    let mut i = 0;
    while let Some(c) = name[i..].chars().next() {
        let is_edge = !name[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        if let Some((label, kind, length)) = marked(&name[i..], is_edge)
            && let slot = if kind == Kind::Volume { &mut volume } else { &mut number }
            && slot.is_none()
        {
            *slot = Some(label);
            (start, end) = (start.min(i), i + length);
            i += length;
        } else {
            i += c.len_utf8();
        }
    }
    let whole = |series: &str, title: &str| (trimmed(series), trimmed(title));
    let (series, title) = if start == name.len() {
        // Nothing says what the numbers are.
        match loose(&name) {
            Some((at, length, label)) => {
                number = Some(label);
                whole(&name[..at], &name[at + length..])
            }
            None => whole(&name, ""),
        }
    } else {
        let mut rest = &name[end..];
        if number.is_none() && let Some((at, length, label)) = loose(rest).filter(|(at, ..)| trimmed(&rest[..*at]).is_empty()) {
            number = Some(label);
            rest = &rest[at + length..];
        }
        whole(&name[..start], rest)
    };
    Named { series, title, volume: volume.map(|v| plain_number(&v)), number: number.map(|n| plain_number(&n)) }
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Volume,
    Chapter,
}

/// A number with a word before it, or with a sign behind it as in "第3巻". Returns how long it all is.
fn marked(text: &str, is_edge: bool) -> Option<(String, Kind, usize)> {
    for (words, kind) in [(VOLUMES, Kind::Volume), (CHAPTERS, Kind::Chapter)] {
        for word in words {
            // By characters, because lower case can have another length.
            let length: usize = text.chars().take(word.chars().count()).map(char::len_utf8).sum();
            if text[..length].to_lowercase() != *word || !(is_edge || *word == "#") {
                continue;
            }
            let after = &text[length..];
            let skipped = if word.chars().count() == 1 { after } else { after.trim_start_matches(['.', ' ', '-']) };
            let digits = digits(skipped);
            // "v2019" is when it began.
            let is_year = kind == Kind::Volume && digits.len() == 4 && digits.starts_with(['1', '2']);
            let next = skipped[digits.len()..].chars().next();
            // "c012v2" is a corrected version of 12.
            if digits.is_empty() || is_year || next.is_some_and(|c| c.is_alphabetic() && !matches!(c, 'v' | 'V' | 'c' | 'C')) {
                continue;
            }
            let mut length = text.len() - skipped.len() + digits.len();
            // Of "c001-005" the first one counts.
            if let Some(more) = text[length..].strip_prefix('-').map(self::digits).filter(|d| !d.is_empty()) {
                length += 1 + more.len();
            }
            if kind == Kind::Chapter && let Some(more) = text[length..].strip_prefix(['v', 'V']).map(self::digits).filter(|d| !d.is_empty()) {
                length += 1 + more.len();
            }
            return Some((digits.to_owned(), kind, length));
        }
    }
    let after = text.strip_prefix('第').unwrap_or(text);
    let digits = digits(after);
    let sign = after[digits.len()..].chars().next().filter(|_| !digits.is_empty())?;
    let kind = match sign {
        '巻' | '卷' | '권' => Kind::Volume,
        '話' | '话' | '章' | '回' | '화' => Kind::Chapter,
        _ => return None,
    };
    Some((digits.to_owned(), kind, text.len() - after.len() + digits.len() + sign.len_utf8()))
}

/// The start of the text, as far as it is a number.
fn digits(text: &str) -> &str {
    let mut end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    if end > 0 && let Some(more) = text[end..].strip_prefix('.') {
        let part = more.find(|c: char| !c.is_ascii_digit()).unwrap_or(more.len());
        if part > 0 {
            end += 1 + part;
        }
    }
    &text[..end]
}

/// A number without a word: "Paper Boats 012", "012 - Rain". But neither "7 Seeds" nor "Paper Boats 2020".
fn loose(text: &str) -> Option<(usize, usize, String)> {
    let words: Vec<(usize, &str)> = text.split(' ').scan(0, |at, w| {
        let start = *at;
        *at += w.len() + 1;
        Some((start, w))
    }).filter(|(_, w)| !w.is_empty()).collect();
    let is_dash = |i: usize| words.get(i).is_none_or(|(_, w)| w.chars().all(|c| !c.is_alphanumeric()));
    let found = |i: usize| {
        let (at, word) = words[i];
        let label = digits(word);
        let ends = word[label.len()..].chars().all(|c| matches!(c, '.' | ',' | ':' | '-'));
        let is_year = label.len() == 4 && label.starts_with(['1', '2']) && i > 0;
        (!label.is_empty() && ends && !is_year && (is_dash(i + 1) || label.len() < word.len())).then(|| (at, word.len(), label.to_owned()))
    };
    (0..words.len()).find_map(found)
}

/// Who made it, when, and the like stand in brackets.
fn without_brackets(text: &str) -> String {
    let mut depth = 0;
    let kept: String = text.chars().filter(|c| {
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
    // A name that is only that, or that never closes one.
    if depth != 0 || trimmed(&kept).is_empty() { text.to_owned() } else { kept }
}
fn trimmed(text: &str) -> String {
    let edge = |c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '_' | ',' | ':' | '.' | '~');
    text.trim_matches(edge).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// As sources write it: "Vol.1 Ch.3 - Rain".
pub fn label(volume: Option<&str>, number: Option<&str>, title: &str) -> String {
    let numbers: Vec<_> = volume.map(|v| format!("Vol.{v}")).into_iter().chain(number.map(|n| format!("Ch.{n}"))).collect();
    [numbers.join(" "), title.trim().to_owned()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" - ")
}

/// "2" before "10".
pub fn natural(name: &str) -> Vec<(u64, String)> {
    let mut parts = vec![(0, String::new())];
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            // Above zero, so that numbers come after nothing.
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
    fn names_say_what_a_file_is() {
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
            ("종이배 12화", ["종이배", "", "12", ""]),
            ("(One) Boat", ["Boat", "", "", ""]),
            ("(One)", ["(One)", "", "", ""]),
        ] {
            let n = named(name);
            assert_eq!([n.series, n.volume.unwrap_or_default(), n.number.unwrap_or_default(), n.title], expected, "{name}");
        }
    }

    #[test]
    fn pages_come_in_their_order() {
        let mut names = vec!["p10.jpg", "p2.jpg", "P1.jpg", "p02b.jpg", "cover.jpg"];
        names.sort_by_key(|n| natural(n));
        assert_eq!(names, ["cover.jpg", "P1.jpg", "p2.jpg", "p02b.jpg", "p10.jpg"]);
    }
}
