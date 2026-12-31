//! Continues a series from anywhere in the app, without opening its page.

use serde::{Deserialize, Serialize};

use crate::awaited::run_awaited;
use crate::library::history::ChapterProgress;
use crate::model::{Component, SeriesInfo, SeriesItem, SeriesPage};
use crate::series::chapters::Chapter;
use crate::sources::SourceLink;
use crate::store::{PAGE_FRESH_SECONDS, now};
use crate::{Result, Vendetta};

/// Everything that is needed to open the reader.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingContinuation {
    pub info: SeriesInfo,
    /// All chapters except those of hidden groups, newest first.
    pub chapters: Vec<Chapter>,
    pub links: Vec<SourceLink>,
    pub chapter: Chapter,
    /// Whether the chapter list is outdated and should be loaded again while the reader is open.
    pub is_stale: bool,
}

/// The chapter that was open when the user left the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct InterruptedChapter {
    pub tracker: String,
    pub item: SeriesItem,
    /// `None` if the chapter was read to the end.
    pub chapter: Option<String>,
}

const INTERRUPTED_KEY: &str = "open-chapter";
/// After this time, the chapter isn't opened again.
const MAX_INTERRUPTED_AGE_SECONDS: i64 = 7 * 86_400;

#[uniffi::export]
impl Vendetta {
    /// The language to show, out of those that a series has chapters in: the one chosen for the series, for all series, or that of the device.
    pub fn chapter_language(&self, tracker: String, series: String, languages: Vec<String>) -> Result<String> {
        let preferred = self.preferred_chapter_languages(tracker, series)?;
        Ok(preferred.into_iter().find(|language| languages.contains(language)).or_else(|| languages.first().cloned()).unwrap_or_else(|| "en".to_owned()))
    }
    /// The series that have a linked source and can be read.
    pub fn series_with_sources(&self, tracker: String) -> Result<Vec<String>> {
        Ok(self.source_names_by_series(&tracker)?.into_keys().collect())
    }
    /// Saves the open chapter when the user leaves the app, because the system may end the app in the background. `None` if no chapter is
    /// open or if reading it is private.
    pub fn save_open_chapter(&self, chapter: Option<InterruptedChapter>) -> Result<()> {
        let result = self.store_open_chapter(chapter);
        self.store.restart_log();
        result
    }
    /// Returns the chapter that was open when the system ended the app. It is only returned once, so that a chapter that crashes the app
    /// isn't opened again and again.
    pub fn take_open_chapter(&self) -> Result<Option<InterruptedChapter>> {
        self.take_interrupted_chapter_at(now())
    }
    /// Finds the next chapter to read, or `chapter` if it is in the list. `None` if everything was read or no source is linked. With
    /// `is_quick`, an outdated list is used if the pages are on this device, because the user is waiting.
    pub async fn continue_reading(&self, tracker: String, series: String, chapter: Option<String>, is_quick: bool) -> Result<Option<ReadingContinuation>> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        if links.is_empty() {
            return Ok(None);
        }
        // The languages on the page hardly ever change, so a cached page is good enough.
        let SeriesPage { info, page } = match self.cached_series(tracker.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => run_awaited(is_quick, self.load_series(tracker.clone(), series.clone())).await?,
        };
        let languages = page.sections.into_iter().find_map(|section| match section.component {
            Some(Component::Chapters(chapters)) => Some(chapters.languages),
            _ => None,
        });
        let language = self.chapter_language(tracker.clone(), series.clone(), languages.unwrap_or_default())?;
        let cached = self.cached_chapters_with_age(tracker.clone(), series.clone(), &language);
        if is_quick
            && let Some((outdated, _)) = cached.as_ref().filter(|(_, age)| *age >= PAGE_FRESH_SECONDS)
            && let Some(next) = self.continuation_for(&tracker, &series, info.clone(), outdated.clone(), links.clone(), chapter.clone(), true)?
            && self.offline_chapter(tracker.clone(), series.clone(), next.chapter.id.clone(), links.clone(), None, false)?.is_some()
        {
            return Ok(Some(next));
        }
        let chapters = match cached {
            Some((chapters, age)) if age < PAGE_FRESH_SECONDS => chapters,
            cached => match (run_awaited(is_quick, self.load_chapters(tracker.clone(), series.clone(), language)).await, cached) {
                (Ok(chapters), _) => chapters,
                (Err(_), Some((outdated, _))) => outdated,
                (Err(e), None) => return Err(e),
            },
        };
        self.continuation_for(&tracker, &series, info, chapters, links, chapter, false)
    }
}

