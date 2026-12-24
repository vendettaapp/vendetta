//! Goes on reading a series from anywhere, without its page.

use crate::model::{Component, SeriesInfo, SeriesPage};
use crate::series::chapters::Chapter;
use crate::sources::SourceLink;
use crate::{ChapterFilter, Result, Vendetta};

/// What the reader needs to open.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Continuation {
    pub info: SeriesInfo,
    /// Newest first, without hidden groups.
    pub chapters: Vec<Chapter>,
    pub links: Vec<SourceLink>,
    pub chapter: Chapter,
}

/// How long a list of chapters is new enough to start from.
const FRESH_SECONDS: i64 = 600;

#[uniffi::export]
impl Vendetta {
    /// The one to show of the languages a series has.
    pub fn chapter_language(&self, languages: Vec<String>) -> Result<String> {
        let own = self.app_options()?.chapter_language;
        let device = self.locale.split(['-', '_']).next().unwrap_or("en").to_owned();
        Ok([own, device, "en".to_owned()].into_iter().find(|l| languages.contains(l)).or_else(|| languages.first().cloned()).unwrap_or_else(|| "en".to_owned()))
    }
    /// Series that can be read, because a source is linked.
    pub fn linked_series(&self, tracker: String) -> Result<Vec<String>> {
        Ok(self.linked(&tracker)?.into_keys().collect())
    }
    /// Where reading goes on. Nothing when all was read or no source is linked.
    pub async fn continue_reading(&self, tracker: String, series: String) -> Result<Option<Continuation>> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        if links.is_empty() {
            return Ok(None);
        }
        // What it needs of the page hardly ever changes.
        let SeriesPage { info, page } = match self.cached_series(tracker.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => self.series(tracker.clone(), series.clone()).await?,
        };
        let languages = page.sections.into_iter().find_map(|s| match s.component {
            Some(Component::Chapters(c)) => Some(c.languages),
            _ => None,
        });
        let language = self.chapter_language(languages.unwrap_or_default())?;
        let chapters = match self.cached_chapters(tracker.clone(), series.clone(), language.clone()) {
            Some(cached) if cached.age_seconds < FRESH_SECONDS => cached.value,
            cached => match (self.chapters(tracker.clone(), series.clone(), language).await, cached) {
                (Ok(new), _) => new,
                (Err(_), Some(old)) => old.value,
                (Err(e), None) => return Err(e),
            },
        };
        let view = self.chapter_view(tracker, series, chapters.clone(), ChapterFilter::All)?;
        let find = |id: &String| chapters.iter().find(|c| &c.id == id).cloned();
        let Some(chapter) = view.resume.and_then(|r| find(&r.id)) else { return Ok(None) };
        Ok(Some(Continuation { info, chapters: view.readable.iter().filter_map(find).collect(), links, chapter }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures::executor::block_on;
    use serde_json::json;

    #[test]
    fn goes_on_after_the_last_chapter() {
        let (fixture, t, a) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let keep = |key: String, value: serde_json::Value| core.store.cache_page("test", &key, &value.to_string()).unwrap();
        let list = json!({ "type": "chapterList", "series": "a", "languages": ["fr", "en"] });
        let page = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [{ "id": "c", "component": list }] } });
        keep(core.cache_key("test", "series", &("a",)).unwrap(), page);
        let uploads = json!({ "uploads": [{ "id": "2", "number": "2" }, { "id": "1", "number": "1" }] });
        keep(core.cache_key("test", "chapters", &("a", "en")).unwrap(), uploads);

        let next = || block_on(core.continue_reading(t(), a())).unwrap();
        assert_eq!(next(), None, "nothing to read it with");
        let link = SourceLink { source: "s".into(), source_name: "S".into(), manga: "m".into(), title: "A".into(), cover: None, detail: None, place: Default::default() };
        core.link_source(t(), a(), link).unwrap();
        assert_eq!(core.linked_series(t()).unwrap(), ["a"]);
        assert_eq!(next().unwrap().chapter.id, "c1");
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.read_up_to(t(), item, next().unwrap().chapter).unwrap();
        assert_eq!(next().unwrap().chapter.id, "c2");
    }
}
