//! Merges the chapter lists of all sources that are linked to a series into one.

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::pin::pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::future::{Either, join_all, select};
use futures_util::{StreamExt, TryStreamExt, stream};
use futures_timer::Delay;

use crate::all_sources::to_uploads;
use crate::awaited::{is_awaited, run_awaited};
use crate::downloads::DownloadRecord;
use crate::jobs::lock;
use crate::library::text_search::parse_number;
use crate::log::{LogArea, LogOption, mark_title};
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::series::chapter_numbers::implausible_number;
use crate::series::chapters::{Chapter, Upload, Uploads, normalize_number};
use crate::sources::chapter_matching::{SourceChapter, learned_offset};
use crate::sources::chapter_order::newest_first;
use crate::sources::locked_chapters::mark_locked_chapters;
use crate::sources::moved_pages::is_page_gone;
use crate::sources::{SourceLink, SourceBackend};
use crate::store::{ChapterListKey, is_within};
use crate::{CoreError, Result, Vendetta, describe_error};

/// Maximum age of the list of the preferred source, so that two screens don't request it twice.
pub(crate) const PREFERRED_SOURCE_MAX_AGE_SECONDS: i64 = 60;
/// Maximum age of the lists of all sources but the preferred one. They only fill its gaps.
const OTHER_SOURCES_MAX_AGE_SECONDS: i64 = 6 * 3600;
/// How long the user waits for the other sources if their lists are cached. The next check in the background has more patience.
const OTHER_SOURCES_PATIENCE: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(5) };
/// More linked sources are ignored, as every one means another request.
const MAX_SOURCES: usize = 6;
/// Concurrent requests to all sources together, and to each one.
const MAX_REQUESTS: usize = 9;
const MAX_REQUESTS_PER_SOURCE: usize = 3;
/// Smaller gaps are not reported: translations are nearly always a chapter or two behind.
const MIN_REPORTED_GAP: u32 = 3;

pub(crate) type SourceChapters = (SourceLink, Vec<SourceChapter>);

/// How a source shows that it doesn't have the page of a series anymore.
enum GonePage {
    /// It says so.
    Reported(CoreError),
    /// It suddenly lists no chapters.
    Empty,
}

