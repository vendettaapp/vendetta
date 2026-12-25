//! A series' chapters as its tracker lists them. Nobody has to be signed in, and no reading source is needed.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, empty, newest, uploads};
use crate::demo::nameless;
use crate::all_sources::relist::{Relist, relisted};
use crate::model::{ChapterSet, Choice, Component, Page, PageRef, Section, SeriesPage, Stat, TextLayout, TextSet};
use crate::t;
use crate::{CoreError, Result, Vendetta};

/// Whoever made a release. Trackers that don't know more about them than the name write only that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct ReleaseGroup {
    pub name: String,
    /// What else is from them.
    pub page: Option<PageRef>,
}
impl<'de> Deserialize<'de> for ReleaseGroup {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Name(String),
            Whole {
                name: String,
                #[serde(default)]
                page: Option<PageRef>,
            },
        }
        Ok(match Written::deserialize(d)? {
            Written::Name(name) => Self { name, page: None },
            Written::Whole { name, page } => Self { name, page },
        })
    }
}
impl Relist for Chapter {
    fn relist(&mut self, tracker: &str) {
        self.uploads.iter_mut().flat_map(|u| &mut u.groups).for_each(|g| g.page.relist(tracker));
    }
}

/// One release of a chapter by one or more groups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub id: String,
    /// Text, because labels like "12.5" and "Extra 3" exist.
    #[serde(default)]
    pub number: Option<String>,
    #[serde(default)]
    pub volume: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub groups: Vec<ReleaseGroup>,
    /// From the publisher rather than from fans.
    #[serde(default)]
    pub official: bool,
    /// ISO 8601 in UTC.
    #[serde(default)]
    pub released_at: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub stats: Vec<Stat>,
}

/// What the plugin returns: every upload in one language, newest chapter first.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Uploads {
    pub uploads: Vec<Upload>,
    /// Numbers start again at 1 in every volume.
    #[serde(default)]
    pub volumes_restart: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Chapter {
    /// Made from what the chapter is called, so it stays the same when other groups upload it.
    pub id: String,
    pub number: Option<String>,
    /// Set only where it is needed to tell chapters apart, or when there is no number.
    pub volume: Option<String>,
    pub title: Option<String>,
    /// What to call it.
    pub name: String,
    /// The title, unless `name` already is the title.
    pub subtitle: Option<String>,
    /// When it first came out, however often it was uploaded since.
    pub released_at: Option<String>,
    /// Never empty.
    pub uploads: Vec<Upload>,
    /// Of the list that it is from, if that has one.
    #[serde(default)]
    pub language: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedChapters {
    pub value: Vec<Chapter>,
    pub age_seconds: i64,
}

#[uniffi::export]
impl Vendetta {
    /// Newest first. `language` is one that the series' `chapterList` component names.
    pub async fn chapters(&self, tracker: String, series: String, language: String) -> Result<Vec<Chapter>> {
        let asked = tracker.clone();
        let owner = self.real(tracker.clone(), series.clone()).0;
        match self.listed_chapters(tracker.clone(), series.clone(), language.clone()).await {
            Err(e @ CoreError::Network { offline: true, .. }) if self.cached_chapters(tracker.clone(), series.clone(), language.clone()).is_none() => {
                let (tracker, series) = self.real(tracker, series);
                let here = self.downloaded_chapters(&tracker, &series)?;
                if here.is_empty() { Err(e) } else { Ok(relisted(&asked, &owner, here)) }
            }
            answer => Ok(relisted(&asked, &owner, in_language(answer?, &language))),
        }
    }
    pub fn cached_chapters(&self, tracker: String, series: String, language: String) -> Option<CachedChapters> {
        let asked = tracker.clone();
        let (tracker, series) = self.real(tracker, series);
        let (value, age_seconds) = self.cached::<Uploads>(&tracker, "chapters", (series, &language))?;
        Some(CachedChapters { value: relisted(&asked, &tracker, in_language(group(value), &language)), age_seconds })
    }
}

impl Vendetta {
    async fn listed_chapters(&self, tracker: String, series: String, language: String) -> Result<Vec<Chapter>> {
        let (asked, listed) = (tracker.clone(), series.clone());
        let (tracker, series) = self.real(tracker, series);
        if tracker == BUILT_IN {
            return self.fetch::<Uploads>(&tracker, "chapters", (series, language)).await.map(group);
        }
        let list = match self.call::<Option<Uploads>>(&tracker, "chapters?", (&series, &language)).await? {
            Some(list) if self.demo => nameless(list),
            Some(list) => list,
            // Some trackers have no lists of their own.
            None => match self.source_links(asked.clone(), listed)?.into_iter().next() {
                Some(link) => {
                    let found = self.source_chapters(link, true).await?;
                    self.store.save_source_chapter(&tracker, &series, newest(&found))?;
                    // The reader sees them now, so they are no news.
                    self.remember_latest(&tracker)?;
                    uploads(&found)
                }
                None => Uploads::default(),
            },
        };
        self.remember_answer(&tracker, "chapters", (series, language), &list)?;
        Ok(group(list))
    }

    /// Gives a series of a tracker without chapter lists the one of its source. `asked` is the series as the app knows it.
    pub(crate) fn with_chapters(&self, asked: (&str, &str), tracker: &str, mut page: SeriesPage) -> Result<SeriesPage> {
        let has_list = |s: &Section| matches!(s.component, Some(Component::Chapters(_)));
        if tracker == BUILT_IN || page.page.sections.iter().any(has_list) {
            return Ok(page);
        }
        let is_linked = !self.source_links(asked.0.to_owned(), asked.1.to_owned())?.is_empty();
        // It's what most come for, once there is something to read.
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
        page.page.sections.push(Section { component: Some(component), tab: Some(tab), ..empty("source.chapters") });
        Ok(page)
    }
}

/// At the end if there is no `place`. A page without tabs gets one for what it had.
pub(crate) fn add_tab(page: &mut Page, place: Option<usize>, id: &str, title: &str) -> String {
    if page.tabs.is_empty() {
        page.tabs.push(Choice { id: "about".into(), title: t::chapters::ABOUT.get().into() });
        // Numbers and buttons stay above the tabs, as with other trackers.
        for s in page.sections.iter_mut().filter(|s| !matches!(s.component, Some(Component::Numbers(_) | Component::Buttons(_) | Component::Header(_)))) {
            s.tab = Some("about".into());
        }
    }
    page.tabs.insert(place.unwrap_or(page.tabs.len()), Choice { id: id.into(), title: title.into() });
    id.to_owned()
}

fn in_language(mut chapters: Vec<Chapter>, language: &str) -> Vec<Chapter> {
    chapters.iter_mut().for_each(|c| c.language = language.to_owned());
    chapters
}

/// Uploads of the same chapter become one entry, in the plugin's order.
pub(crate) fn group(list: Uploads) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = vec![];
    let mut places: HashMap<(Option<String>, Option<String>, Option<String>), usize> = HashMap::new();
    for upload in list.uploads {
        let volume = upload.volume.clone().filter(|_| list.volumes_restart || upload.number.is_none());
        let number = upload.number.as_deref().map(plain_number);
        // Without any number, only the title says what it is.
        let title = upload.title.clone().filter(|_| number.is_none() && volume.is_none());
        let id = [("v", &volume), ("c", &number), ("t", &title)]
            .iter()
            .filter_map(|(kind, text)| text.as_ref().map(|t| format!("{kind}{t}")))
            .collect::<Vec<_>>()
            .join(" ");
        let place = *places.entry((volume.clone(), number, title)).or_insert_with(|| {
            chapters.push(Chapter {
                id,
                number: upload.number.clone(),
                volume,
                title: None,
                name: String::new(),
                subtitle: None,
                released_at: None,
                uploads: vec![],
                language: String::new(),
            });
            chapters.len() - 1
        });
        let chapter = &mut chapters[place];
        if chapter.title.is_none() {
            chapter.title = upload.title.clone().filter(|t| says_more(t, upload.number.as_deref()));
        }
        if let Some(date) = &upload.released_at
            && chapter.released_at.as_ref().is_none_or(|first| date < first)
        {
            chapter.released_at = Some(date.clone());
        }
        chapter.uploads.push(upload);
    }
    for c in &mut chapters {
        (c.name, c.subtitle) = match (&c.volume, &c.number) {
            (Some(volume), Some(number)) => (t::chapters::volume_chapter(number, volume), c.title.clone()),
            (None, Some(number)) => (t::chapters::chapter(number), c.title.clone()),
            (Some(volume), None) => (t::chapters::volume(volume), c.title.clone()),
            (None, None) => (c.title.clone().unwrap_or_else(|| t::chapters::ONESHOT.get().to_owned()), None),
        };
    }
    chapters
}

