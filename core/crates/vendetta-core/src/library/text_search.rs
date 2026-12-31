//! Searching and sorting the library, and the comparison of texts for both.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use unicode_normalization::char::{decompose_compatible, is_combining_mark};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::LibraryEntry;
use crate::library::filters::parse_average_score;
use crate::library::order::{LibraryPositions, ShelfOrder};
use crate::library::view::*;
use crate::store::now;
use crate::texts::current_language_tag;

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
    text.chars().map(plain_punctuation).collect()
}
fn plain_punctuation(c: char) -> char {
    match c {
        '‘' | '’' | '‛' | '′' => '\'',
        '“' | '”' | '„' | '″' => '"',
        '‐'..='―' | '−' => '-',
        c if c.is_whitespace() => ' ',
        c => c,
    }
}

/// Normalizes case, accents and punctuation for searching. Names are sorted with `NameKey`.
pub(crate) fn normalize_text(text: &str) -> String {
    // Most titles need no table of characters, and a search normalizes those of the whole library.
    if text.is_ascii() && !text.contains(|c: char| c.is_whitespace() && c != ' ') {
        return text.to_ascii_lowercase();
    }
    normalize_punctuation(text).nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

/// Whether two names of a category or shelf only differ in case or spaces, so that nobody could tell them apart.
pub(crate) fn is_same_name(a: &str, b: &str) -> bool {
    let letters = |name: &str| name.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect::<String>();
    letters(a) == letters(b)
}

/// A letter that comes after all others.
const LAST_LETTER: char = '\u{30000}';

/// Where the alphabet has a letter that Unicode has elsewhere: after which letters, and in which place after them. With 0 it counts as those letters.
/// Letters with an accent count as those without, except in languages that see them as letters of their own.
fn letter_place(letter: char, language: &str) -> Option<(&'static str, usize)> {
    Some(match (letter, language) {
        ('ґ', _) => ("г", 1),
        ('є', _) => ("е", 1),
        ('і', _) => ("и", 1),
        ('ї', _) => ("и", 2),
        ('й', _) => ("и", 3),
        ('ą', "pl") => ("a", 1),
        ('ć', "pl") => ("c", 1),
        ('ę', "pl") => ("e", 1),
        ('ł', "pl") => ("l", 1),
        ('ń', "pl") | ('ñ', "es") => ("n", 1),
        ('ó', "pl") => ("o", 1),
        ('ś', "pl") => ("s", 1),
        ('ź', "pl") => ("z", 1),
        ('ż', "pl") => ("z", 2),
        ('ł', _) => ("l", 0),
        ('ß', _) => ("ss", 0),
        ('æ', _) => ("ae", 0),
        ('œ', _) => ("oe", 0),
        ('ø', _) => ("o", 0),
        ('đ', _) => ("d", 0),
        ('ı', _) => ("i", 0),
        _ => return None,
    })
}

/// The text in a form in which `compare_natural` puts it into alphabetical order.
fn sortable_text(text: &str) -> String {
    let text = text.trim_start();
    if text.is_ascii() {
        return normalize_text(text);
    }
    // Most texts are composed already, and to compose them again would take most of the time.
    let composed = if is_nfc_quick(text.chars()) == IsNormalized::Yes { Cow::Borrowed(text) } else { Cow::Owned(text.nfc().collect()) };
    let (language, mut sortable) = (current_language_tag(), String::with_capacity(text.len() + 8));
    for letter in composed.chars().flat_map(char::to_lowercase) {
        if letter.is_ascii_alphanumeric() || letter == ' ' {
            sortable.push(letter);
        } else if let Some((before, place)) = letter_place(letter, language) {
            sortable.push_str(before);
            sortable.extend(std::iter::repeat_n(LAST_LETTER, place));
        } else {
            decompose_compatible(plain_punctuation(letter), |part| match part {
                // Katakana sorts among hiragana.
                'ァ'..='ヶ' => sortable.extend(char::from_u32(part as u32 - 0x60)),
                part if is_combining_mark(part) => {}
                part => sortable.extend(part.to_lowercase()),
            });
        }
    }
    sortable
}

/// The place of a name in a list that people read, in the alphabet of the app's language. Every list sorted by name uses it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NameKey {
    sortable: String,
    /// Decides between "Jose" and "José", so that the order is always the same.
    name: String,
}
impl NameKey {
    pub(crate) fn new(name: &str) -> Self {
        Self { sortable: sortable_text(name), name: name.to_owned() }
    }
    /// For titles, which sort without an English article at their start.
    pub(crate) fn of_title(title: &str) -> Self {
        Self { sortable: title_sort_key(title), name: title.to_owned() }
    }
}
impl Ord for NameKey {
    fn cmp(&self, other: &Self) -> Ordering {
        compare_natural(&self.sortable, &other.sortable).then_with(|| self.name.cmp(&other.name))
    }
}
impl PartialOrd for NameKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Each name once, in alphabetical order.
pub(crate) fn sorted_names<'a>(names: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let names: HashSet<&String> = names.into_iter().collect();
    let mut names: Vec<_> = names.into_iter().cloned().collect();
    names.sort_by_cached_key(|name| NameKey::new(name));
    names
}

