//! Authors that the user follows. Once a day the app checks their pages for new series.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::hidden_series::ListContext;
use super::recommendations::with_note;
use super::watched_lists::{DAY_SECONDS, WatchedList};
use crate::all_sources::BUILT_IN;
use crate::all_sources::listed_ids::with_listed_ids;
use crate::library::new_chapters::NewChapters;
use crate::log::LogArea;
use crate::model::*;
use crate::store::{is_within, now};
use crate::t;
use crate::{CoreError, Result, Vendetta, describe_error};

/// The number of authors that are checked at a time, so that the page that waits for it doesn't take long.
const AUTHORS_PER_CHECK: usize = 5;
/// The number of pages of works that are read. Very few authors have more, and trackers don't sort works by date.
const MAX_WORK_PAGES: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FollowedAuthor {
    page: PageRef,
    /// The section of the page that lists the works.
    section: String,
    #[serde(flatten)]
    works: WatchedList,
}

impl FollowedAuthor {
    /// Compares only the id and the parameters, because links to the same page can have different titles.
    fn has_page(&self, page: &PageRef) -> bool {
        (&self.page.id, &self.page.params) == (&page.id, &page.params)
    }
    fn name(&self) -> &str {
        self.page.title.as_deref().unwrap_or_default()
    }
}