impl Vendetta {
    pub(crate) fn preferred_chapter_languages(&self, tracker: String, series: String) -> Result<[String; 4]> {
        let (of_series, chosen) = (self.series_options(tracker, series)?.chapter_language, self.app_options()?.chapter_language);
        let system_language = self.locale.split(['-', '_']).next().unwrap_or("en").to_owned();
        Ok([of_series, chosen, system_language, "en".to_owned()])
    }
    fn store_open_chapter(&self, chapter: Option<InterruptedChapter>) -> Result<()> {
        let Some(mut interrupted) = chapter else { return self.store.set_setting(INTERRUPTED_KEY, None) };
        let is_finished = |progress: &ChapterProgress| Some(&progress.chapter) == interrupted.chapter.as_ref() && progress.is_finished && progress.page + 1 >= progress.page_count;
        if self.series_history(interrupted.tracker.clone(), interrupted.item.id.clone())?.iter().any(is_finished) {
            interrupted.chapter = None;
        }
        self.store_json(INTERRUPTED_KEY, &(now(), interrupted))
    }
    fn continuation_for(&self, tracker: &str, series: &str, info: SeriesInfo, chapters: Vec<Chapter>, links: Vec<SourceLink>, chapter: Option<String>, is_stale: bool) -> Result<Option<ReadingContinuation>> {
        let options = self.chapter_list_options(tracker.to_owned(), series.to_owned())?;
        let list = self.chapter_list(tracker.to_owned(), series.to_owned(), chapters.clone(), options)?;
        let find = |id: &String| chapters.iter().find(|chapter| &chapter.id == id).cloned();
        let requested = chapter.filter(|id| list.readable_ids.contains(id)).as_ref().and_then(find);
        let Some(chapter) = requested.or_else(|| list.resume.and_then(|resume| find(&resume.id))) else { return Ok(None) };
        Ok(Some(ReadingContinuation { info, chapters: list.readable_ids.iter().filter_map(find).collect(), links, chapter, is_stale }))
    }
    fn take_interrupted_chapter_at(&self, now: i64) -> Result<Option<InterruptedChapter>> {
        let Some(text) = self.store.setting(INTERRUPTED_KEY)? else { return Ok(None) };
        self.store.set_setting(INTERRUPTED_KEY, None)?;
        // Another version of the app may have stored it in a different format.
        let interrupted: Option<(i64, InterruptedChapter)> = serde_json::from_str(&text).ok();
        Ok(interrupted.filter(|(saved_at, _)| now - saved_at < MAX_INTERRUPTED_AGE_SECONDS).map(|(_, interrupted)| interrupted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures::executor::block_on;
    use serde_json::json;

    #[test]
    fn continue_reading_opens_the_next_chapter() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let cache = |key: String, value: serde_json::Value| core.store.cache_page("test", &key, &value.to_string()).unwrap();
        let list = json!({ "type": "chapterList", "series": "a", "languages": ["fr", "en"] });
        let page = json!({ "info": { "id": "a", "title": "A" }, "page": { "sections": [{ "id": "c", "component": list }] } });
        cache(core.cache_key("test", "series", &("a",)).unwrap(), page);
        let uploads = json!({ "uploads": [{ "id": "2", "number": "2" }, { "id": "1", "number": "1" }] });
        cache(core.cache_key("test", "chapters", &("a", "en")).unwrap(), uploads);

        let continuation = || block_on(core.continue_reading(tracker(), series(), None, true)).unwrap();
        assert_eq!(continuation(), None, "no source is linked");
        let link = SourceLink { source: "s".into(), source_name: "S".into(), manga: "m".into(), title: "A".into(), cover: None, detail: None, backend: Default::default() };
        core.link_source(tracker(), series(), link.clone()).unwrap();
        assert_eq!(core.series_with_sources(tracker()).unwrap(), ["a"]);
        assert_eq!(continuation().unwrap().chapter.id, "c1");
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.mark_read_up_to(tracker(), item, continuation().unwrap().chapter).unwrap();
        assert_eq!(continuation().unwrap().chapter.id, "c2");
        let chapter_opened_for = |chapter: &str| block_on(core.continue_reading(tracker(), series(), Some(chapter.into()), true)).unwrap().unwrap().chapter.id;
        assert_eq!((chapter_opened_for("c1"), chapter_opened_for("gone")), ("c1".into(), "c2".into()));

        // After a day, it only starts without the network if the pages are on this device.
        core.store.backdate_cache(86_400);
        assert!(!continuation().unwrap().is_stale, "the list was loaded again");
        let stored_pages = json!({ "link": link, "source": { "id": "7", "name": "Chapter 2" }, "pages": ["https://site.example/1.png"] });
        core.store.cache_page("test", "kept/a/c2", &stored_pages.to_string()).unwrap();
        assert!(continuation().unwrap().is_stale);
    }

    #[test]
    fn an_interrupted_chapter_is_returned_once() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item: SeriesItem = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        let interrupted = |chapter: Option<&str>| InterruptedChapter { tracker: "test".into(), item: item.clone(), chapter: chapter.map(str::to_owned) };
        core.save_open_chapter(Some(interrupted(Some("c1")))).unwrap();
        let core = fixture.open();
        assert_eq!(core.take_open_chapter().unwrap(), Some(interrupted(Some("c1"))));
        assert_eq!(core.take_open_chapter().unwrap(), None);

        core.save_open_chapter(Some(interrupted(Some("c1")))).unwrap();
        assert_eq!(core.take_interrupted_chapter_at(now() + 8 * 86_400).unwrap(), None);
        core.save_open_chapter(Some(interrupted(Some("c1")))).unwrap();
        core.save_open_chapter(None).unwrap();
        assert_eq!(core.take_open_chapter().unwrap(), None);

        // A chapter that was read to its last page isn't opened again.
        let progress = |page: u32| serde_json::from_value(json!({ "chapter": "c1", "name": "1", "page": page, "offset": 0.0, "pages": 10, "finished": true, "read_at": 0 })).unwrap();
        for (page, chapter) in [(4, Some("c1")), (9, None)] {
            core.record_reading("test".into(), item.clone(), progress(page), 5).unwrap();
            core.save_open_chapter(Some(interrupted(Some("c1")))).unwrap();
            assert_eq!(core.take_open_chapter().unwrap(), Some(interrupted(chapter)), "page {page}");
        }
    }
}
