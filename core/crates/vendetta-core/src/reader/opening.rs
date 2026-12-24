//! Where a chapter comes from when it is opened: from this device, or the first of its sources that has it.

use crate::sources::matching::{ChapterMatch, SourceChapter};
use crate::sources::{ChapterLookup, SourceLink};
use crate::t;
use crate::{Chapter, CoreError, Result, Vendetta};

#[derive(Debug, Clone, uniffi::Enum)]
pub enum OpenedChapter {
    /// `files` are paths on this device.
    Downloaded { link: SourceLink, source: SourceChapter, files: Vec<String> },
    /// `pages` are addresses. `index` is its place in `lookup`.
    Found { link: SourceLink, lookup: ChapterLookup, index: u32, pages: Vec<String> },
    /// No source has an obvious counterpart, so the reader picks one.
    Unsure { link: SourceLink, lookup: ChapterLookup },
}

#[uniffi::export]
impl Vendetta {
    /// Tries `links` in their order. `chosen` is the one that the reader picked just now: a download from another doesn't count then. The same goes for
    /// `ignores_download`, once the reader said which chapter it is on a source.
    pub async fn open_chapter(&self, tracker: String, series: String, chapter: Chapter, links: Vec<SourceLink>, chosen: Option<SourceLink>, ignores_download: bool) -> Result<OpenedChapter> {
        if !ignores_download
            && let Ok(Some(here)) = self.downloaded_chapter(tracker.clone(), series.clone(), chapter.id.clone())
            && chosen.is_none_or(|c| c == here.link)
        {
            return Ok(OpenedChapter::Downloaded { link: here.link, source: here.source, files: here.files });
        }
        let nothing = links.first().map_or_else(|| t::reader::THE_SOURCE_HAS_NO_CHAPTERS.get().to_owned(), |l| t::reader::no_chapters(&l.source_name));
        let (mut unsure, mut failure) = (None, None);
        for (place, link) in links.into_iter().enumerate() {
            match self.open_at(&tracker, &series, &link, &chapter).await {
                Ok((lookup, Some((index, pages)))) => return Ok(OpenedChapter::Found { link, lookup, index, pages }),
                Ok((lookup, None)) if unsure.is_none() && !lookup.chapters.is_empty() => unsure = Some((link, lookup)),
                Ok(_) => {}
                // The preferred source only needs its question answered.
                Err(e @ CoreError::Challenge { .. }) if place == 0 => return Err(e),
                Err(e) => failure = failure.or(Some(e)),
            }
        }
        match (unsure, failure) {
            (Some((link, lookup)), _) => Ok(OpenedChapter::Unsure { link, lookup }),
            (None, Some(e)) => Err(e),
            (None, None) => Err(CoreError::plugin(nothing)),
        }
    }
}

impl Vendetta {
    async fn open_at(&self, tracker: &str, series: &str, link: &SourceLink, chapter: &Chapter) -> Result<(ChapterLookup, Option<(u32, Vec<String>)>)> {
        let lookup = self.find_source_chapter(tracker.to_owned(), series.to_owned(), link.clone(), chapter.clone()).await?;
        let ChapterMatch::Found { index } = lookup.result else { return Ok((lookup, None)) };
        let pages = self.chapter_pages(link.clone(), lookup.chapters[index as usize].clone()).await?;
        Ok((lookup, Some((index, pages))))
    }
}
