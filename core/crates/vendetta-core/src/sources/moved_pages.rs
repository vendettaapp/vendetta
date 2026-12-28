//! Finds a series again whose page at its source is gone, for instance because the site has changed its urls.

use crate::all_sources::{BUILT_IN, latest_chapter};
use crate::error::SourceFault;
use crate::library::text_search::parse_number;
use crate::log::LogArea;
use crate::sources::{SourceBackend, SourceLink};
use crate::store::{ChapterListKey, begin_action};
use crate::{CoreError, Result, Vendetta};

/// The setting with the pages that were replaced, as pairs of the old and the new one.
const REPLACED_PAGES: &str = "replaced-pages";
const MAX_REPLACED_PAGES: usize = 300;

/// Whether the error means that the source doesn't have the series anymore.
pub(crate) fn is_page_gone(error: &CoreError) -> bool {
    matches!(error, CoreError::Http { status: 404 | 410 } | CoreError::Source { fault: SourceFault::NotFound, .. })
}

impl Vendetta {
    /// The link to use instead of `gone`, whose page the source doesn't have anymore. Searches the same source, and replaces the link if one
    /// result is certainly the series. This is listed in the recent changes. If the user undoes it, it isn't done again.
    pub(crate) async fn replace_gone_page(&self, tracker: &str, series: &str, gone: &SourceLink) -> Option<SourceLink> {
        self.try_to_replace_page(tracker, series, gone).await.unwrap_or_else(|e| {
            self.platform.log_warning(LogArea::Sources, format!("No new page of a series at {}: {}", gone.source_name, e.log_text()));
            None
        })
    }
    async fn try_to_replace_page(&self, tracker: &str, series: &str, gone: &SourceLink) -> Result<Option<SourceLink>> {
        let (tracker, series) = self.resolve_series(tracker.to_owned(), series.to_owned());
        let is_only_opened = tracker == BUILT_IN && self.store.entry(&tracker, &series)?.is_none();
        if gone.backend == SourceBackend::LocalFiles || is_only_opened || !self.app_options()?.links_sources_automatically {
            return Ok(None);
        }
        let titles = Some(gone.title.clone()).filter(|t| !t.is_empty()).into_iter().collect();
        let mut query = self.series_query(&tracker, &series, titles)?;
        // The new page should have about as many chapters as the old one had.
        let latest = self.store.cached_chapter_list(&ChapterListKey::from(gone))?.and_then(|list| parse_number(Some(&latest_chapter(&list.chapters)?.0)));
        query.latest_chapter = query.latest_chapter.into_iter().chain(latest).reduce(f64::max);
        let Some(source) = self.reading_sources(gone.backend).await?.into_iter().find(|s| s.id == gone.source) else { return Ok(None) };
        let Some((new, _)) = self.find_certain_match(&source, &query).await? else { return Ok(None) };

        let current = self.source_links(tracker.clone(), series.clone())?;
        if !current.iter().any(|l| l.source == gone.source && l.manga == gone.manga) {
            // The page and the chapters are requested at the same time, and one of them was first.
            return Ok(current.into_iter().find(|l| l.source == new.source && l.manga == new.manga));
        }
        let replaced = (format!("{} {}", gone.source, gone.manga), new.manga.clone());
        let mut all: Vec<(String, String)> = self.load_json(REPLACED_PAGES)?;
        if new.manga == gone.manga || all.contains(&replaced) {
            return Ok(None);
        }
        all.push(replaced);
        all.drain(..all.len().saturating_sub(MAX_REPLACED_PAGES));
        self.store_json(REPLACED_PAGES, &all)?;

        let was_preferred = current.first().is_some_and(|l| l.source == gone.source && l.manga == gone.manga);
        let _action = begin_action()?;
        self.save_source_link(tracker.clone(), series.clone(), &new)?;
        self.store.remove_source_link(&tracker, &series, gone)?;
        if !was_preferred {
            // Linking makes a source the preferred one.
            for link in current.iter().rev().filter(|l| *l != gone) {
                self.store.add_source_link(&tracker, &series, link)?;
            }
        }
        Ok(Some(new))
    }
}