/// Whether a title is more than "Chapter 7" for chapter 7.
fn says_more(title: &str, number: Option<&str>) -> bool {
    let title = title.trim().to_lowercase();
    let rest = ["chapter", "episode", "ch.", "ep.", "ch", "ep", "#"].iter().find_map(|word| title.strip_prefix(word)).unwrap_or(&title);
    !title.is_empty() && number.is_none_or(|n| plain_number(rest) != plain_number(n))
}

/// Groups write "07", "7" and "7.0" for the same chapter.
pub fn plain_number(number: &str) -> String {
    let number = number.trim();
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return number.to_lowercase();
    }
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let part = part.trim_end_matches('0');
    if part.is_empty() { whole.to_owned() } else { format!("{whole}.{part}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn labels(value: serde_json::Value) -> Vec<(Option<String>, Option<String>, usize)> {
        group(serde_json::from_value(value).unwrap()).into_iter().map(|c| (c.volume, c.number, c.uploads.len())).collect()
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
        let seven = group(serde_json::from_value(list).unwrap()).remove(1);
        assert_eq!((seven.id.as_str(), seven.title.as_deref()), ("c7", Some("Rain")));
        assert_eq!(seven.released_at.as_deref(), Some("2025-03-01T00:00:00Z"));
    }

    #[test]
    fn groups_can_lead_to_a_page_of_theirs() {
        let page = json!({ "id": "group", "title": "X", "params": { "slug": "x" } });
        let mut chapters = group(serde_json::from_value(json!({ "uploads": [
            { "id": "a", "number": "1", "groups": ["Plain", { "name": "X", "page": page }] },
            { "id": "b", "number": "1", "groups": [{ "name": "X", "page": page }, { "name": "Y" }] },
        ] })).unwrap());
        let names = |c: &Chapter| c.uploads.iter().flat_map(|u| &u.groups).map(|g| g.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&chapters[0]), ["Plain", "X", "X", "Y"]);
        chapters = relisted(BUILT_IN, "test", chapters);
        let found = chapters[0].groups_with_page();
        assert_eq!((found.len(), found[0].name.as_str(), found[0].page.as_ref().unwrap().id.as_str()), (1, "X", "@test/group"));
    }

    #[test]
    fn restarting_volumes_and_missing_numbers_stay_apart() {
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
