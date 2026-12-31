//! A short overview of a series, shown when the user holds it in a list.

use crate::model::{SeriesItem, split_spoilers};
use crate::series::chapter_tiles::number_as_date;
use crate::t;
use crate::{Result, Vendetta};
use super::form::SeriesAnswer;

/// The maximum length of the description.
const MAX_DESCRIPTION_CHARS: usize = 280;

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SeriesOverview {
    /// The reason why the series is in the list, such as "Because you read One and Two".
    pub reason: Option<String>,
    /// Facts, such as "Manhwa · Ongoing · Chapter 120".
    pub facts: Option<String>,
    pub score: Option<String>,
    pub genres: Option<String>,
    pub description: Option<String>,
    /// The list has no description and the series' page isn't cached, so `fetch_series_overview` finds more.
    pub is_partial: bool,
}

/// The beginning of the text on a single line, without spoilers.
fn excerpt(text: &str) -> Option<String> {
    let visible: String = split_spoilers(text.to_owned()).into_iter().filter(|part| !part.is_spoiler).map(|part| part.text).collect();
    let line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_DESCRIPTION_CHARS {
        return Some(line).filter(|line| !line.is_empty());
    }
    let beginning: String = line.chars().take(MAX_DESCRIPTION_CHARS).collect();
    // Some languages have no spaces. The text is then cut between any two characters.
    let end = beginning.rfind(' ').filter(|end| *end > beginning.len() / 2).unwrap_or(beginning.len());
    Some(beginning[..end].trim_end_matches([',', '.', ' ', '、', '。']).to_owned() + "…")
}

#[uniffi::export]
impl Vendetta {
    /// The summary of a series from its list item and its cached page, without the network.
    pub fn series_overview(&self, tracker: String, item: SeriesItem) -> SeriesOverview {
        let (tracker, item) = self.resolve_item(tracker, item);
        let cached = self.cached::<SeriesAnswer>(&tracker, "series", (&item.id,)).map(|(answer, _)| answer);
        let is_partial = cached.is_none() && item.description.is_none();
        let form = match cached {
            Some(SeriesAnswer::Form(form)) => Some(form),
            // A page made of components doesn't say which of them is the description or the score.
            Some(SeriesAnswer::Page(_)) | None => None,
        };
        let form = form.as_deref();
        let first_non_empty = |from_item: &Option<String>, from_page: Option<&String>| from_item.as_ref().or(from_page).filter(|text| !text.is_empty()).cloned();
        let status = item.status.or(form.and_then(|form| form.status)).map(|status| status.label());
        let chapter = first_non_empty(&item.chapter, form.and_then(|form| form.info.latest_chapter.as_ref())).map(|chapter| number_as_date(&chapter).unwrap_or_else(|| t::chapters::chapter(chapter)));
        let facts: Vec<_> = [first_non_empty(&item.kind, form.and_then(|form| form.kind.as_ref()).map(|kind| &kind.text)), status, chapter].into_iter().flatten().collect();
        let genres = if item.genres.is_empty() { form.map(|form| &form.info.genres) } else { Some(&item.genres) };
        let hides_ratings = self.app_options().is_ok_and(|options| options.hides_ratings);
        SeriesOverview {
            // The calendar's note is the chapter, which the facts name already.
            reason: item.note.clone().filter(|note| !note.is_empty() && item.chapter.as_ref() != Some(note)),
            facts: Some(facts.join(" · ")).filter(|facts| !facts.is_empty()),
            score: first_non_empty(&item.score, form.and_then(|form| form.score.as_ref()).map(|score| &score.value)).filter(|_| !hides_ratings),
            genres: genres.map(|genres| genres.iter().take(5).cloned().collect::<Vec<_>>().join(", ")).filter(|genres| !genres.is_empty()),
            description: item.description.as_deref().or(form.and_then(|form| form.description.as_deref())).and_then(excerpt),
            is_partial,
        }
    }

    /// Creates the overview after loading the series page, if it isn't cached.
    pub async fn fetch_series_overview(&self, tracker: String, item: SeriesItem) -> Result<SeriesOverview> {
        if self.series_overview(tracker.clone(), item.clone()).is_partial {
            let (tracker, item) = self.resolve_item(tracker.clone(), item.clone());
            self.fetch::<SeriesAnswer>(&tracker, "series", (&item.id,)).await?;
        }
        Ok(self.series_overview(tracker, item))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn the_overview_of_a_list_item_has_no_spoilers() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let overview_of = |value| core.series_overview("test".into(), serde_json::from_value(value).unwrap());
        assert_eq!(overview_of(json!({ "id": "a", "title": "A" })), SeriesOverview { is_partial: true, ..Default::default() });
        let suggested = overview_of(json!({ "id": "a", "title": "A", "note": "Because you read B" }));
        assert_eq!(suggested.reason.as_deref(), Some("Because you read B"));
        assert_eq!(overview_of(json!({ "id": "a", "title": "A", "note": "12", "chapter": "12" })).reason, None, "the facts name the chapter");
        let long = "The sea is wide. ".repeat(40);
        let complete = overview_of(json!({ "id": "a", "title": "A", "kind": "Manga", "status": "releasing", "chapter": "12", "genres": ["Drama", "Sea"], "score": "8.1", "description": format!("One\n\ntwo ||dies|| three. {long}") }));
        assert!(!complete.is_partial);
        assert_eq!((complete.facts.as_deref(), complete.genres.as_deref(), complete.score.as_deref()), (Some("Manga · Releasing · Chapter 12"), Some("Drama, Sea"), Some("8.1")));
        let text = complete.description.unwrap();
        assert!(text.starts_with("One two three. The sea") && text.ends_with('…') && text.chars().count() <= MAX_DESCRIPTION_CHARS + 1, "{text}");
        // Text without spaces is cut anywhere, but never within a character.
        assert_eq!(excerpt(&"海".repeat(400)).unwrap().chars().count(), MAX_DESCRIPTION_CHARS + 1);
    }

    #[test]
    fn a_cached_page_completes_the_overview() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let answer = json!({ "id": "a", "title": "A", "description": "Pirates.", "genres": ["Sea"], "score": { "value": "9" }, "kind": { "text": "Manga" } });
        core.cache_response("test", "series", ("a",), &answer).unwrap();
        let overview = core.series_overview("test".into(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() });
        assert_eq!(overview, SeriesOverview { reason: None, is_partial: false, facts: Some("Manga".into()), score: Some("9".into()), genres: Some("Sea".into()), description: Some("Pirates.".into()) });
    }
}