fn sorted_ids(names: HashMap<String, String>, key: impl Fn(&str) -> NameKey) -> Vec<String> {
    let mut all: Vec<_> = names.into_iter().map(|(id, name)| (key(&name), id)).collect();
    all.sort_unstable();
    all.into_iter().map(|(_, id)| id).collect()
}
/// The ids in the alphabetical order of their names, for lists that only the apps know.
#[uniffi::export]
pub fn ids_by_name(names: HashMap<String, String>) -> Vec<String> {
    sorted_ids(names, NameKey::new)
}
/// The ids of series in the alphabetical order of their titles.
#[uniffi::export]
pub fn ids_by_title(titles: HashMap<String, String>) -> Vec<String> {
    sorted_ids(titles, NameKey::of_title)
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
        // Distances only grow from here, and swapped letters add one to those of the previous row.
        if current.iter().all(|distance| *distance > max_typos) && previous.iter().all(|distance| *distance >= max_typos) {
            return false;
        }
        before_previous = std::mem::replace(&mut previous, current);
    }
    false
}

/// Removes punctuation, because titles such as "Re:Zero" or "Dr. STONE" are usually typed without it.
fn without_punctuation(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect()
}

/// What the search looks at: the titles and notes of each entry, and its authors, genres and facets, all normalized. By the id of the entry.
pub(crate) type SearchableTexts<'a> = HashMap<&'a str, (String, String)>;

pub(crate) fn searchable_texts<'a>(entries: &'a [LibraryEntry], notes: &HashMap<String, String>) -> SearchableTexts<'a> {
    entries.iter().map(|e| {
        let titles = std::iter::once(&e.item.title).chain(&e.item.other_titles).chain(notes_of(e, notes)).map(|t| normalize_text(t)).collect::<Vec<_>>().join("\n");
        let tags = e.item.genres.iter().chain(&e.item.authors).chain(e.item.facets.values()).map(|t| normalize_text(t)).collect::<Vec<_>>().join("\n");
        // Titles with and without punctuation, because "spider man" and "spiderman" both mean "Spider-Man".
        let bare_titles = without_punctuation(&titles);
        (e.item.id.as_str(), (if bare_titles == titles { titles } else { format!("{titles}\n{bare_titles}") }, tags))
    }).collect()
}

