//! Hides comments that contain certain words or are written by certain authors.

use super::{CommentSettings, SETTING};
use crate::model::{Comment, Component, SectionContent};
use crate::t;
use crate::{Result, Vendetta};

/// Which comments are hidden, for all providers.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommentFilters {
    /// Separated by commas.
    pub hidden_words: String,
    pub hidden_authors: Vec<String>,
}

#[uniffi::export]
impl Vendetta {
    pub fn comment_filters(&self) -> Result<CommentFilters> {
        let CommentSettings { hidden_words, hidden_authors, .. } = self.comment_settings()?;
        Ok(CommentFilters { hidden_words: hidden_words.join(", "), hidden_authors })
    }
    pub fn set_hidden_comment_words(&self, words: String) -> Result<()> {
        self.store_json(SETTING, &CommentSettings { hidden_words: split_words(words), ..self.comment_settings()? })
    }
    pub fn set_comment_author_hidden(&self, person: String, hidden: bool) -> Result<()> {
        let mut settings = self.comment_settings()?;
        settings.hidden_authors.retain(|a| *a != person);
        if hidden {
            settings.hidden_authors.push(person);
        }
        self.store_json(SETTING, &settings)
    }
}

impl Vendetta {
    /// Removes the hidden comments together with the replies to them.
    pub(crate) fn without_hidden_comments(&self, mut content: SectionContent) -> Result<SectionContent> {
        let CommentSettings { hidden_words, hidden_authors, .. } = self.comment_settings()?;
        let Component::Comments(set) = &mut content.component else { return Ok(content) };
        let hidden_words: Vec<_> = hidden_words.iter().map(|word| normalize(word)).collect();
        let is_hidden = |c: &Comment| {
            let text = normalize(&[c.title.as_deref().unwrap_or_default(), &c.text].join(" "));
            hidden_authors.contains(&c.author) || hidden_words.iter().any(|word| contains_word(&text, word))
        };
        let previous_count = set.items.len();
        // The depth of the last hidden comment. Deeper comments that follow it are replies to it.
        let mut hidden_depth = None;
        set.items.retain(|c| {
            if hidden_depth.is_none_or(|depth| c.depth <= depth) {
                hidden_depth = is_hidden(c).then_some(c.depth);
            }
            hidden_depth.is_none()
        });
        if set.items.is_empty() && previous_count > 0 && content.cursor.is_none() {
            set.note = Some(t::comments::ALL_HIDDEN.get().into());
        }
        Ok(content)
    }
}

/// Reads the words that the user typed, separated by commas.
#[uniffi::export]
pub fn split_words(text: String) -> Vec<String> {
    text.split([',', '、', '，', '\n']).map(|word| word.trim().to_owned()).filter(|word| !normalize(word).is_empty()).collect()
}

/// Lower case, with a space before and after every word, so that `contains` only finds whole words.
pub(crate) fn normalize(text: &str) -> String {
    let text = text.to_lowercase();
    let words: Vec<_> = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    if words.is_empty() { String::new() } else { format!(" {} ", words.join(" ")) }
}
/// Finds whole words only, except in languages that are written without spaces.
pub(crate) fn contains_word(text: &str, word: &str) -> bool {
    let uses_spaces = word.chars().all(|c| c < '\u{2e80}' || ('\u{ac00}'..='\u{d7a3}').contains(&c));
    text.contains(if uses_spaces { word } else { word.trim() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CommentSet;
    use crate::tests::Fixture;

    fn comment(author: &str, text: &str, depth: u32) -> Comment {
        serde_json::from_value(serde_json::json!({ "author": author, "text": text, "depth": depth })).unwrap()
    }

    #[test]
    fn hidden_comments_disappear_with_their_replies() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let comments = vec![comment("A", "What an ending!", 0), comment("B", "Yes", 1), comment("C", "Never-ending", 0), comment("D", "Bending", 0), comment("A", "Fine", 1), comment("E", "Same", 2), comment("F", "Me too", 1), comment("G", "最終回だ", 0)];
        let visible = |core: &Vendetta| {
            let content = SectionContent::new(Component::Comments(CommentSet { items: comments.clone(), ..Default::default() }), None);
            let Component::Comments(set) = core.without_hidden_comments(content).unwrap().component else { panic!() };
            (set.items.into_iter().map(|c| c.author).collect::<String>(), set.note.is_some())
        };
        assert_eq!(visible(&core).0, "ABCDAEFG");
        core.set_hidden_comment_words(" Ending,, 最終回".into()).unwrap();
        assert_eq!(core.comment_filters().unwrap().hidden_words, "Ending, 最終回");
        assert_eq!(visible(&core).0, "DAEF", "only the whole word");
        core.set_hidden_comment_words("...".into()).unwrap();
        core.set_comment_author_hidden("A".into(), true).unwrap();
        assert_eq!(visible(&core), ("CDFG".into(), false), "together with the replies");
        for author in ["C", "D", "G"] {
            core.set_comment_author_hidden(author.into(), true).unwrap();
        }
        assert_eq!(visible(&core), (String::new(), true));
        core.set_comments_enabled("talk".into(), super::super::CommentTarget::Series, false).unwrap();
        core.set_comment_author_hidden("A".into(), false).unwrap();
        assert_eq!((visible(&core).0.as_str(), core.comment_filters().unwrap().hidden_authors.len()), ("AB", 3), "changing one setting keeps the others");
    }
}
