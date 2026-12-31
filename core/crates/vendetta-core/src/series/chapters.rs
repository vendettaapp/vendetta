//! The chapters of a series as its tracker lists them. This needs neither an account nor a reading source.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, empty_section};
use crate::awaited::run_awaited;
use crate::browse::is_fresh;
use crate::demo::nameless;
use crate::all_sources::listed_ids::{ListedIds, with_listed_ids};
use crate::library::text_search::parse_number;
use crate::series::chapter_numbers::{correct_numbers, mark_ignored_gaps};
use crate::series::chapter_tiles::number_as_date;
use crate::model::{ChapterSet, Choice, Component, Page, PageRef, Section, SeriesPage, Stat, TextLayout, TextSet};
use crate::sources::file_names::{split_marked_number, trim_separators};
use crate::t;
use crate::{CoreError, Result, Vendetta};

/// A group that released chapters. Trackers that only know its name send a plain string.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct ReleaseGroup {
    pub name: String,
    /// The page with the other releases of the group.
    pub page: Option<PageRef>,
}
impl<'de> Deserialize<'de> for ReleaseGroup {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum StoredGroup {
            Name(String),
            Whole {
                name: String,
                #[serde(default)]
                page: Option<PageRef>,
            },
        }
        Ok(match StoredGroup::deserialize(d)? {
            StoredGroup::Name(name) => Self { name, page: None },
            StoredGroup::Whole { name, page } => Self { name, page },
        })
    }
}
impl ListedIds for Chapter {
    fn replace_ids(&mut self, tracker: &str) {
        self.uploads.iter_mut().flat_map(|upload| &mut upload.groups).for_each(|group| group.page.replace_ids(tracker));
    }
}

/// A release of a chapter by one or more groups.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub id: String,
    /// A text, because labels such as "12.5" and "Extra 3" exist.
    #[serde(default)]
    pub number: Option<String>,
    #[serde(default)]
    pub volume: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub groups: Vec<ReleaseGroup>,
    /// Whether it was released by the publisher and not by fans.
    #[serde(default)]
    pub official: bool,
    /// ISO 8601 in UTC.
    #[serde(default)]
    pub released_at: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub stats: Vec<Stat>,
    /// The name of the source, if several are linked and this isn't the preferred one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// What the plugin's `chapters` function returns: all uploads in one language, newest chapter first.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Uploads {
    pub uploads: Vec<Upload>,
    /// Whether the numbers restart at 1 in every volume.
    #[serde(default)]
    pub volumes_restart: bool,
    /// Whether the list comes from a source, because the tracker has none.
    #[serde(default)]
    pub of_source: bool,
    /// A number that is too high to be true, in a list of sources.
    #[serde(default)]
    pub implausible_number: Option<f64>,
}

/// A chapter of a list, for actions that need no more of it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NamedChapter {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Chapter {
    /// Created from the number, volume or title, so that it stays the same when other groups upload the chapter.
    pub id: String,
    pub number: Option<String>,
    /// Only set if it is needed to distinguish chapters, or if there is no number.
    pub volume: Option<String>,
    pub title: Option<String>,
    /// The name to display.
    pub name: String,
    /// The title, unless it is already used as `name`.
    pub subtitle: Option<String>,
    /// The date of the first upload.
    pub released_at: Option<String>,
    /// Never empty.
    pub uploads: Vec<Upload>,
    /// The language of the list that contains it, if it has one.
    #[serde(default)]
    pub language: String,
    /// Whether the chapter was removed from the tracker and only exists on this device.
    #[serde(default)]
    #[serde(rename = "is_gone")]
    pub is_unavailable: bool,
    /// The number that the source says, if it is wrong.
    #[serde(default)]
    #[uniffi(default = None)]
    pub original_number: Option<String>,
    /// Whether the user ignores that chapters are missing between this one and the older one below it.
    #[serde(default)]
    #[uniffi(default = false)]
    pub follows_ignored_gap: bool,
    /// Every linked source that has the chapter only opens it for money or later, and it isn't downloaded.
    #[serde(default)]
    #[uniffi(default = false)]
    pub is_locked: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedChapters {
    pub value: Vec<Chapter>,
    /// Whether it is too recent to load the list again.
    pub is_fresh: bool,
}