impl Vendetta {
    /// The cached lists, without any request.
    pub(crate) fn cached_chapter_lists(&self, links: &[SourceLink]) -> Result<Vec<SourceChapters>> {
        links.iter().take(MAX_SOURCES).map(|link| {
            let chapters = match link.backend {
                SourceBackend::LocalFiles => self.files().source_chapters(&link.manga).unwrap_or_default(),
                _ => self.store.cached_chapter_list(&ChapterListKey::from(link))?.map(|k| k.chapters).unwrap_or_default(),
            };
            Ok((link.clone(), chapters))
        }).collect()
    }
    /// Fetches the list of the preferred source, and those of the others if they are old. If a request fails, the cached list stays.
    /// Returns an error if the preferred source fails and no other source has chapters.
    pub(crate) async fn fetch_chapter_lists(&self, links: &[SourceLink]) -> Result<Vec<SourceChapters>> {
        self.fetch_lists_and_check_page(links).await.0
    }
    /// Fetches the lists of the sources that are linked to a series. If the preferred source doesn't have its page anymore, looks for it there.
    pub(crate) async fn fetch_chapter_lists_of(&self, tracker: &str, series: &str, links: &[SourceLink]) -> Result<Vec<SourceChapters>> {
        let (lists, gone) = self.fetch_lists_and_check_page(links).await;
        let (owner, id) = self.resolve_series(tracker.to_owned(), series.to_owned());
        if let Some((link, page)) = links.first().zip(gone) {
            if self.replace_gone_page(tracker, series, link).await.is_some() {
                return self.fetch_chapter_lists(&self.source_links(tracker.to_owned(), series.to_owned())?).await;
            }
            if let GonePage::Reported(error) = page {
                self.note_failed_checks(&owner, &[(links, &id)], &error);
            }
        } else if lists.is_ok() {
            self.note_answered_check(&owner, &id);
        }
        lists
    }
    /// Also returns whether the preferred source doesn't have the page of the series anymore.
    async fn fetch_lists_and_check_page(&self, links: &[SourceLink]) -> (Result<Vec<SourceChapters>>, Option<GonePage>) {
        let mut lists = match self.cached_chapter_lists(links) {
            Ok(lists) => lists,
            Err(e) => return (Err(e), None),
        };
        let others = join_all(lists.iter().skip(1).map(|(link, cached)| async move {
            // Their site checks don't concern the user.
            let request = pin!(run_awaited(false, self.chapters_with_max_age(link.clone(), OTHER_SOURCES_MAX_AGE_SECONDS)));
            if !is_awaited() || cached.is_empty() {
                return request.await.unwrap_or_else(|_| cached.clone());
            }
            match select(request, Delay::new(OTHER_SOURCES_PATIENCE)).await {
                Either::Left((Ok(chapters), _)) => chapters,
                Either::Left((Err(_), _)) | Either::Right(_) => cached.clone(),
            }
        }));
        let preferred = async {
            match links.first() {
                Some(link) => self.request_chapters(link.clone(), PREFERRED_SOURCE_MAX_AGE_SECONDS).await.map(Some),
                None => Ok(None),
            }
        };
        let (preferred, others) = futures_util::future::join(preferred, others).await;
        for ((_, list), chapters) in lists.iter_mut().skip(1).zip(others) {
            *list = chapters;
        }
        match preferred {
            Ok(Some((chapters, has_none_now))) => {
                lists[0].1 = chapters;
                (Ok(lists), has_none_now.then_some(GonePage::Empty))
            }
            Ok(None) => (Ok(lists), None),
            Err(e) => {
                let gone = is_page_gone(&e).then(|| GonePage::Reported(e.clone()));
                (if lists.iter().skip(1).all(|(_, l)| l.is_empty()) { Err(e) } else { Ok(lists) }, gone)
            }
        }
    }
    /// Fills the gaps of the first list with chapters of the others. `tracker` and `series` own the links.
    pub(crate) fn merge_chapter_lists(&self, tracker: &str, series: &str, lists: &[SourceChapters]) -> Result<Uploads> {
        let chapter_offset = self.chapter_offset(tracker, series)?;
        let mut others = vec![];
        for (link, list) in lists.iter().skip(1) {
            // A source with other numbers would add chapters that the list already has. If the first source has other numbers itself, the
            // others can't be compared with it.
            if chapter_offset == 0 && learned_offset(&self.store.chapter_matches(tracker, series, link)?) == 0 {
                others.push((link, list));
            }
        }
        let first = lists.first().map(|(_, list)| to_uploads(list)).unwrap_or_default();
        let merged = others.into_iter().fold(first, |all, (link, list)| fill_gaps(all, link, to_uploads(list)));
        Ok(Uploads { of_source: true, implausible_number: implausible_number(lists), ..merged })
    }
    /// Adds downloaded chapters that no source lists anymore, and marks those that are locked.
    pub(crate) fn add_downloaded_chapters(&self, tracker: &str, series: &str, language: &str, mut chapters: Vec<Chapter>) -> Result<Vec<Chapter>> {
        let listed_ids: HashSet<String> = chapters.iter().map(|c| c.id.clone()).collect();
        let downloads = self.store.downloads(Some((tracker, series)))?.into_iter().filter(|download| !listed_ids.contains(&download.chapter.id));
        for DownloadRecord { chapter, .. } in downloads.filter(|download| download.chapter.language.is_empty() || download.chapter.language == language) {
            let index = insertion_index(chapter.number.as_deref(), &chapters, |c| c.number.as_deref());
            chapters.insert(index, Chapter { is_unavailable: true, ..chapter });
        }
        self.mark_locks(tracker, series, &mut chapters)?;
        Ok(chapters)
    }
}

