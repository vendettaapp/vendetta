//! The texts of the app in the chosen language. They are written in `texts/*.toml`, see docs/TEXTS.md.

pub(crate) mod t;

use std::cell::Cell;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::library::text_search::NameKey;

/// The index of a text in every table. `to_string` returns it in the current language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Text(pub(crate) usize);

/// The index of the current language in the tables. English is the first.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// Separates the plural forms of a text.
const FORM_SEPARATOR: char = '\u{1f}';

thread_local! {
    /// Replaces the current language on this thread, see `with_language`.
    static LANGUAGE_OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
}

fn current_table() -> &'static (&'static str, [&'static str; t::COUNT]) {
    &t::TABLES[LANGUAGE_OVERRIDE.get().unwrap_or_else(|| CURRENT.load(Ordering::Relaxed))]
}
/// The tag of the language that the texts are in now.
pub(crate) fn current_language_tag() -> &'static str {
    current_table().0
}
/// Runs `build` with all texts in another language, or in the current one if the app isn't translated into it.
pub(crate) fn with_language<T>(tag: Option<&str>, build: impl FnOnce() -> T) -> T {
    let before = LANGUAGE_OVERRIDE.replace(tag.and_then(|tag| t::TABLES.iter().position(|(language, _)| *language == tag)));
    let result = build();
    LANGUAGE_OVERRIDE.set(before);
    result
}

impl Text {
    pub(crate) fn get(self) -> &'static str {
        current_table().1[self.0]
    }
    /// The English text, so that searches find it in every language.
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

/// Puts sentences after each other, without a space in Japanese and Chinese.
pub(crate) fn join_sentences(all: impl IntoIterator<Item = Option<String>>) -> String {
    let space = if matches!(current_language_tag(), "ja" | "zh-Hans" | "zh-Hant") { "" } else { " " };
    all.into_iter().flatten().collect::<Vec<_>>().join(space)
}

pub(crate) fn fill(text: usize, count: Option<u64>, values: &[(&str, &dyn Display)]) -> String {
    let (language, table) = current_table();
    fill_template(language, table[text], count, values)
}
fn fill_template(language: &str, text: &str, count: Option<u64>, values: &[(&str, &dyn Display)]) -> String {
    let text = match count {
        Some(n) => text.split(FORM_SEPARATOR).nth(form_index(language, n)).unwrap_or(text),
        None => text,
    };
    let mut full = String::with_capacity(text.len() + 16);
    let mut rest = text;
    // Replaced in one pass, because a value such as a title can contain braces too.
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

/// The index of the plural form for a number. The forms are in the order of `FORMS` in scripts/texts.ts.
fn form_index(language: &str, n: u64) -> usize {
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

/// The index of the language that is closest to a tag such as "zh-TW". Falls back to English.
fn closest_language(tag: &str) -> usize {
    let tag = tag.replace('_', "-").to_lowercase();
    let mut parts = tag.split('-');
    let wanted = match parts.next().unwrap_or("en") {
        "zh" => if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) { "zh-Hant" } else { "zh-Hans" },
        "pt" => "pt-BR",
        other => other,
    };
    t::TABLES.iter().position(|(language, _)| *language == wanted).unwrap_or(0)
}
pub(crate) fn set_language(tag: &str) {
    // Tests run in parallel and compare with English texts.
    if !cfg!(test) {
        CURRENT.store(closest_language(tag), Ordering::Relaxed);
    }
}
pub(crate) fn is_supported(tag: &str) -> bool {
    t::TABLES.iter().any(|(language, _)| *language == tag)
}
/// The tag and the native name of each language, sorted by name after English.
pub(crate) fn languages() -> Vec<(&'static str, &'static str)> {
    let index = t::app::LANGUAGE_NAME.0;
    let mut all: Vec<_> = t::TABLES.iter().map(|(language, table)| (*language, table[index])).collect();
    all[1..].sort_by_cached_key(|(_, name)| NameKey::new(name));
    all
}

/// The tag of the current language, such as "uk".
#[uniffi::export]
pub fn current_language() -> String {
    current_language_tag().to_owned()
}
/// All texts, in the order of the names in `T`. Plural forms are separated by U+001F.
#[uniffi::export]
pub fn localized_texts() -> Vec<String> {
    current_table().1.iter().map(|t| (*t).to_owned()).collect()
}
/// The index of the plural form for a number.
#[uniffi::export]
pub fn plural_form(count: u64) -> u32 {
    form_index(current_table().0, count) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_choose_their_form() {
        let forms = |language, all: &[u64]| all.iter().map(|n| form_index(language, *n)).collect::<Vec<_>>();
        assert_eq!(forms("uk", &[1, 2, 5, 11, 12, 21, 22, 25, 111, 0]), [0, 1, 2, 2, 2, 0, 1, 2, 2, 2]);
        assert_eq!(forms("pl", &[1, 2, 5, 12, 21, 22]), [0, 1, 2, 2, 2, 1]);
        assert_eq!(forms("en", &[0, 1, 2]), [1, 0, 1]);
        assert_eq!(forms("fr", &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(forms("ja", &[1, 7]), [0, 0]);
    }

    #[test]
    fn values_go_in_once() {
        assert_eq!(fill_template("en", "{count} chapter\u{1f}{count} chapters of {name}", Some(3), &[("count", &3), ("name", &"{count}")]), "3 chapters of {count}");
        assert_eq!(fill_template("en", "{who} {", None, &[]), "{who} {");
    }

    #[test]
    fn devices_get_the_closest_language() {
        for (tag, language) in [("en-GB", "en"), ("sv-SE", "en"), ("", "en")] {
            assert_eq!(t::TABLES[closest_language(tag)].0, language, "{tag}");
        }
        for (tag, language) in [("zh-Hant-TW", "zh-Hant"), ("zh_HK", "zh-Hant"), ("zh-CN", "zh-Hans"), ("pt-PT", "pt-BR"), ("uk-UA", "uk")] {
            if is_supported(language) {
                assert_eq!(t::TABLES[closest_language(tag)].0, language, "{tag}");
            }
        }
    }
}