#[uniffi::export]
impl Vendetta {
    /// Loads the chapters, newest first. `language` is one of the languages in the `Chapters` component of the series.
    pub async fn fetch_chapters(&self, tracker: String, series: String, language: String) -> Result<Vec<Chapter>> {
        run_awaited(true, self.load_chapters(tracker, series, language)).await
    }
    pub fn cached_chapters(&self, tracker: String, series: String, language: String) -> Option<CachedChapters> {
        self.cached_chapters_with_age(tracker, series, &language).map(|(value, age)| CachedChapters { value, is_fresh: is_fresh(age) })
    }
}

impl Vendetta {
    pub(crate) async fn load_chapters(&self, tracker: String, series: String, language: String) -> Result<Vec<Chapter>> {
        let requested_tracker = tracker.clone();
        let owner = self.resolve_series(tracker.clone(), series.clone()).0;
        match self.fetch_listed_chapters(tracker.clone(), series.clone(), language.clone()).await {
            Err(e @ CoreError::Network { is_offline: true, .. }) if self.cached_chapters(tracker.clone(), series.clone(), language.clone()).is_none() => {
                let (tracker, series) = self.resolve_series(tracker, series);
                let downloaded = self.downloaded_chapters(&tracker, &series)?;
                if downloaded.is_empty() { Err(e) } else { Ok(with_listed_ids(&requested_tracker, &owner, downloaded)) }
            }
            result => {
                let (tracker, series) = self.resolve_series(tracker, series);
                let chapters = self.add_downloaded_chapters(&tracker, &series, &language, with_language(result?, &language))?;
                Ok(with_listed_ids(&requested_tracker, &owner, chapters))
            }
        }
    }
    /// The cached chapters with their age in seconds.
    pub(crate) fn cached_chapters_with_age(&self, tracker: String, series: String, language: &str) -> Option<(Vec<Chapter>, i64)> {
        let (requested_tracker, requested_series) = (tracker.clone(), series.clone());
        let (tracker, series) = self.resolve_series(tracker, series);
        let (value, age) = self.cached::<Uploads>(&tracker, "chapters", (&series, language)).or_else(|| {
            // The last lists of the sources are stored longer than the responses of trackers. They aren't used for trackers with their own
            // chapter lists.
            if tracker != BUILT_IN && !self.store.source_check_times(&tracker).ok()?.contains_key(&series) {
                return None;
            }
            let links = self.source_links(requested_tracker.clone(), requested_series).ok()?;
            let merged_list = self.merge_chapter_lists(&tracker, &series, &self.cached_chapter_lists(&links).ok()?).ok()?;
            (!merged_list.uploads.is_empty()).then_some((merged_list, i64::MAX))
        })?;
        let value = self.group_and_migrate(&tracker, &series, value).ok()?;
        let chapters = self.add_downloaded_chapters(&tracker, &series, language, with_language(value, language)).ok()?;
        Some((with_listed_ids(&requested_tracker, &tracker, chapters), age))
    }
    async fn fetch_listed_chapters(&self, tracker: String, series: String, language: String) -> Result<Vec<Chapter>> {
        let (requested_tracker, requested_series) = (tracker.clone(), series.clone());
        let (tracker, series) = self.resolve_series(tracker, series);
        if tracker == BUILT_IN {
            let list = self.fetch::<Uploads>(&tracker, "chapters", (&series, language)).await?;
            return self.group_and_migrate(&tracker, &series, list);
        }
        let list = match self.call::<Option<Uploads>>(&tracker, "chapters?", (&series, &language)).await? {
            Some(list) if self.demo => nameless(list),
            Some(list) => list,
            // Some trackers have no chapter lists.
            None => {
                let links = self.source_links(requested_tracker.clone(), requested_series.clone())?;
                let source_lists = self.fetch_chapter_lists_of(&requested_tracker, &requested_series, &links).await?;
                if !links.is_empty() {
                    self.save_latest_source_chapter(&tracker, &series, &source_lists)?;
                    // The user sees these chapters now, so no notification is needed for them.
                    self.mark_series_notified(&tracker, &series)?;
                }
                self.merge_chapter_lists(&tracker, &series, &source_lists)?
            }
        };
        self.cache_response(&tracker, "chapters", (&series, language), &list)?;
        self.group_and_migrate(&tracker, &series, list)
    }
    /// Groups the uploads into chapters. If chapter ids were created differently before, the data stored under the old ids is moved to the
    /// new ones.
    pub(crate) fn group_and_migrate(&self, tracker: &str, series: &str, list: Uploads) -> Result<Vec<Chapter>> {
        let (restarts, is_from_source, implausible_number) = (list.volumes_restart, list.of_source, list.implausible_number);
        let mut chapters = group_uploads(list);
        let old_ids = |c: &Chapter| {
            let number = normalize_number(c.number.as_deref()?);
            let prefix = c.id.strip_suffix(&number)?.to_owned();
            // In earlier versions, the ids in such a list always contained the volume.
            let prefix_with_volume = c.volume.as_ref().filter(|_| restarts).map(|volume| format!("v{volume} c"));
            // Version 0.1.1 didn't round the numbers of sources, so chapter 123.1 was 123.0999984741211.
            let unrounded_number = number.parse::<f32>().ok().filter(|_| number.contains('.')).map(|number| f64::from(number).to_string());
            let numbers = [Some(number), unrounded_number].into_iter().flatten();
            Some(numbers.flat_map(|number| [Some(&prefix), prefix_with_volume.as_ref()].into_iter().flatten().map(|prefix| format!("{prefix}{number}")).collect::<Vec<_>>()).collect::<Vec<_>>())
        };
        let changed_ids: Vec<_> = chapters
            .iter()
            .flat_map(|c| old_ids(c).into_iter().flatten().map(|old_id| (old_id, c.id.clone())))
            .filter(|(old_id, new_id)| old_id != new_id)
            .collect();
        if !changed_ids.is_empty() {
            self.move_download_folders(self.store.rename_chapters(tracker, series, &changed_ids)?);
        }
        self.number_chapters(tracker, series, &mut chapters, (implausible_number, restarts, is_from_source))?;
        Ok(chapters)
    }
    /// Applies what the user has set for the numbers of a series. The rest of the arguments are those of the list.
    pub(crate) fn number_chapters(&self, tracker: &str, series: &str, chapters: &mut Vec<Chapter>, (implausible_number, restarts, is_from_source): (Option<f64>, bool, bool)) -> Result<()> {
        let options = self.store.series_options(tracker, series)?;
        correct_numbers(chapters, &options, implausible_number, restarts);
        if is_from_source {
            chapters.iter_mut().for_each(|c| c.apply_offset(options.chapter_offset));
        }
        mark_ignored_gaps(chapters, &options);
        Ok(())
    }