impl Vendetta {
    // parity: chapters.locked
    fn mark_locks(&self, tracker: &str, series: &str, chapters: &mut [Chapter]) -> Result<()> {
        // With an offset, the numbers of the sources belong to other chapters.
        if self.chapter_offset(tracker, series)? != 0 {
            return Ok(());
        }
        let mut lists = self.cached_chapter_lists(&self.source_links(tracker.to_owned(), series.to_owned())?)?;
        for (link, list) in &mut lists {
            if list.iter().any(SourceChapter::is_locked) && learned_offset(&self.store.chapter_matches(tracker, series, link)?) != 0 {
                list.clear();
            }
        }
        let downloaded = self.store.downloads(Some((tracker, series)))?.into_iter().map(|download| download.chapter.id).collect();
        mark_locked_chapters(chapters, &lists, &downloaded);
        Ok(())
    }
    /// Fetches the chapters of many series and calls `on_fetched` after each, so that the work can be interrupted. Requests to different
    /// sources run in parallel, with a limit for each source. If a source is unreachable, the rest of its series are skipped.
    /// Returns whether any request succeeded, and the last error.
    pub(crate) async fn fetch_chapters_of_many(
        &self,
        tracker: &str,
        links_by_series: Vec<(Vec<SourceLink>, String)>,
        on_fetched: impl Fn(&str, &[SourceChapters]) -> Result<()>,
    ) -> Result<(bool, Option<CoreError>)> {
        let (count, failed_count, started_at) = (links_by_series.len(), AtomicUsize::new(0), Instant::now());
        let mut queues: Vec<((SourceBackend, String), Mutex<VecDeque<_>>)> = vec![];
        for (links, series) in links_by_series {
            let Some(source) = links.first().map(|l| (l.backend, l.source.clone())) else { continue };
            match queues.iter().find(|(name, _)| *name == source) {
                Some((_, queue)) => lock(queue).push_back((links, series)),
                None => queues.push((source, Mutex::new(VecDeque::from([(links, series)])))),
            }
        }
        let outcome = Mutex::new((false, None));
        let gone_pages = Mutex::new(vec![]);
        // Every source gets its first worker before any source gets a second one.
        let workers = (0..MAX_REQUESTS_PER_SOURCE).flat_map(|_| &queues).map(|(_, queue)| async {
            loop {
                let Some((links, series)) = lock(queue).pop_front() else { return Ok::<_, CoreError>(()) };
                let (lists, gone) = self.fetch_lists_and_check_page(&links).await;
                match lists {
                    Ok(lists) => {
                        match &gone {
                            Some(GonePage::Reported(e)) => self.note_failed_checks(tracker, &[(&links, &series)], e),
                            Some(GonePage::Empty) | None => self.note_answered_check(tracker, &series),
                        }
                        lock(&outcome).0 = true;
                        on_fetched(&series, &lists)?;
                    }
                    Err(e) => {
                        self.platform.log_warning(LogArea::Sources, format!("No chapters of {}: {}", mark_title(&series), e.log_text()));
                        failed_count.fetch_add(1, Ordering::Relaxed);
                        let skipped = if describe_error(e.clone()).is_item_specific { VecDeque::new() } else { std::mem::take(&mut *lock(queue)) };
                        let failed: Vec<_> = std::iter::once((links.as_slice(), series.as_str())).chain(skipped.iter().map(|(links, series)| (links.as_slice(), series.as_str()))).collect();
                        self.note_failed_checks(tracker, &failed, &e);
                        lock(&outcome).1 = Some(e);
                    }
                }
                if let Some(link) = links.into_iter().next().filter(|_| gone.is_some()) {
                    lock(&gone_pages).push((series, link));
                }
            }
        }).collect::<Vec<_>>();
        stream::iter(workers).buffer_unordered(MAX_REQUESTS).try_collect::<()>().await?;
        for (series, link) in self.due_page_searches(gone_pages.into_inner().unwrap_or_else(|e| e.into_inner()))? {
            if self.search_due_page(tracker, &series, &link).await?.is_some()
                && let Ok(lists) = self.fetch_chapter_lists(&self.source_links(tracker.to_owned(), series.clone())?).await
            {
                lock(&outcome).0 = true;
                on_fetched(&series, &lists)?;
            }
        }
        if count > 0 {
            self.platform.log_note(LogArea::Sources, format!("Checked the chapters of {count} series in {} ms, {} failed", started_at.elapsed().as_millis(), failed_count.load(Ordering::Relaxed)));
        }
        Ok(outcome.into_inner().unwrap_or_else(|e| e.into_inner()))
    }
}

