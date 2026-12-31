//! Fetches the pages of the chapters in the queue.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, Result};
use crate::jobs::{lock, source_lane};
use crate::log::{LogArea, LogOption};
use crate::net::HttpRequest;
use crate::sources::SourceLink;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter};
use crate::sources::extensions::SCHEME;
use crate::store::{Job, JobKind};
use crate::t;
use crate::{Vendetta, describe_error};
use super::{DownloadRecord, downloaded_page_count, page_path};

/// With more pages than this that fail, the whole chapter is broken.
const MAX_FAILED_PAGES: usize = 5;

impl Vendetta {
    /// Runs a download job: downloads the next pages. Sets `used_source` to the source that was used.
    pub(crate) async fn fetch_next_pages(&self, job: &mut Job, max_concurrent: usize, used_source: &mut Option<SourceLink>) -> Result<()> {
        let mut download: DownloadRecord = job.parse_data()?;
        let folder = self.download_folder(&download);
        let known_page_count = downloaded_page_count(&folder);
        let result = self.fetch_pages(job, &mut download, &folder, max_concurrent, used_source).await;
        let page_count = downloaded_page_count(&folder);
        let is_done = matches!(result, Ok(true)) && page_count == download.page_count;
        if result.is_err() || is_done {
            self.end_attempt(&folder);
        }
        if is_done {
            download.total_bytes = fs::read_dir(&folder)?.flatten().filter_map(|f| Some(f.metadata().ok()?.len())).sum();
            self.platform.log_note(LogArea::Downloads, format!("Downloaded {}, {} pages, {} KB", download.log_name(), download.page_count, download.total_bytes / 1000));
        }
        // An attempt in which only pages failed counts, or it would be repeated forever.
        if matches!(result, Ok(false)) || result.is_ok() && page_count > known_page_count {
            job.attempts = 0;
        }
        job.data = serde_json::to_string(&download).map_err(CoreError::internal)?;
        let is_saved = if is_done { self.store.finish_download(job.id, &download)? } else { self.store.save_job(job)? };
        // The user may have removed the download meanwhile. The pages are only deleted if they haven't added it again since.
        let series = Some((download.tracker.as_str(), download.item.id.as_str()));
        if !is_saved && !self.store.jobs(series)?.iter().any(|j| j.kind == JobKind::Download && j.key == download.chapter.id) && !self.store.downloads(series)?.iter().any(|d| d.chapter.id == download.chapter.id) {
            self.delete_folder(&folder);
        }
        result.map(|_| ())
    }
    /// Downloads the next pages. Returns `false` if the job was removed or now waits for another source.
    async fn fetch_pages(
        &self,
        job: &mut Job,
        download: &mut DownloadRecord,
        folder: &Path,
        max_concurrent: usize,
        used_source: &mut Option<SourceLink>,
    ) -> Result<bool> {
        *used_source = download.source.as_ref().map(|(link, _)| link.clone());
        let cached = lock(&self.job_state.page_urls).get(folder).cloned().filter(|a| download.source.is_some() && download.page_count == a.len() as u32);
        let urls = match cached {
            Some(urls) => urls,
            None => {
                let Some((link, source, urls)) = self.find_chapter_source(job, download, used_source).await? else { return Ok(false) };
                // If the user has removed the download meanwhile, the folder may belong to a newer one.
                if !self.store.has_job(job.id)? {
                    return Ok(false);
                }
                // Pages of another version of the chapter can't be combined with these.
                if download.page_count != urls.len() as u32 || download.source.as_ref().is_none_or(|(l, c)| *l != link || c.id != source.id) {
                    let _ = fs::remove_dir_all(folder);
                }
                (download.source, download.page_count) = (Some((link, source)), urls.len() as u32);
                self.platform.log_note(LogArea::Downloads, format!("Downloads {} from {}, {} pages", download.log_name(), download.source.as_ref().map_or("", |(l, _)| &l.source_name), urls.len()));
                lock(&self.job_state.page_urls).insert(folder.to_owned(), urls.clone());
                urls
            }
        };
        fs::create_dir_all(folder)?;
        let mut failed = lock(&self.job_state.failed_pages).get(folder).cloned().unwrap_or_default();
        let missing = |failed: &BTreeMap<usize, CoreError>| (0..urls.len()).filter(|i| !failed.contains_key(i) && !page_path(folder, *i).exists()).collect::<Vec<_>>();
        let batch: Vec<_> = missing(&failed).into_iter().take(max_concurrent).collect();
        let results = futures_util::future::join_all(batch.iter().map(|i| self.download_page(&urls[*i], page_path(folder, *i)))).await;
        let has_pages = downloaded_page_count(folder) > 0;
        for (index, result) in batch.into_iter().zip(results) {
            self.platform.log_detail(LogOption::Downloads, LogArea::Downloads, || format!("Page {} of {}: {}", index + 1, download.log_name(), result.as_ref().map_or_else(CoreError::log_text, |()| "saved".into())));
            match result {
                Ok(()) => {}
                // One page that is broken at the source shouldn't keep the others from being downloaded.
                Err(e) if has_pages && failed.len() < MAX_FAILED_PAGES && describe_error(e.clone()).is_item_specific => drop(failed.insert(index, e)),
                Err(e) => return Err(e),
            }
        }
        if missing(&failed).is_empty() && let Some((_, e)) = failed.pop_first() {
            return Err(e);
        }
        if !failed.is_empty() {
            lock(&self.job_state.failed_pages).insert(folder.to_owned(), failed);
        }
        Ok(true)
    }
    /// The first source with the chapter, in the user's order. `None` if only a source in backoff may have it, whose lane the job then waits in.
    async fn find_chapter_source(
        &self,
        job: &mut Job,
        download: &DownloadRecord,
        used_source: &mut Option<SourceLink>,
    ) -> Result<Option<(SourceLink, SourceChapter, Vec<String>)>> {
        *used_source = None;
        let (links, unavailable) = self.available_links(&download.tracker, &download.item.id)?;
        let missing = if links.is_empty() { t::downloads::NO_SOURCE_IS_LINKED } else { t::downloads::THE_SOURCES_DONT_HAVE_THIS_CHAPTER };
        let mut first_error = None;
        for link in links {
            let found = async {
                let found = self.match_source_chapter(download.tracker.clone(), download.item.id.clone(), link.clone(), download.chapter.clone(), None).await?;
                let ChapterMatch::Found { index } = found.result else { return Ok(None) };
                let source = found.chapters[index as usize].clone();
                let pages = self.fetch_chapter_pages(link.clone(), source.clone()).await?;
                Ok(Some((source, pages)))
            };
            match found.await {
                Ok(Some((source, pages))) => {
                    // Puts the preferred source into backoff, so that it isn't tried again for the next chapter.
                    if let Some((link, e)) = first_error {
                        self.record_failure(&source_lane(&link), &e)?;
                    }
                    *used_source = Some(link.clone());
                    return Ok(Some((link, source, pages)));
                }
                Ok::<_, CoreError>(None) => {}
                Err(e) if e.is_offline() => return Err(e),
                // The error of the first source is returned. For the others, it is only recorded.
                Err(e) if first_error.is_none() => first_error = Some((link, e)),
                Err(e) => self.record_failure(&source_lane(&link), &e)?,
            }
        }
        if let Some((link, e)) = first_error {
            *used_source = Some(link);
            return Err(e);
        }
        let Some(unavailable) = unavailable else { return Err(CoreError::plugin(missing.get())) };
        job.lane = Some(source_lane(&unavailable));
        Ok(None)
    }
    async fn download_page(&self, url: &str, path: PathBuf) -> Result<()> {
        let data = if url.starts_with(SCHEME) {
            self.fetch_extension_image(url.to_owned(), false).await?
        } else {
            let request = HttpRequest { timeout_seconds: 90, ..HttpRequest::get(url) };
            self.platform.http(request).await?.check(url)?.body
        };
        // Some sites send an error page instead of the image.
        if data.is_empty() || matches!(data.trim_ascii_start().first(), None | Some(b'<' | b'{')) {
            return Err(CoreError::plugin(t::downloads::THE_SOURCE_SENT_SOMETHING_THAT_ISNT.get()));
        }
        let temporary = path.with_extension("part");
        fs::write(&temporary, data)?;
        Ok(fs::rename(temporary, path)?)
    }
}