    /// Adds the chapter list of the linked source to a series page of a tracker without chapter lists. `requested` is the tracker and id that
    /// the app used.
    pub(crate) fn with_chapters_tab(&self, requested: (&str, &str), tracker: &str, mut page: SeriesPage) -> Result<SeriesPage> {
        let has_list = |section: &Section| matches!(section.component, Some(Component::Chapters(_)));
        if tracker == BUILT_IN || page.page.sections.iter().any(has_list) {
            return Ok(page);
        }
        let is_linked = !self.source_links(requested.0.to_owned(), requested.1.to_owned())?.is_empty();
        // The chapters come first if there is a source to read them from.
        let tab = add_tab(&mut page.page, is_linked.then_some(0), "source.chapters", t::chapters::CHAPTERS.get());
        let component = if is_linked {
            Component::Chapters(ChapterSet { series: page.info.id.clone(), languages: vec![] })
        } else {
            Component::Text(TextSet {
                title: Some(t::chapters::NO_SOURCE_YET.get().into()),
                text: t::chapters::NO_SOURCE_TEXT.into(),
                icon: Some("book".into()),
                layout: TextLayout::Page,
                ..Default::default()
            })
        };
        page.page.sections.push(Section { component: Some(component), tab: Some(tab), ..empty_section("source.chapters") });
        Ok(page)
    }
}

/// Adds a tab at `index`, or at the end. If the page has no tabs, its sections are moved to a new tab "About".
pub(crate) fn add_tab(page: &mut Page, index: Option<usize>, id: &str, title: &str) -> String {
    if page.tabs.is_empty() {
        page.tabs.push(Choice { id: "about".into(), title: t::chapters::ABOUT.get().into() });
        // Numbers and buttons stay above the tabs, as on the pages of other trackers.
        for section in page.sections.iter_mut().filter(|section| !matches!(section.component, Some(Component::Numbers(_) | Component::Buttons(_) | Component::Header(_)))) {
            section.tab = Some("about".into());
        }
    }
    page.tabs.insert(index.unwrap_or(page.tabs.len()), Choice { id: id.into(), title: title.into() });
    id.to_owned()
}