#[uniffi::export]
impl Vendetta {
    /// How many chapters the linked sources are behind the tracker, if the gap is large enough to report and has grown since the user
    /// dismissed the message.
    pub fn missing_in_sources_count(&self, tracker: String, series: String) -> Result<Option<u32>> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        let lists = self.cached_chapter_lists(&links)?;
        let latest_at_tracker = self.cached_series(tracker.clone(), series.clone()).and_then(|c| parse_number(c.value.info.latest_chapter.as_deref()));
        let options = self.series_options(tracker.clone(), series.clone())?;
        let (tracker, series) = self.resolve_series(tracker, series);
        let Some((latest, (latest_in_sources, _))) = latest_at_tracker.zip(self.latest_corrected_chapter(&tracker, &series, &lists)?) else { return Ok(None) };
        let chapter_offset = self.chapter_offset(&tracker, &series)?;
        // A source with other numbers can't be compared, unless the user has set the offset.
        if chapter_offset == 0 && links.first().is_none_or(|l| self.store.chapter_matches(&tracker, &series, l).map_or(true, |c| learned_offset(&c) != 0)) {
            return Ok(None);
        }
        let gap = (latest - parse_number(Some(&latest_in_sources)).map_or(latest, |n| n + f64::from(chapter_offset))).floor().max(0.0) as u32;
        let acknowledged = options.acknowledged_missing_count;
        let is_reported = gap >= MIN_REPORTED_GAP && gap >= acknowledged.saturating_add(if acknowledged > 0 { MIN_REPORTED_GAP } else { 0 });
        Ok(is_reported.then_some(gap))
    }
}

/// The highest chapter number in all lists, with its release date.
pub(crate) fn latest_chapter_in(lists: &[SourceChapters]) -> Option<(String, String)> {
    let latest_of_each = lists.iter().filter_map(|(_, list)| crate::all_sources::latest_chapter(list));
    latest_of_each.reduce(|a, b| if parse_number(Some(&b.0)) > parse_number(Some(&a.0)) { b } else { a })
}

/// How many whole numbers are missing between the first and the last chapter.
pub(crate) fn missing_chapter_count(list: &[SourceChapter]) -> u32 {
    let numbers: BTreeSet<i64> = list.iter().filter_map(|c| parse_number(c.number.as_deref())).filter(|n| (0.0..CHAPTER_NUMBER_LIMIT).contains(n)).map(|n| n.floor() as i64).collect();
    numbers.iter().zip(numbers.iter().skip(1)).map(|(a, b)| (b - a - 1) as u32).sum()
}

/// The index at which a chapter number belongs in a list with the newest first.
pub(crate) fn insertion_index<T>(label: Option<&str>, list: &[T], number_of: impl Fn(&T) -> Option<&str>) -> usize {
    let Some(target) = parse_number(label) else { return list.len() };
    list.iter().position(|c| parse_number(number_of(c)).is_some_and(|n| n < target)).unwrap_or(list.len())
}

/// Inserts the chapters of `added` that `list` doesn't have, and names their source.
fn fill_gaps(mut list: Uploads, link: &SourceLink, added: Uploads) -> Uploads {
    let with_source = |u: Upload| Upload { source: Some(link.source_name.clone()), ..u };
    if list.uploads.is_empty() {
        return Uploads { uploads: added.uploads.into_iter().map(with_source).collect(), ..added };
    }
    // Numbers aren't unique if they restart with each volume.
    if list.volumes_restart || added.volumes_restart {
        return list;
    }
    let listed_numbers: HashSet<String> = list.uploads.iter().filter_map(|u| u.number.as_deref().map(normalize_number)).collect();
    for upload in added.uploads {
        if upload.number.as_deref().is_none_or(|n| listed_numbers.contains(&normalize_number(n))) {
            continue;
        }
        let index = insertion_index(upload.number.as_deref(), &list.uploads, |u| u.number.as_deref());
        list.uploads.insert(index, with_source(upload));
    }
    list
}