/// Keeps the entries that have all words of `text` in their titles, authors, genres, facets or notes, in any order. A word after a minus
/// excludes entries. Typos are allowed if nothing matches exactly.
pub(crate) fn retain_matches(entries: &mut Vec<&LibraryEntry>, text: &str, texts: &SearchableTexts) {
    let text = normalize_text(text);
    let (excluded, wanted): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|w| w.len() > 1 && w.starts_with('-'));
    if wanted.is_empty() && excluded.is_empty() {
        return;
    }
    let searchable: Vec<&(String, String)> = entries.iter().map(|e| &texts[e.item.id.as_str()]).collect();
    fn words(text: &str) -> impl Iterator<Item = &str> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
    }
    let contains_word = |(titles, tags): &(String, String), word: &str| {
        let bare_word = without_punctuation(word);
        titles.contains(word) || !bare_word.is_empty() && titles.contains(&bare_word) || words(tags).any(|w| w.starts_with(word))
    };
    let contains_similar_word = |(titles, _): &(String, String), word: &str| {
        let word: Vec<char> = word.chars().collect();
        word.len() > 3 && words(titles).any(|w| is_fuzzy_prefix(&word, &w.chars().collect::<Vec<_>>()))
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
    let mut matches = matches.into_iter().zip(searchable).map(|(matches, entry)| matches && !excluded.iter().any(|w| contains_word(entry, &w[1..])));
    entries.retain(|_| matches.next() == Some(true));
}

fn notes_of<'a>(entry: &'a LibraryEntry, notes: &'a HashMap<String, String>) -> impl Iterator<Item = &'a String> {
    entry.all_ids().filter_map(|id| notes.get(id))
}

/// The title without an English article at its start, for `compare_natural`.
fn title_sort_key(title: &str) -> String {
    let title = sortable_text(title);
    match ["the ", "a ", "an "].iter().find_map(|article| title.strip_prefix(article)) {
        Some(rest) if !rest.trim().is_empty() => rest.to_owned(),
        _ => title,
    }
}