fn with_language(mut chapters: Vec<Chapter>, language: &str) -> Vec<Chapter> {
    chapters.iter_mut().for_each(|c| c.language = language.to_owned());
    chapters
}

/// Groups the uploads of the same chapter, in the order of the plugin. Data about chapters is stored by their ids, so the ids must stay the
/// same when the list grows. Whether the numbers restart in a new volume is only known when that volume is released. So a number has an id
/// without a volume where it occurs first, and only later volumes are part of the id.
pub(crate) fn group_uploads(list: Uploads) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = vec![];
    let mut indexes: HashMap<(Option<String>, Option<String>, Option<String>), usize> = HashMap::new();
    let mut first_volumes: HashMap<String, f64> = HashMap::new();
    for upload in list.uploads.iter().filter(|_| list.volumes_restart) {
        if let (Some(volume), Some(label)) = (parse_number(upload.volume.as_deref()), &upload.number) {
            first_volumes.entry(normalize_number(label)).and_modify(|first_volume| *first_volume = first_volume.min(volume)).or_insert(volume);
        }
    }
    for upload in list.uploads {
        let volume = upload.volume.clone().filter(|_| list.volumes_restart || upload.number.is_none());
        let number = upload.number.as_deref().map(normalize_number);
        // Without number and volume, only the title identifies the chapter.
        let title = upload.title.clone().filter(|_| number.is_none() && volume.is_none());
        let id_volume = match number.as_ref().and_then(|number| first_volumes.get(number)) {
            Some(first_volume) if self::parse_number(volume.as_deref()) == Some(*first_volume) => None,
            // Another volume has the same number, and this upload doesn't say which volume it belongs to.
            Some(_) => Some(volume.clone().unwrap_or_default()),
            None => volume.clone(),
        };
        let id = [("v", &id_volume), ("c", &number), ("t", &title)]
            .iter()
            .filter_map(|(kind, text)| text.as_ref().map(|text| format!("{kind}{text}")))
            .collect::<Vec<_>>()
            .join(" ");
        let index = *indexes.entry((volume.clone(), number, title)).or_insert_with(|| {
            chapters.push(Chapter {
                id,
                number: upload.number.clone(),
                volume,
                ..Default::default()
            });
            chapters.len() - 1
        });
        let chapter = &mut chapters[index];
        if chapter.title.is_none() {
            chapter.title = upload.title.clone().filter(|text| is_meaningful_title(text, upload.number.as_deref()));
        }
        if let Some(date) = &upload.released_at
            && chapter.released_at.as_ref().is_none_or(|first| date < first)
        {
            chapter.released_at = Some(date.clone());
        }
        chapter.uploads.push(upload);
    }
    chapters.iter_mut().for_each(Chapter::set_name);
    chapters
}
impl Chapter {
    pub(crate) fn set_name(&mut self) {
        (self.name, self.subtitle) = match (&self.volume, &self.number) {
            (Some(volume), Some(number)) => (t::chapters::volume_chapter(number, volume), self.title.clone()),
            (None, Some(number)) => (number_as_date(number).unwrap_or_else(|| t::chapters::chapter(number)), self.title.clone()),
            (Some(volume), None) => (t::chapters::volume(volume), self.title.clone()),
            (None, None) => (self.title.clone().unwrap_or_else(|| t::chapters::ONESHOT.get().to_owned()), None),
        };
    }
}

/// Whether the title says more than the number, unlike "Chapter 7" for chapter 7.
fn is_meaningful_title(title: &str, number: Option<&str>) -> bool {
    let title = title.trim();
    let title_number = match split_marked_number(title) {
        Some((number, rest)) => Some(number).filter(|_| trim_separators(rest).is_empty()),
        None => Some(title),
    };
    !title.is_empty() && number.is_none_or(|n| title_number.is_none_or(|title_number| normalize_number(title_number) != normalize_number(n)))
}

