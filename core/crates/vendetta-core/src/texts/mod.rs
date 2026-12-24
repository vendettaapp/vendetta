//! What the app says, in the language that is chosen. The texts themselves are in `texts/*.toml`, see docs/TEXTS.md.

pub(crate) mod t;

use std::cell::Cell;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Its place in every table. `to_string` gives it in the current language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Text(pub(crate) usize);

/// The place of the language in the tables. English is the first.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// Between the forms of a text that depends on a number.
const NEXT: char = '\u{1f}';

thread_local! {
    /// The language of a page that has its own, while it is being made.
    static HERE: Cell<Option<usize>> = const { Cell::new(None) };
}

fn current() -> &'static (&'static str, [&'static str; t::COUNT]) {
    &t::TABLES[HERE.get().unwrap_or_else(|| CURRENT.load(Ordering::Relaxed))]
}
/// Says everything in `make` in this language, if it is one of ours.
pub(crate) fn speaking<T>(tag: Option<&str>, make: impl FnOnce() -> T) -> T {
    let before = HERE.replace(tag.and_then(|tag| t::TABLES.iter().position(|(language, _)| *language == tag)));
    let made = make();
    HERE.set(before);
    made
}

impl Text {
    pub(crate) fn get(self) -> &'static str {
        current().1[self.0]
    }
    /// For searches: whoever knows the English name finds it as well.
    pub(crate) fn english(self) -> &'static str {
        t::TABLES[0].1[self.0]
    }
}
impl Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.get())
    }
}
impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.get().to_owned()
    }
}

pub(crate) fn fill(text: usize, count: Option<u64>, values: &[(&str, &dyn Display)]) -> String {
    let (language, table) = current();
    fill_in(language, table[text], count, values)
}
fn fill_in(language: &str, text: &str, count: Option<u64>, values: &[(&str, &dyn Display)]) -> String {
    let text = match count {
        Some(n) => text.split(NEXT).nth(form(language, n)).unwrap_or(text),
        None => text,
    };
    let mut full = String::with_capacity(text.len() + 16);
    let mut rest = text;
    // In one go, because a title may have braces as well.
    while let Some(start) = rest.find('{') {
        full.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else { break };
        match values.iter().find(|(name, _)| *name == &rest[1..end]) {
            Some((_, value)) => full.push_str(&value.to_string()),
            None => full.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    full.push_str(rest);
    full
}

/// Which form of a noun goes with a number: one, few or many. The order is that of `FORMS` in scripts/texts.ts.
fn form(language: &str, n: u64) -> usize {
    let (ones, tens) = (n % 10, n % 100);
    let is_few = (2..=4).contains(&ones) && !(12..=14).contains(&tens);
    match language {
        "ja" | "ko" | "zh-Hans" | "zh-Hant" => 0,
        "fr" | "pt-BR" => usize::from(n > 1),
        "ru" | "uk" if ones == 1 && tens != 11 => 0,
        "pl" if n == 1 => 0,
        "ru" | "uk" | "pl" => if is_few { 1 } else { 2 },
        _ => usize::from(n != 1),
    }
}

/// The one of ours that is closest to a tag such as "zh-TW". English when there is none.
fn closest(tag: &str) -> usize {
    let tag = tag.replace('_', "-").to_lowercase();
    let mut parts = tag.split('-');
    let wanted = match parts.next().unwrap_or("en") {
        "zh" => if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) { "zh-Hant" } else { "zh-Hans" },
        "pt" => "pt-BR",
        other => other,
    };
    t::TABLES.iter().position(|(language, _)| *language == wanted).unwrap_or(0)
}
pub(crate) fn speak(tag: &str) {
    // Tests run next to each other, and compare with English.
    if !cfg!(test) {
        CURRENT.store(closest(tag), Ordering::Relaxed);
    }
}
pub(crate) fn is_known(tag: &str) -> bool {
    t::TABLES.iter().any(|(language, _)| *language == tag)
}
/// Each in its own words, so that everyone finds theirs.
pub(crate) fn languages() -> Vec<(&'static str, &'static str)> {
    let index = t::app::LANGUAGE_NAME.0;
    let mut all: Vec<_> = t::TABLES.iter().map(|(language, table)| (*language, table[index])).collect();
    all[1..].sort_by_key(|(_, name)| name.to_lowercase());
    all
}

/// The language that the app speaks right now, such as "uk".
#[uniffi::export]
pub fn spoken_language() -> String {
    current().0.to_owned()
}
/// All texts, in the order of the names in `T`. Those with forms for numbers have U+001F between them.
#[uniffi::export]
pub fn spoken_texts() -> Vec<String> {
    current().1.iter().map(|t| (*t).to_owned()).collect()
}
/// Which form goes with a number.
#[uniffi::export]
pub fn number_form(count: u64) -> u32 {
    form(current().0, count) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_choose_their_form() {
        let forms = |language, all: &[u64]| all.iter().map(|n| form(language, *n)).collect::<Vec<_>>();
        assert_eq!(forms("uk", &[1, 2, 5, 11, 12, 21, 22, 25, 111, 0]), [0, 1, 2, 2, 2, 0, 1, 2, 2, 2]);
        assert_eq!(forms("pl", &[1, 2, 5, 12, 21, 22]), [0, 1, 2, 2, 2, 1]);
        assert_eq!(forms("en", &[0, 1, 2]), [1, 0, 1]);
        assert_eq!(forms("fr", &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(forms("ja", &[1, 7]), [0, 0]);
    }

    #[test]
    fn values_go_in_once() {
        assert_eq!(fill_in("en", "{count} chapter\u{1f}{count} chapters of {name}", Some(3), &[("count", &3), ("name", &"{count}")]), "3 chapters of {count}");
        assert_eq!(fill_in("en", "{who} {", None, &[]), "{who} {");
    }

    #[test]
    fn devices_get_the_closest_language() {
        for (tag, language) in [("en-GB", "en"), ("sv-SE", "en"), ("", "en")] {
            assert_eq!(t::TABLES[closest(tag)].0, language, "{tag}");
        }
        for (tag, language) in [("zh-Hant-TW", "zh-Hant"), ("zh_HK", "zh-Hant"), ("zh-CN", "zh-Hans"), ("pt-PT", "pt-BR"), ("uk-UA", "uk")] {
            if is_known(language) {
                assert_eq!(t::TABLES[closest(tag)].0, language, "{tag}");
            }
        }
    }
}