pub(crate) fn sort_entries(entries: &mut [&LibraryEntry], order: &ShelfOrder, positions: &LibraryPositions) {
    let titles: HashMap<&str, String> = entries.iter().map(|e| (e.item.id.as_str(), title_sort_key(&e.item.title))).collect();
    let average_score = |e: &LibraryEntry| e.item.score.as_deref().and_then(parse_average_score).unwrap_or(0.0);
    let latest_chapter = |e: &LibraryEntry| e.latest_position().unwrap_or(0.0);
    // The same all day, so that nothing moves while the user looks at the library.
    let day = now() / 86_400;
    let random_position = |e: &LibraryEntry| {
        let mut hasher = DefaultHasher::new();
        (day, &e.item.id).hash(&mut hasher);
        hasher.finish()
    };
    // ISO 8601 dates sort as text.
    entries.sort_by(|a, b| {
        let by_sort = match order.sort {
            LibrarySort::Updated => b.updated_at.cmp(&a.updated_at),
            LibrarySort::Read => b.read_at.cmp(&a.read_at),
            LibrarySort::Added => b.added_at.cmp(&a.added_at),
            LibrarySort::Released => b.item.updated_at.cmp(&a.item.updated_at),
            LibrarySort::Unread => b.unread_count.cmp(&a.unread_count),
            LibrarySort::Score => b.tracking.score.unwrap_or(0.0).total_cmp(&a.tracking.score.unwrap_or(0.0)),
            LibrarySort::AverageScore => average_score(b).total_cmp(&average_score(a)),
            LibrarySort::ChapterCount => latest_chapter(b).total_cmp(&latest_chapter(a)),
            LibrarySort::ReadFraction => b.progress.unwrap_or(0.0).total_cmp(&a.progress.unwrap_or(0.0)),
            LibrarySort::Random => random_position(a).cmp(&random_position(b)),
            LibrarySort::Title => Ordering::Equal,
            LibrarySort::Manual => positions.manual_position(a).cmp(&positions.manual_position(b)),
        };
        let title = |e: &LibraryEntry| titles[e.item.id.as_str()].as_str();
        by_sort.then_with(|| compare_natural(title(a), title(b))).then_with(|| a.item.id.cmp(&b.item.id))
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
    // The new entries that follow each known one, or that come before all of them.
    let (mut following, mut last_known): (HashMap<Option<&str>, Vec<&LibraryEntry>>, _) = (HashMap::new(), None);
    for &entry in sorted.iter() {
        if position(entry).is_some() { last_known = Some(entry.item.id.as_str()) } else { following.entry(last_known).or_default().push(entry) }
    }
    let first = following.remove(&None).unwrap_or_default();
    *sorted = first.into_iter().chain(known.into_iter().flat_map(|e| std::iter::once(e).chain(following.remove(&Some(e.item.id.as_str())).unwrap_or_default()))).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::with_language;

    #[test]
    fn search_ignores_punctuation() {
        let entry = |title: &str| serde_json::from_value::<LibraryEntry>(serde_json::json!({ "item": { "id": title, "title": title }, "tracking": { "status": "reading" } })).unwrap();
        let all = ["Re:Zero", "Dr. STONE", "One Piece", "Spider-Man", "Zeroth"].map(entry);
        for (text, found) in [("rezero", "Re:Zero"), ("re zero", "Re:Zero"), ("re:zero", "Re:Zero"), ("dr stone", "Dr. STONE"), ("onepiece", "One Piece"), ("spiderman", "Spider-Man"), ("spider - man", "Spider-Man"), ("?", "")] {
            let mut shown = all.iter().collect();
            retain_matches(&mut shown, text, &searchable_texts(&all, &HashMap::new()));
            assert_eq!(shown.iter().map(|e| e.item.id.as_str()).collect::<String>(), found, "{text}");
        }
    }

    #[test]
    fn search_finds_authors() {
        let entry = |title: &str, authors: &[&str]| serde_json::from_value::<LibraryEntry>(serde_json::json!({ "item": { "id": title, "title": title, "authors": authors }, "tracking": { "status": "reading" } })).unwrap();
        let all = [entry("Harbor", &["Marta Šimek", "Jon Ode"]), entry("Marble", &["Ana Lind"]), entry("Lindworm", &[])];
        for (text, found) in [("simek", "Harbor"), ("marta harbor", "Harbor"), ("lind", "MarbleLindworm"), ("lind -ana", "Lindworm"), ("ode", "Harbor")] {
            let mut shown = all.iter().collect();
            retain_matches(&mut shown, text, &searchable_texts(&all, &HashMap::new()));
            assert_eq!(shown.iter().map(|e| e.item.id.as_str()).collect::<String>(), found, "{text}");
        }
    }

    #[test]
    fn series_sort_by_average_score_and_length() {
        let entry = |title: &str, score: Option<&str>, chapter: Option<&str>| {
            serde_json::from_value::<LibraryEntry>(serde_json::json!({ "item": { "id": title, "title": title, "score": score, "chapter": chapter }, "tracking": { "status": "reading" } })).unwrap()
        };
        let all = [entry("A", Some("7.9"), Some("12")), entry("B", None, Some("101.5")), entry("C", Some("81%"), None), entry("D", Some("7.9"), Some("9"))];
        let sorted = |sort| {
            let mut shown: Vec<_> = all.iter().collect();
            sort_entries(&mut shown, &ShelfOrder { sort, ..Default::default() }, &LibraryPositions::default());
            shown.iter().map(|e| e.item.id.as_str()).collect::<String>()
        };
        assert_eq!((sorted(LibrarySort::AverageScore), sorted(LibrarySort::ChapterCount)), ("CADB".into(), "BADC".into()));
    }

    #[test]
    fn titles_sort_naturally() {
        let mut titles = ["Part 10", "part 2", "Élan", "The Quiet", "Zebra", "Eland", "Part 002b", "A", " Oak"];
        titles.sort_by_cached_key(|title| NameKey::of_title(title));
        assert_eq!(titles, ["A", "Élan", "Eland", " Oak", "part 2", "Part 002b", "Part 10", "The Quiet", "Zebra"]);
    }

    #[test]
    fn names_sort_as_in_the_alphabet_of_each_language() {
        for (language, sorted) in [
            ("uk", "Вовк|гора|гриб|ґава|Дім|екран|ера|єдність|жах|зима|икати|Інше|історія|їжак|йога|Кіт|Щит|юність|Яблуко"),
            ("ru", "ежик|Ёлка|ель|жизнь|иней|Йога|кот|объект|Эхо"),
            ("pl", "azyl|ąb|bal|cud|Ćma|dom|echo|ęsi|lew|Łódź|łza|mak|noc|Ńa|oko|ósmy|rok|sen|Śnieg|tom|zupa|źle|Żaba|żuk"),
            ("es", "Acción|África|árbol|Ciencia|época|Nube|ñandú|oro|último|uno"),
            ("fr", "cœur|Cor|côté|coucou|eau vive|École|écran"),
            ("de", "Ärger|Arm|Fuß|Fussel|Öl|Omen|Über|Ufer"),
            ("it", "città|Civetta|Eco|perché|Perla|più|poi"),
            ("pt-BR", "açaí|Ação|ação e|Avó|avô|Coração|corvo|Época|Índio|inverno"),
            ("en", "Æon|Łódź|Loki|lost|Naïve|Nana|øre|Orient|Zoo|Ґава|Дім"),
            ("ja", "あめ|イヌ|うみ|ガラス|きつね|ﾈｺ|はな|ワン"),
            ("ko", "가나|각|나비|다리|하늘"),
        ] {
            let sorted: Vec<String> = sorted.split('|').map(str::to_owned).collect();
            with_language(Some(language), || {
                assert_eq!(sorted_names(sorted.iter().rev()), sorted);
                // Files and some sites write an accent as a character of its own.
                let decomposed: Vec<String> = sorted.iter().map(|name| name.nfd().collect()).collect();
                assert_eq!(sorted_names(decomposed.iter().rev()), decomposed);
            });
        }
    }

    #[test]
    fn ids_follow_their_names() {
        let names = HashMap::from([("1", "The Oak"), ("2", " Éclair"), ("3", "pine"), ("4", "Pine")].map(|(id, name)| (id.to_owned(), name.to_owned())));
        assert_eq!((ids_by_name(names.clone()).concat(), ids_by_title(names).concat()), ("2431".into(), "2143".into()));
    }

    /// `cargo test --release -p vendetta-core --lib times_of_sorting -- --ignored --nocapture`
    #[test]
    #[ignore = "prints times"]
    fn times_of_sorting_titles() {
        for words in [["Lantern", "The Quiet", "Harbor", "winter"], ["Ліхтар", "тиха", "Гавань", "зима"], ["Łódź", "cœur", "Été", "ñandú"], ["灯台", "ガラス", "あめ", "冬"]] {
            let titles: Vec<String> = (0..10_000).map(|n| format!("{} {} {}", words[n % 4], words[n / 4 % 4], n * 7919 % 10_000)).collect();
            for (what, key) in [("search text", (|t| normalize_text(t)) as fn(&str) -> String), ("title key", title_sort_key)] {
                let mut times: Vec<_> = (0..21).map(|_| {
                    let start = std::time::Instant::now();
                    let mut all: Vec<_> = titles.iter().map(|title| key(title)).collect();
                    all.sort_by(|a, b| compare_natural(a, b));
                    start.elapsed().as_secs_f64() * 1000.0
                }).collect();
                times.sort_by(f64::total_cmp);
                println!("10,000 titles like {:?} by {what}: {:.1} ms", titles[1], times[10]);
            }
        }
    }

    #[test]
    fn punctuation_variants_are_equal() {
        assert_eq!(normalize_punctuation("Don’t “Go” – Now\u{3000}Then"), "Don't \"Go\" - Now Then");
        assert_eq!(normalize_text("Don’t"), normalize_text("DON'T"));
    }

    #[test]
    fn typos_are_found_wherever_they_are() {
        let is_similar = |word: &str, text: &str| is_fuzzy_prefix(&word.chars().collect::<Vec<_>>(), &text.chars().collect::<Vec<_>>());
        for text in ["lantern", "lanterns", "lnatern", "antern", "xlantern", "lamtern", "lantren", "lantenr"] {
            assert!(is_similar("lantern", text), "{text}");
        }
        assert!(is_similar("skyscraper", "skysrcaper") && is_similar("skyscraper", "syscrapre"));
        assert!(!is_similar("lantern", "winter") && !is_similar("lantern", "natlern") && !is_similar("lan", "lam"));
    }
}
