//! How far the people whom the user follows on a tracker are in a series, on the page of the series.

use serde::{Deserialize, Serialize};

use crate::all_sources::empty_section;
use crate::browse::is_fresh;
use crate::model::*;
use crate::series::custom_links::add_to_about;
use crate::series::form::part_title;
use crate::t;
use crate::{CachedSection, Result, Tracking, Vendetta};

const PART: &str = "friends";
const PLUGIN_FUNCTION: &str = "friends?";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Friend {
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    /// The address of the person's page on the site.
    #[serde(default)]
    pub address: Option<String>,
    pub tracking: Tracking,
}

/// The series that a section on its page is about.
pub(crate) fn friends_target<'a>(page: &PageRef, section: &'a str) -> Option<&'a str> {
    (page.id == "series").then(|| section.strip_prefix(PART)?.strip_prefix(':')).flatten()
}

fn content(friends: Option<Vec<Friend>>) -> SectionContent {
    let items = friends.unwrap_or_default().into_iter().map(|friend| {
        let chapter = friend.tracking.chapter.map(t::series_page::ch);
        let progress: Vec<_> = chapter.into_iter().chain(friend.tracking.score.map(|score| format!("★\u{a0}{score}"))).collect();
        Person {
            name: friend.name,
            image: friend.avatar,
            detail: Some(friend.tracking.status.label()),
            note: (!progress.is_empty()).then(|| progress.join(" · ")),
            action: friend.address.map(|url| Action::OpenUrl { url }),
        }
    }).collect();
    SectionContent::new(Component::People(PeopleSet { items, ..Default::default() }), None)
}

impl Vendetta {
    /// Adds the section to a page of a tracker that knows the people whom the user follows. It is empty until it was loaded.
    pub(crate) fn with_friends(&self, tracker: &str, mut page: SeriesPage) -> Result<SeriesPage> {
        let is_supported = self.demo || self.manifest(tracker).is_ok_and(|manifest| manifest.tracking.as_ref().is_some_and(|options| options.friends));
        if is_supported && self.store.account(tracker)?.is_some() {
            let placeholder = Some(Component::People(PeopleSet::default()));
            let section = Section { title: part_title(PART).map(Into::into), placeholder, ..empty_section(&format!("{PART}:{}", page.info.id)) };
            add_to_about(&mut page, section);
        }
        Ok(page)
    }
    pub(crate) async fn fetch_friends(&self, tracker: String, series: &str) -> Result<SectionContent> {
        let (tracker, series) = self.resolve_series(tracker, series.to_owned());
        if self.demo {
            let friends = self.demo_friends(&tracker, &series)?;
            self.cache_response(&tracker, PLUGIN_FUNCTION, (series,), &friends)?;
            return Ok(content(Some(friends)));
        }
        self.fetch(&tracker, PLUGIN_FUNCTION, (series,)).await.map(content)
    }
    pub(crate) fn cached_friends(&self, tracker: String, series: &str) -> Option<CachedSection> {
        let (tracker, series) = self.resolve_series(tracker, series.to_owned());
        let (friends, age_seconds) = self.cached(&tracker, PLUGIN_FUNCTION, (series,))?;
        Some(CachedSection { value: content(friends), age_seconds, is_fresh: is_fresh(age_seconds) })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::Account;
    use crate::tests::Fixture;

    const PLUGIN: &str = "export default {
        series: (id) => ({ id, title: 'A', description: 'B', links: [{ label: 'C' }] }),
        friends: (id) => id === 'a' ? [
            { name: 'One', address: 'https://site.example/one', tracking: { status: 'reading', chapter: '12.5', score: 8.5 } },
            { name: 'Two', avatar: 'https://site.example/two.png', tracking: { status: 'planned' } },
        ] : null,
    }";

    #[test]
    fn a_series_shows_how_far_the_people_are_whom_the_user_follows() {
        let fixture = Fixture::new();
        fixture.publish_with(PLUGIN, serde_json::json!({ "tracking": { "statuses": ["reading", "planned"], "friends": true } }));
        let core = fixture.open();
        futures_executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        let ids = |page: SeriesPage| page.page.sections.into_iter().map(|section| section.id).filter(|id| id.starts_with(PART)).collect::<Vec<_>>();
        let load = |id: &str| futures_executor::block_on(core.fetch_series("test".into(), id.into())).unwrap();
        assert!(ids(load("a")).is_empty(), "nobody is signed in");
        core.store.save_account("test", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        assert_eq!(ids(load("a")), ["friends:a"]);

        let page = || PageRef { id: "series".into(), title: None, params: HashMap::new() };
        let people = |id: &str| {
            let section = format!("{PART}:{id}");
            let fetched = futures_executor::block_on(core.fetch_section("test".into(), page(), section.clone(), HashMap::new(), None)).unwrap();
            assert_eq!(core.cached_section("test".into(), page(), section, HashMap::new()).unwrap().value, fetched);
            let Component::People(set) = fetched.component else { panic!("not people") };
            set.items.into_iter().map(|person| (person.name, person.detail.unwrap(), person.note)).collect::<Vec<_>>()
        };
        assert_eq!(people("a"), [("One".into(), "Reading".into(), Some("Ch. 12.5 · ★\u{a0}8.5".to_owned())), ("Two".into(), "Plan to Read".into(), None)]);
        assert!(people("b").is_empty(), "nobody reads it");
    }
}