impl Vendetta {
    /// The chapter list of a source. Fetches it if the cached one is older than `max_age_seconds`.
    pub(crate) async fn chapters_with_max_age(&self, link: SourceLink, max_age_seconds: i64) -> Result<Vec<SourceChapter>> {
        Ok(self.request_chapters(link, max_age_seconds).await?.0)
    }
    /// The chapter list, and whether the source suddenly has no chapters. The list is the cached one then.
    async fn request_chapters(&self, link: SourceLink, max_age_seconds: i64) -> Result<(Vec<SourceChapter>, bool)> {
        // Local files need no cache, and the list changes as soon as the user adds a file.
        if link.backend == SourceBackend::LocalFiles {
            return Ok((self.provider(link.backend)?.fetch_chapters(&link).await?, false));
        }
        let key = ChapterListKey::from(&link);
        let cached = self.store.cached_chapter_list(&key)?;
        if let Some(fresh) = cached.as_ref().filter(|k| is_within(k.checked_at, max_age_seconds)) {
            return Ok((fresh.chapters.clone(), false));
        }
        // The new list can give its chapters other ids, but the reader goes on with those that it has. The next start of the app is soon enough.
        let is_being_read = || lock(&self.job_state.opened_chapters).values().any(|(l, _)| ChapterListKey::from(l) == key);
        if let Some(cached) = cached.as_ref().filter(|_| is_being_read()) && self.store.has_positions_as_numbers(&key)? {
            return Ok((cached.chapters.clone(), false));
        }
        let started_at = Instant::now();
        let chapters = newest_first(self.provider(link.backend)?.fetch_chapters(&link).await?);
        let message = || format!("{} has {} chapters of {}, loaded in {} ms", link.source_name, chapters.len(), mark_title(&link.title), started_at.elapsed().as_millis());
        // The library has hundreds of series, which are all checked in the background.
        if is_awaited() { self.platform.log_note(LogArea::Sources, message()) } else { self.platform.log_detail(LogOption::Sources, LogArea::Sources, message) }
        if self.save_chapter_list(&key, &chapters)? {
            return Ok((chapters, false));
        }
        self.platform.log_warning(LogArea::Sources, format!("{} suddenly has only {} chapters of {}, or no numbers, so the cached list stays", link.source_name, chapters.len(), mark_title(&link.title)));
        Ok((cached.map(|k| k.chapters).unwrap_or_default(), chapters.is_empty()))
    }
    /// Returns false if the cached list stays.
    pub(crate) fn save_chapter_list(&self, key: &ChapterListKey, chapters: &[SourceChapter]) -> Result<bool> {
        let had_other_numbers = self.store.has_positions_as_numbers(key)?;
        let Some(moved) = self.store.replace_chapter_list(key, chapters)? else { return Ok(false) };
        self.move_download_folders(moved);
        if had_other_numbers {
            lock(&self.job_state.renumbered_lists).insert(key.clone());
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::group_uploads;

    fn list(numbers: &[&str]) -> Uploads {
        to_uploads(&numbers.iter().map(|n| SourceChapter { id: format!("x{n}"), name: String::new(), number: Some((*n).into()), volume: None, group: None, released_at: None, detail: None }).collect::<Vec<_>>())
    }
    fn link(name: &str) -> SourceLink {
        SourceLink { backend: SourceBackend::Device, source: name.into(), source_name: name.into(), manga: "m".into(), title: String::new(), cover: None, detail: None }
    }

    #[test]
    fn other_sources_fill_the_gaps() {
        let all = fill_gaps(list(&["7", "6", "3", "2"]), &link("B"), list(&["9", "8", "7", "4", "3.0", "1"]));
        let all = fill_gaps(all, &link("C"), list(&["10", "9", "5"]));
        let from = group_uploads(all).into_iter().map(|c| (c.number.unwrap(), c.uploads.into_iter().filter_map(|u| u.source).collect::<String>())).collect::<Vec<_>>();
        let expected = [("10", "C"), ("9", "B"), ("8", "B"), ("7", ""), ("6", ""), ("5", "C"), ("4", "B"), ("3", ""), ("2", ""), ("1", "B")];
        assert_eq!(from, expected.map(|(n, s)| (n.to_owned(), s.to_owned())));
        assert_eq!(fill_gaps(list(&[]), &link("B"), list(&["1"])).uploads[0].source.as_deref(), Some("B"));
    }
}