pub(crate) fn key(tracker: &str) -> String {
    format!("authors:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    /// Whether the user follows the author that the page is about. Only pages with a `follow` can be followed.
    pub fn is_following(&self, tracker: String, page: PageRef) -> Result<bool> {
        let (tracker, page) = self.resolve_page(tracker, page);
        Ok(self.followed_authors(&tracker)?.iter().any(|a| a.has_page(&page)))
    }
    pub fn set_following(&self, tracker: String, page: PageRef, follows: bool) -> Result<()> {
        let (tracker, page) = self.resolve_page(tracker, page);
        let cached = self.cached_tracker_page(tracker.clone(), page.clone()).map(|p| p.value);
        self.update_followed_authors(&tracker, |authors| {
            authors.retain(|a| !a.has_page(&page));
            if let (true, Some(Page { title, follow: Some(section), .. })) = (follows, cached) {
                let page = PageRef { title: page.title.or(title), ..page };
                authors.push(FollowedAuthor { page, section, works: WatchedList::default() });
            }
        })
    }
}

impl Vendetta {
    fn followed_authors(&self, tracker: &str) -> Result<Vec<FollowedAuthor>> {
        Ok(self.store.setting(&key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    fn update_followed_authors(&self, tracker: &str, change: impl FnOnce(&mut Vec<FollowedAuthor>)) -> Result<()> {
        let mut authors = self.followed_authors(tracker)?;
        change(&mut authors);
        let text = serde_json::to_string(&authors).map_err(CoreError::internal)?;
        self.store.set_setting(&key(tracker), Some(text.as_str()).filter(|_| !authors.is_empty()))
    }
    /// Adds the followed authors of a backup to the existing ones.
    pub(crate) fn add_followed_authors(&self, tracker: &str, from_backup: Vec<FollowedAuthor>) -> Result<()> {
        self.update_followed_authors(tracker, |authors| {
            let new: Vec<_> = from_backup.into_iter().filter(|a| authors.iter().all(|existing| !existing.has_page(&a.page))).collect();
            authors.extend(new);
        })
    }
    /// The followed authors with their trackers. The built-in tracker has those of all trackers.
    fn followed_authors_for(&self, requested_tracker: &str) -> Result<Vec<(String, FollowedAuthor)>> {
        let trackers = if requested_tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![requested_tracker.to_owned()] };
        let mut authors = vec![];
        for tracker in trackers {
            authors.extend(self.followed_authors(&tracker)?.into_iter().map(|a| (tracker.clone(), a)));
        }
        Ok(authors)
    }

    /// Fetches the works of the authors whose last check is a day ago. Pages that can't be reached are tried again the next time.
    pub(crate) async fn check_followed_authors(&self, requested_tracker: &str) -> Result<()> {
        let mut due: Vec<_> = self.followed_authors_for(requested_tracker)?.into_iter().filter(|(_, a)| !is_within(a.works.checked_at, DAY_SECONDS)).collect();
        due.sort_by_key(|(_, a)| a.works.checked_at);
        // If one tracker can't be reached, the authors of the others are still checked.
        let (mut unreachable, mut checked) = (HashSet::new(), 0);
        for (tracker, author) in due {
            if checked == AUTHORS_PER_CHECK || unreachable.contains(&tracker) {
                continue;
            }
            let works = self.fetch_works(&tracker, &author).await;
            if works.as_ref().is_err_and(|e| !describe_error(e.clone()).is_item_specific) {
                unreachable.insert(tracker);
                continue;
            }
            // The error can concern the whole server or only this page. The page counts as checked, so that it doesn't block the others tomorrow.
            if matches!(works, Err(CoreError::Http { status: 500.. })) {
                unreachable.insert(tracker.clone());
            }
            checked += 1;
            // The user may have stopped following the author during the request.
            self.update_followed_authors(&tracker, |authors| if let Some(a) = authors.iter_mut().find(|a| a.has_page(&author.page)) {
                match works {
                    Ok(works) => a.works.record(works, now()),
                    Err(e) => {
                        self.platform.log_warning(LogArea::Trackers, format!("Couldn't look for new series of an author: {}", e.log_text()));
                        a.works.checked_at = now();
                    }
                }
            })?;
        }
        Ok(())
    }
    async fn fetch_works(&self, tracker: &str, author: &FollowedAuthor) -> Result<Vec<SeriesItem>> {
        let mut works = vec![];
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_WORK_PAGES {
            let selected = HashMap::<String, String>::new();
            let mut content: SectionContent = self.call(tracker, "section", (&author.page, &author.section, selected, &cursor)).await?;
            works.extend(content.component.series_lists_mut().into_iter().flat_map(std::mem::take));
            if content.cursor.is_none() || content.cursor == cursor {
                break;
            }
            cursor = content.cursor;
        }
        self.save_mature_ids(tracker, &works)?;
        Ok(works)
    }

    /// The new works of all followed authors, with the author's name as a note. The latest come first.
    pub(super) fn recent_works(&self, requested_tracker: &str) -> Result<Vec<SeriesItem>> {
        let mut works = vec![];
        for (tracker, author) in self.followed_authors_for(requested_tracker)? {
            let note = t::for_you::new_by(author.name());
            for work in &author.works.new_series {
                let item = self.prepare_for_display(&tracker, ListContext::OnPage, vec![work.item.clone()])?;
                works.extend(with_listed_ids(requested_tracker, &tracker, item).into_iter().map(|i| (work.found_at, with_note(i, note.clone()))));
            }
        }
        works.sort_by_key(|(found_at, _)| std::cmp::Reverse(*found_at));
        Ok(works.into_iter().map(|(_, item)| item).collect())
    }
    pub(super) fn followed_author_chips(&self, requested_tracker: &str) -> Result<Vec<Chip>> {
        let chip = |(tracker, author): (String, FollowedAuthor)| {
            let chip = Chip { text: author.name().to_owned(), action: Some(Action::OpenPage { page: author.page }), ..Default::default() };
            with_listed_ids(requested_tracker, &tracker, chip)
        };
        Ok(self.followed_authors_for(requested_tracker)?.into_iter().map(chip).collect())
    }

    /// The new works that there was no notification about yet, until `mark_works_notified`.
    pub(crate) fn unnotified_works(&self, tracker: &str) -> Result<Vec<NewChapters>> {
        let rules = self.privacy_rules()?;
        let library: Vec<_> = self.store.library(tracker)?.into_iter().map(|e| e.item.id).collect();
        let mut works = vec![];
        for author in self.followed_authors(tracker)? {
            let name = author.name().to_owned();
            let mut new = self.prepare_for_display(tracker, ListContext::OnPage, author.works.unnotified())?;
            new.retain(|item| !library.contains(&item.id));
            works.extend(new.into_iter().map(|item| self.notification(&rules, tracker, item, t::news::new_series_by(&name), t::news::BY_AN_AUTHOR_YOU_FOLLOW)));
        }
        Ok(works)
    }
    pub(crate) fn mark_works_notified(&self, tracker: &str) -> Result<()> {
        if self.followed_authors(tracker)?.iter().all(|a| a.works.unnotified().is_empty()) {
            return Ok(());
        }
        self.update_followed_authors(tracker, |authors| authors.iter_mut().for_each(|a| a.works.mark_notified()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures_executor::block_on;

    const PLUGIN: &str = r#"
        const works = WORKS;
        export default {
            page: (ref) => ref.id === "person" ? { title: "Someone", sections: [{ id: "works" }], follow: "works" } : { sections: [{ id: "one" }] },
            section: (page, id, selected, cursor) => {
                const at = Number(cursor ?? 0);
                return { component: { type: "series", items: works.slice(at, at + 2).map((id) => ({ id, title: `Title ${id}` })) }, cursor: at + 2 < works.length ? String(at + 2) : undefined };
            },
        }"#;

    fn tracker() -> String {
        "test".into()
    }
    fn person(title: &str) -> PageRef {
        PageRef { id: "person".into(), title: Some(title.to_owned()).filter(|t| !t.is_empty()), params: HashMap::from([("id".to_owned(), "7".to_owned())]) }
    }

    #[test]
    fn only_works_found_after_the_first_check_are_new() {
        let fixture = Fixture::with(&PLUGIN.replace("WORKS", "['a', 'b', 'c']"));
        let core = fixture.open();
        block_on(async {
            core.install_tracker(tracker(), None).await.unwrap();
            core.fetch_page(tracker(), person("")).await.unwrap();
            core.set_following(tracker(), person(""), true).unwrap();
            assert!(core.is_following(tracker(), person("Another Name")).unwrap());
            core.check_followed_authors("test").await.unwrap();
            assert_eq!((core.recent_works("test").unwrap(), core.followed_author_chips("test").unwrap()[0].text.as_str()), (vec![], "Someone"));

            // A new version of the plugin has more works.
            let let_a_day_pass = |core: &Vendetta| core.update_followed_authors("test", |authors| authors[0].works.checked_at -= DAY_SECONDS).unwrap();
            let js = PLUGIN.replace("WORKS", "['d', 'a', 'b', 'c', 'e']");
            fixture.publish_with(&js, serde_json::json!({ "version": "1.0.1" }));
            core.install_tracker(tracker(), None).await.unwrap();
            core.check_followed_authors("test").await.unwrap();
            assert_eq!(core.recent_works("test").unwrap(), [], "only checked once a day");
            let_a_day_pass(&core);
            core.check_followed_authors("test").await.unwrap();
            let works = core.recent_works("test").unwrap();
            assert_eq!(works.iter().map(|i| (i.id.as_str(), i.note.as_deref().unwrap())).collect::<Vec<_>>(), [("d", "New by Someone"), ("e", "New by Someone")]);

            let notifications = |core: &Vendetta| core.unnotified_works("test").unwrap().into_iter().map(|n| (n.title, n.text)).collect::<Vec<_>>();
            assert_eq!(notifications(&core)[0], ("Title d".to_owned(), "New series by Someone".to_owned()));
            core.mark_works_notified("test").unwrap();
            assert_eq!((notifications(&core).len(), core.recent_works("test").unwrap().len()), (0, 2));
            core.set_following(tracker(), person(""), false).unwrap();
            assert!(!core.is_following(tracker(), person("")).unwrap() && core.recent_works("test").unwrap().is_empty());
        });
    }

    #[test]
    fn an_unreachable_tracker_is_not_asked_again_until_the_next_check() {
        // How many of three authors count as checked.
        let checked_count = |address: &str| {
            let section = "section: (page, id, selected, cursor) => {";
            let requesting_section = format!("section: async (page, id, selected, cursor, ctx) => {{ await ctx.http.json('https://api.example/{address}');");
            let fixture = Fixture::with(&PLUGIN.replace("WORKS", "[]").replace(section, &requesting_section));
            let core = fixture.open();
            block_on(core.install_tracker(tracker(), None)).unwrap();
            for id in ["1", "2", "3"] {
                let page = PageRef { params: HashMap::from([("id".to_owned(), id.to_owned())]), ..person("") };
                block_on(core.fetch_page(tracker(), page.clone())).unwrap();
                core.set_following(tracker(), page, true).unwrap();
            }
            block_on(core.check_followed_authors("test")).unwrap();
            core.followed_authors("test").unwrap().iter().filter(|a| a.works.checked_at > 0).count()
        };
        assert_eq!((checked_count("fine"), checked_count("limited"), checked_count("broken")), (3, 0, 1));
    }

    #[test]
    fn a_page_without_follow_cannot_be_followed() {
        let fixture = Fixture::with(PLUGIN.replace("WORKS", "[]").as_str());
        let core = fixture.open();
        let home = PageRef { id: "home".into(), title: None, params: HashMap::new() };
        block_on(core.install_tracker(tracker(), None)).unwrap();
        block_on(core.fetch_page(tracker(), home.clone())).unwrap();
        core.set_following(tracker(), home.clone(), true).unwrap();
        assert!(!core.is_following(tracker(), home).unwrap());
    }
}
