//! Which chapters are downloaded and removed without being asked for.

use std::collections::{HashMap, HashSet};

use crate::all_sources::BUILT_IN;
use crate::error::Result;
use crate::library::text_search::parse_number;
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::series::chapter_numbers::is_date_number;
use crate::series::chapters::Chapter;
use crate::series::resume::ReadingContinuation;
use crate::store::{Job, JobKind, NewJob};
use crate::{AutoDownload, LibraryEntry, Vendetta};

#[uniffi::export]
impl Vendetta {
    /// Downloads the next unread chapters after `current`, as many as set in the options. `chapters` is newest first.
    pub fn download_ahead(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>, current: String) -> Result<()> {
        let count = self.app_options()?.download_ahead_count as usize;
        if count == 0 {
            return Ok(());
        }
        let index = chapters.iter().position(|c| c.id == current).unwrap_or(0);
        let unread: HashSet<_> = self.chapter_list(tracker.clone(), item.id.clone(), chapters.clone(), self.chapter_list_options(tracker.clone(), item.id.clone())?)?.unread_ids.into_iter().collect();
        // When rereading, the next chapters are downloaded even though they were read.
        let is_rereading = !unread.contains(&current);
        let next = chapters[..index].iter().rev().filter(|c| !c.is_locked && (is_rereading || unread.contains(&c.id))).take(count).cloned().collect();
        let (owner, owner_series) = self.resolve_series(tracker.clone(), item.id.clone());
        self.add_downloads(tracker, item, self.without_local_chapters(&owner, &owner_series, next)?, true)
    }
    /// Adds jobs for all series with auto-download. For after the library was refreshed and after reading.
    pub fn queue_auto_downloads(&self, tracker: String) -> Result<()> {
        let (default, category_options) = (self.app_options()?.auto_download, self.category_options_by_series()?);
        let mut available: HashMap<(String, String), Vec<Chapter>> = HashMap::new();
        for download in self.store.downloads(None)?.into_iter().chain(self.pending_downloads(None)?.into_iter().map(|(_, download)| download)) {
            available.entry((download.tracker, download.item.id)).or_default().push(download.chapter);
        }
        let (mut jobs, series_numbers, mut handled) = (vec![], self.store.series_numbers()?, HashSet::new());
        let trackers = self.trackers_in(tracker)?;
        for tracker in &trackers {
            let library = self.store.cached_library(tracker)?;
            let mut choices: HashMap<String, AutoDownload> = HashMap::new();
            if default.chapter_limit().is_some() || category_options.values().any(|o| o.auto_download.chapter_limit().is_some()) {
                let linked = self.store.series_with_links(tracker)?;
                let is_active_series = |e: &&LibraryEntry| e.tracking.status.is_active() && (tracker == BUILT_IN || linked.contains(&e.item.id));
                choices.extend(library.entries.iter().filter(is_active_series).map(|e| {
                    let from_categories = category_options.get(&(tracker.clone(), e.item.id.clone())).copied().unwrap_or_default();
                    (e.item.id.clone(), from_categories.resolve_auto_download(default))
                }));
            }
            choices.extend(self.store.all_series_options(tracker)?.into_iter().filter(|(_, o)| o.auto_download != AutoDownload::Default).map(|(series, o)| (series, o.auto_download)));
            for (series, choice) in choices {
                let Some(count) = choice.chapter_limit() else { continue };
                // Series on several trackers are only downloaded once.
                if series_numbers.get(&(tracker.clone(), series.clone())).is_some_and(|number| !handled.insert(*number)) {
                    continue;
                }
                // Skips series that already have enough chapters, so that nothing is requested for them.
                let missing = library.get(&series).filter(|e| !is_date_number(e.item.chapter.as_deref())).and_then(|e| {
                    let read = e.last_read_number().unwrap_or(0.0);
                    let position = |c: &Chapter| match &e.volumes {
                        Some(volumes) => volumes.find_by_id(&c.id).map(|at| f64::from(volumes.position(at))),
                        None => parse_number(c.number.as_deref()),
                    };
                    let downloaded = available.get(&(tracker.clone(), series.clone())).map_or(0, |all| all.iter().filter(|c| position(c) > Some(read)).count());
                    Some((e.unread_count? as usize).min(count).saturating_sub(downloaded))
                });
                if missing != Some(0) {
                    jobs.push(NewJob::new(tracker, &series, "", &choice)?);
                }
            }
        }
        // Jobs from before can wait for a long time, and the settings may have changed since.
        let wanted: HashSet<_> = jobs.iter().map(|j| (j.tracker.as_str(), j.series.as_str())).collect();
        let is_outdated = |j: &Job| {
            j.kind == JobKind::AutoDownload && j.key.is_empty() && trackers.contains(&j.tracker) && !wanted.contains(&(j.tracker.as_str(), j.series.as_str()))
        };
        self.store.remove_jobs(self.store.jobs(None)?.into_iter().filter(is_outdated).map(|j| j.id))?;
        let added = self.store.add_jobs(JobKind::AutoDownload, &jobs)?;
        if added > 0 {
            self.platform.log_note(LogArea::Downloads, format!("Looks for chapters of {added} series to download automatically"));
        }
        Ok(())
    }
    /// Whether it's worth looking for new chapters while the app is closed.
    pub fn should_check_in_background(&self) -> Result<bool> {
        let options = self.app_options()?;
        // A backup from an iPhone can have the badge turned on, which Android doesn't support.
        let shows_badge = options.shows_badge && !cfg!(target_os = "android");
        if options.notifies_new_chapters || shows_badge || options.auto_download.chapter_limit().is_some() {
            return Ok(true);
        }
        if self.store.categories_with_options()?.iter().any(|(_, options, series)| !series.is_empty() && options.effective().auto_download.chapter_limit().is_some()) {
            return Ok(true);
        }
        for tracker in self.library_tracker_ids()? {
            if self.store.all_series_options(&tracker)?.values().any(|o| o.auto_download.chapter_limit().is_some()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// Must be called when a chapter was closed. Removes read downloads if the option is on. Automatic downloads are always removed, except for
    /// the last chapter read, so that the user can go back to it.
    pub fn clean_up_after_reading(&self, tracker: String, series: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let read = self.removable_read_chapters(&tracker, &series, self.app_options()?.after_reading.kept_count())?;
        if read.is_empty() { Ok(()) } else { self.remove_downloads(Some(tracker), Some(series), read) }
    }
}

impl Vendetta {
    /// Finds the next chapters of a series and adds those that aren't downloaded.
    pub(crate) async fn run_auto_download(&self, job: &Job) -> Result<()> {
        let (tracker, series) = (job.tracker.as_str(), job.series.as_str());
        let choice = if job.key.is_empty() { self.current_auto_download(tracker, series)? } else { job.parse_data()? };
        let Some(count) = choice.chapter_limit() else { return self.store.remove_jobs([job.id]) };
        let next = self.continue_reading(tracker.to_owned(), series.to_owned(), None, false).await?;
        // The user may have cancelled the job meanwhile.
        if !self.store.has_job(job.id)? {
            return Ok(());
        }
        if let Some(next) = next {
            self.queue_next_chapters(job, count, next)?;
        }
        self.store.remove_jobs([job.id])
    }
    /// The choice for a series by the settings of now, by the same rules as in `queue_auto_downloads`.
    fn current_auto_download(&self, tracker: &str, series: &str) -> Result<AutoDownload> {
        let own = self.store.series_options(tracker, series)?.auto_download;
        if own != AutoDownload::Default {
            return Ok(own);
        }
        let is_active = self.store.entry(tracker, series)?.is_some_and(|e| e.tracking.status.is_active());
        if !is_active || tracker != BUILT_IN && self.store.source_links(tracker, series)?.is_empty() {
            return Ok(AutoDownload::Off);
        }
        let from_categories = self.category_options_by_series()?.get(&(tracker.to_owned(), series.to_owned())).copied().unwrap_or_default();
        Ok(from_categories.resolve_auto_download(self.app_options()?.auto_download))
    }
    fn queue_next_chapters(&self, job: &Job, count: usize, next: ReadingContinuation) -> Result<()> {
        let (tracker, series) = (job.tracker.as_str(), job.series.as_str());
        let end = next.chapters.iter().position(|c| c.id == next.chapter.id).map_or(0, |p| p + 1);
        let states = self.download_states(tracker.to_owned(), series.to_owned())?;
        let chapters: Vec<_> = next.chapters[..end].iter().rev().filter(|c| !c.is_locked).take(count).cloned().collect();
        let is_automatic = job.key.is_empty();
        if !is_automatic {
            // Automatic downloads of these chapters now count as requested by the user.
            self.store.mark_downloads_requested(tracker, series, &chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>())?;
        }
        let chapters = chapters.into_iter().filter(|c| !states.contains_key(&c.id)).collect();
        let chapters = self.without_local_chapters(tracker, series, chapters)?;
        if chapters.is_empty() {
            return Ok(());
        }
        let item = match self.store.entry(tracker, series)? {
            Some(entry) => entry.item,
            None => next.info.item(None),
        };
        self.add_downloads(tracker.to_owned(), item, chapters, is_automatic)
    }
    /// The downloaded chapters of a series that were read and can be removed, last read first. `kept` is how many read chapters to keep, or
    /// `None` to keep all. Automatic downloads are always included, except for the last chapter read.
    pub(super) fn removable_read_chapters(&self, tracker: &str, series: &str, kept: Option<usize>) -> Result<Vec<String>> {
        let downloaded: HashMap<_, _> = self.store.downloads(Some((tracker, series)))?.into_iter().map(|download| (download.chapter.id, download.is_automatic)).collect();
        if downloaded.is_empty() || kept.is_none() && !downloaded.values().any(|is_automatic| *is_automatic) {
            return Ok(vec![]);
        }
        // The option for bookmarked chapters is only visible if read downloads are removed, so otherwise they are always kept.
        let bookmarked: HashSet<_> = match self.app_options()?.keeps_bookmarked_downloads || kept.is_none() {
            true => self.bookmarks(tracker.to_owned(), Some(series.to_owned()))?.into_iter().map(|b| b.chapter).collect(),
            false => HashSet::new(),
        };
        Ok(self.series_history(tracker.to_owned(), series.to_owned())?.into_iter()
            .filter(|r| r.is_finished && downloaded.contains_key(&r.chapter))
            .map(|r| r.chapter)
            .enumerate()
            .filter(|(i, c)| (kept.is_some_and(|kept| *i >= kept) || downloaded[c] && *i > 0) && !bookmarked.contains(c))
            .map(|(_, c)| c)
            .collect())
    }
}