/// Removes the difference between "07", "7" and "7.0", which all stand for the same chapter.
pub fn normalize_number(number: &str) -> String {
    let number = number.trim();
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return number.to_lowercase();
    }
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() { whole.to_owned() } else { format!("{whole}.{fraction}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::to_uploads;
    use crate::sources::chapter_matching::SourceChapter;
    use serde_json::json;

    fn labels(value: serde_json::Value) -> Vec<(Option<String>, Option<String>, usize)> {
        group_uploads(serde_json::from_value(value).unwrap()).into_iter().map(|c| (c.volume, c.number, c.uploads.len())).collect()
    }
    fn some(s: &str) -> Option<String> {
        Some(s.into())
    }

    #[test]
    fn uploads_of_one_chapter_are_merged() {
        let list = json!({ "uploads": [
            { "id": "a", "number": "7.5", "volume": "2" },
            { "id": "b", "number": "7", "title": "Episode 7", "releasedAt": "2026-03-01T00:00:00Z" },
            { "id": "c", "number": "07", "volume": "2", "title": "Rain", "releasedAt": "2025-03-01T00:00:00Z" },
            { "id": "d", "number": "7.0", "title": "Another name" },
        ] });
        assert_eq!(labels(list.clone()), [(None, some("7.5"), 1), (None, some("7"), 3)]);
        let chapter_7 = group_uploads(serde_json::from_value(list).unwrap()).remove(1);
        assert_eq!((chapter_7.id.as_str(), chapter_7.title.as_deref()), ("c7", Some("Rain")));
        assert_eq!(chapter_7.released_at.as_deref(), Some("2025-03-01T00:00:00Z"));
    }

    #[test]
    fn numbers_that_are_dates_are_named_as_dates() {
        let names = |numbers: &[&str]| numbers.iter().map(|n| {
            let mut chapter = Chapter { number: Some((*n).into()), ..Default::default() };
            chapter.set_name();
            chapter.name
        }).collect::<Vec<_>>();
        assert_eq!(names(&["20261029", "20261340", "12"]), ["2026-10-29", "Chapter 20261340", "Chapter 12"]);
    }

    #[test]
    fn titles_that_only_repeat_the_number_are_left_out() {
        for title in ["Chapter 12", "Ch. 12", "#12", "12", "Kapitel 12", "Chapitre 12", "Capítulo 12", "Capitolo 12.0", "Rozdział 12", "Глава 12", "РОЗДІЛ 12", "第12話", "第 12 话", "第12章", "제12화", "12화"] {
            assert!(!is_meaningful_title(title, Some("12")), "{title}");
        }
        for title in ["Chapter 11", "Kapitel 12 - Regen", "第12話 雨", "Rain", "12 Days", "Chapter 12-13"] {
            assert!(is_meaningful_title(title, Some("12")), "{title}");
        }
    }

    #[test]
    fn groups_can_have_a_page() {
        let page = json!({ "id": "group", "title": "X", "params": { "slug": "x" } });
        let mut chapters = group_uploads(serde_json::from_value(json!({ "uploads": [
            { "id": "a", "number": "1", "groups": ["Plain", { "name": "X", "page": page }] },
            { "id": "b", "number": "1", "groups": [{ "name": "X", "page": page }, { "name": "Y" }] },
        ] })).unwrap());
        let names = |c: &Chapter| c.uploads.iter().flat_map(|u| &u.groups).map(|g| g.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&chapters[0]), ["Plain", "X", "X", "Y"]);
        chapters = with_listed_ids(BUILT_IN, "test", chapters);
        let groups = chapters[0].groups_with_page();
        assert_eq!((groups.len(), groups[0].name.as_str(), groups[0].page.as_ref().unwrap().id.as_str()), (1, "X", "@test/group"));
    }

    #[test]
    fn chapters_keep_their_ids_when_the_list_grows() {
        let chapter = |v: &str, n: &str| SourceChapter { id: format!("{v}-{n}"), name: String::new(), number: Some(n.into()), volume: some(v).filter(|v| !v.is_empty()), group: None, released_at: None, detail: None };
        let ids = |list: &[SourceChapter]| group_uploads(to_uploads(list)).into_iter().map(|c| c.id).collect::<Vec<_>>();
        let mut list = vec![chapter("2", "4"), chapter("1", "3"), chapter("1", "2"), chapter("1", "1")];
        assert_eq!(ids(&list), ["c4", "c3", "c2", "c1"]);
        list.splice(0..0, [chapter("3", "2"), chapter("3", "1")]);
        assert_eq!(ids(&list), ["v3 c2", "v3 c1", "c4", "c3", "c2", "c1"]);
        list.insert(0, chapter("", "3"));
        list.insert(0, chapter("", "9"));
        assert_eq!(ids(&list)[..3], ["c9", "v c3", "v3 c2"], "the volume of the first two is unknown");
    }

    /// Chapter ids always contained the volume in earlier versions.
    #[test]
    fn data_stored_under_legacy_ids_is_moved() {
        let core = crate::tests::Fixture::new().open();
        let (tracker, item) = (|| "test".to_owned(), crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() });
        let list = || serde_json::from_value::<Uploads>(json!({ "volumesRestart": true, "uploads": [
            { "id": "3", "number": "1", "volume": "2" }, { "id": "2", "number": "2", "volume": "1" }, { "id": "1", "number": "1", "volume": "1" },
        ] })).unwrap();
        let legacy_chapters: Vec<_> = group_uploads(list()).into_iter().map(|c| Chapter { id: format!("v{} c{}", c.volume.as_ref().unwrap(), c.number.as_ref().unwrap()), ..c }).collect();
        for c in &legacy_chapters {
            let progress = crate::ChapterProgress { chapter: c.id.clone(), name: c.name.clone(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
            core.record_reading(tracker(), item.clone(), progress, 60).unwrap();
            core.add_bookmark(tracker(), crate::Bookmark { item: item.clone(), chapter: c.id.clone(), name: c.name.clone(), added_at: 0 }).unwrap();
            core.set_page_mark(tracker(), "a".into(), c.id.clone(), 9, vec![2], crate::PageMark::Unpaired, true).unwrap();
        }
        core.download_chapters(tracker(), item.clone(), legacy_chapters).unwrap();
        // The chapter was read before the second volume was released, and again afterwards.
        let progress_again = crate::ChapterProgress { chapter: "c1".into(), name: String::new(), page: 1, page_offset: 0.0, page_count: 9, is_finished: false, read_at: 0 };
        core.record_reading(tracker(), item, progress_again, 60).unwrap();
        for _ in 0..2 {
            let sorted = |mut ids: Vec<String>| { ids.sort(); ids };
            let expected = ["c1", "c2", "v2 c1"];
            assert_eq!(sorted(core.group_and_migrate("test", "a", list()).unwrap().into_iter().map(|c| c.id).collect()), expected);
            let history = core.series_history(tracker(), "a".into()).unwrap();
            assert!(history.iter().all(|r| r.is_finished));
            assert_eq!(sorted(history.into_iter().map(|r| r.chapter).collect()), expected);
            assert_eq!(sorted(core.bookmarks(tracker(), None).unwrap().into_iter().map(|b| b.chapter).collect()), expected);
            assert_eq!(sorted(core.download_states(tracker(), "a".into()).unwrap().into_keys().collect()), expected);
            assert_eq!(core.reading_totals(tracker()).unwrap().seconds, 240);
            assert!(expected.iter().all(|c| core.page_marks(tracker(), "a".into(), (*c).into(), 9).unwrap().unpaired == [2]));
        }
    }

    #[test]
    fn data_stored_under_unrounded_numbers_is_moved() {
        let core = crate::tests::Fixture::new().open();
        let (tracker, item) = (|| BUILT_IN.to_owned(), crate::SeriesItem { id: "d:1:/m".into(), title: "A".into(), ..Default::default() });
        let list = |number: &str| serde_json::from_value::<Uploads>(json!({ "uploads": [{ "id": "2", "number": number }, { "id": "1", "number": "12.5" }] })).unwrap();
        let stored = group_uploads(list("123.0999984741211"));
        assert_eq!(stored[0].id, "c123.0999984741211");
        let name = stored[0].name.clone();
        let progress = crate::ChapterProgress { chapter: stored[0].id.clone(), name: name.clone(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
        core.record_reading(tracker(), item.clone(), progress, 60).unwrap();
        core.add_bookmark(tracker(), crate::Bookmark { item: item.clone(), chapter: stored[0].id.clone(), name, added_at: 0 }).unwrap();
        core.set_tracking(tracker(), item.clone(), Some(serde_json::from_value(json!({ "status": "reading", "chapter": "123.0999984741211" })).unwrap())).unwrap();
        core.download_chapters(tracker(), item, stored).unwrap();
        for _ in 0..2 {
            let chapters = core.group_and_migrate(BUILT_IN, "d:1:/m", list("123.1")).unwrap();
            assert_eq!(chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c123.1", "c12.5"]);
            assert_eq!(core.library(tracker()).unwrap()[0].tracking.chapter.as_deref(), Some("123.1"));
            let history = core.series_history(tracker(), "d:1:/m".into()).unwrap();
            assert_eq!(history.iter().map(|r| (r.chapter.as_str(), r.name.as_str(), r.is_finished)).collect::<Vec<_>>(), [("c123.1", chapters[0].name.as_str(), true)]);
            let bookmarks = core.bookmarks(tracker(), None).unwrap();
            assert_eq!((bookmarks[0].chapter.as_str(), &bookmarks[0].name), ("c123.1", &chapters[0].name));
            let jobs = core.store.jobs(Some((BUILT_IN, "d:1:/m"))).unwrap().into_iter().filter(|j| j.kind == crate::store::JobKind::Download);
            let mut downloads: Vec<_> = jobs.map(|j| j.parse_data::<crate::downloads::DownloadRecord>().unwrap().chapter).map(|c| (c.id, c.name)).collect();
            downloads.sort();
            assert_eq!(downloads, [("c12.5".to_owned(), chapters[1].name.clone()), ("c123.1".to_owned(), chapters[0].name.clone())]);
        }
    }

    /// Which download stays if a chapter has one under its unrounded and one under its rounded number, and what is left of the other.
    #[test]
    fn a_finished_download_is_kept_when_ids_collide() {
        let (old_id, new_id) = ("c123.0999984741211", "c123.1");
        for (old_is_done, new_is_done, stays) in [(true, false, "old"), (true, true, "new"), (false, true, "new"), (false, false, "new")] {
            let core = crate::tests::Fixture::new().open();
            let item = crate::SeriesItem { id: "d:1:/m".into(), title: "A".into(), ..Default::default() };
            let list = |number: &str| serde_json::from_value::<Uploads>(json!({ "uploads": [{ "id": "1", "number": number }] })).unwrap();
            for (id, number, is_done, page) in [(old_id, "123.0999984741211", old_is_done, "old"), (new_id, "123.1", new_is_done, "new")] {
                core.download_chapters(BUILT_IN.into(), item.clone(), group_uploads(list(number))).unwrap();
                let job = core.store.jobs(None).unwrap().into_iter().find(|j| j.kind == crate::store::JobKind::Download && j.key == id).unwrap();
                let download: crate::downloads::DownloadRecord = job.parse_data().unwrap();
                let folder = core.download_folder(&download);
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join(page), page).unwrap();
                if is_done {
                    assert!(core.store.finish_download(job.id, &download).unwrap());
                }
            }
            for _ in 0..2 {
                core.group_and_migrate(BUILT_IN, "d:1:/m", list("123.1")).unwrap();
                let jobs: Vec<_> = core.store.jobs(None).unwrap().into_iter().filter(|j| j.kind == crate::store::JobKind::Download).map(|j| j.key).collect();
                let downloads = core.store.downloads(None).unwrap();
                let is_done = old_is_done || new_is_done;
                assert_eq!((jobs, downloads.len()), (if is_done { vec![] } else { vec![new_id.to_owned()] }, usize::from(is_done)));
                assert!(downloads.iter().all(|d| d.chapter.id == new_id && d.chapter.number.as_deref() == Some("123.1")));
                let folders: Vec<_> = std::fs::read_dir(&core.downloads_dir).unwrap().map(|f| f.unwrap().path()).collect();
                assert_eq!(folders.len(), 1);
                assert!(folders[0].join(stays).exists() && std::fs::read_dir(&folders[0]).unwrap().count() == 1);
            }
        }
    }

    #[test]
    fn a_running_download_does_not_finish_under_an_unrounded_number() {
        let core = crate::tests::Fixture::new().open();
        let item = crate::SeriesItem { id: "d:1:/m".into(), title: "A".into(), ..Default::default() };
        let list = |number: &str| serde_json::from_value::<Uploads>(json!({ "uploads": [{ "id": "1", "number": number }] })).unwrap();
        core.download_chapters(BUILT_IN.into(), item, group_uploads(list("123.0999984741211"))).unwrap();
        let job = core.store.jobs(None).unwrap().into_iter().find(|j| j.kind == crate::store::JobKind::Download).unwrap();
        core.group_and_migrate(BUILT_IN, "d:1:/m", list("123.1")).unwrap();
        assert!(!core.store.finish_download(job.id, &job.parse_data().unwrap()).unwrap());
        assert!(core.store.downloads(None).unwrap().is_empty());
        assert_eq!(core.store.jobs(None).unwrap().iter().filter(|j| j.key == "c123.1").count(), 1);
    }

    #[test]
    fn corrections_gaps_and_progress_alone_are_moved_from_unrounded_numbers() {
        let core = crate::tests::Fixture::new().open();
        let list = |volumes_restart: bool| serde_json::from_value::<Uploads>(json!({ "volumesRestart": volumes_restart, "uploads": [
            { "id": "2", "number": "123.1", "volume": "1" }, { "id": "1", "number": "12.5", "volume": "1" },
        ] })).unwrap();
        let old_id = "c123.0999984741211";
        let options = crate::SeriesOptions {
            corrected_numbers: vec![crate::series::chapter_numbers::CorrectedNumber { chapter: old_id.into(), number: Some("124".into()) }],
            ignored_gaps: vec![crate::series::chapter_numbers::IgnoredGap { older: "c12.5".into(), newer: old_id.into() }],
            ..Default::default()
        };
        core.store.save_series_options("test", "a", &options).unwrap();
        let chapters = core.group_and_migrate("test", "a", list(false)).unwrap();
        assert_eq!((chapters[0].id.as_str(), chapters[0].number.as_deref()), ("c123.1", Some("124")));
        let options = core.store.series_options("test", "a").unwrap();
        assert_eq!((options.corrected_numbers[0].chapter.as_str(), options.ignored_gaps[0].older.as_str(), options.ignored_gaps[0].newer.as_str()), ("c123.1", "c12.5", "c123.1"));

        let item = crate::SeriesItem { id: "d:1:/m".into(), title: "A".into(), ..Default::default() };
        core.set_tracking(BUILT_IN.into(), item, Some(serde_json::from_value(json!({ "status": "reading", "chapter": "123.0999984741211" })).unwrap())).unwrap();
        core.group_and_migrate(BUILT_IN, "d:1:/m", list(false)).unwrap();
        assert_eq!(core.library(BUILT_IN.into()).unwrap()[0].tracking.chapter.as_deref(), Some("123.1"));

        // From before both changes of the ids.
        let link: crate::SourceLink = serde_json::from_value(json!({ "source": "s", "source_name": "S", "manga": "m", "title": "A" })).unwrap();
        core.store.save_chapter_match("test", "b", &link, "v1 c123.0999984741211", "picked", None, 1).unwrap();
        core.group_and_migrate("test", "b", list(true)).unwrap();
        assert_eq!(core.store.chapter_match("test", "b", &link, "c123.1").unwrap().as_deref(), Some("picked"));
    }

    #[test]
    fn a_choice_or_reading_alone_is_moved_from_a_legacy_id() {
        let core = crate::tests::Fixture::new().open();
        let list = json!({ "volumesRestart": true, "uploads": [{ "id": "2", "number": "1", "volume": "2" }, { "id": "1", "number": "1", "volume": "1" }] });
        let group = |series: &str| core.group_and_migrate("test", series, serde_json::from_value(list.clone()).unwrap()).unwrap();
        let link: crate::SourceLink = serde_json::from_value(json!({ "source": "s", "source_name": "S", "manga": "m", "title": "A" })).unwrap();
        core.store.save_chapter_match("test", "a", &link, "v1 c1", "picked", None, 1).unwrap();
        group("a");
        assert_eq!(core.store.chapter_match("test", "a", &link, "c1").unwrap().as_deref(), Some("picked"));

        let item = crate::SeriesItem { id: "b".into(), title: "B".into(), ..Default::default() };
        let progress = crate::ChapterProgress { chapter: "v1 c1".into(), name: String::new(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
        core.record_reading("test".into(), item, progress, 60).unwrap();
        core.store.db().execute("DELETE FROM marks", []).unwrap();
        group("b");
        assert_eq!(core.store.db().query_row("SELECT chapter FROM readings", [], |r| r.get::<_, String>(0)).unwrap(), "c1");
    }

    #[test]
    fn restarting_volumes_and_chapters_without_numbers_stay_separate() {
        let list = json!({ "volumesRestart": true, "uploads": [
            { "id": "a", "number": "1", "volume": "2" }, { "id": "b", "number": "1", "volume": "1" },
        ] });
        assert_eq!(labels(list), [(some("2"), some("1"), 1), (some("1"), some("1"), 1)]);
        let list = json!({ "uploads": [
            { "id": "a", "volume": "2" }, { "id": "b", "title": "Oneshot" }, { "id": "c", "title": "Afterword" }, { "id": "d", "volume": "2" },
        ] });
        assert_eq!(labels(list), [(some("2"), None, 2), (None, None, 1), (None, None, 1)]);
    }
}
