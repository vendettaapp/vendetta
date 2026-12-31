//! Marks that the user sets on single pages of a chapter.

use serde::{Deserialize, Serialize};

use crate::backup::PageMarkRow;
use crate::{Result, Vendetta};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum PageMark {
    /// The page is hidden in this chapter only. Pages that are hidden everywhere are in `hidden_pages`.
    #[serde(rename = "leftOut")]
    Skipped,
    /// The page is never shown next to another one.
    #[serde(rename = "alone")]
    Unpaired,
}

/// The marked pages, as indices among all pages from the source.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct PageMarks {
    pub skipped: Vec<u32>,
    pub unpaired: Vec<u32>,
}

#[uniffi::export]
impl Vendetta {
    /// `page_count` is the page count of the chapter. Marks for another page count belong to another version and are ignored.
    /// It is 0 while the pages are still being found. Such marks count for the chapter with all of its pages, too.
    pub fn page_marks(&self, tracker: String, series: String, chapter: String, page_count: u32) -> Result<PageMarks> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let mut marks = PageMarks::default();
        for row in self.store.page_marks(&tracker, &series, &chapter)?.into_iter().filter(|r| [0, page_count].contains(&r.pages)) {
            match row.mark {
                PageMark::Skipped => marks.skipped.push(row.page),
                PageMark::Unpaired => marks.unpaired.push(row.page),
            }
        }
        Ok(marks)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn set_page_mark(&self, tracker: String, series: String, chapter: String, page_count: u32, page_indices: Vec<u32>, mark: PageMark, is_on: bool) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let rows: Vec<_> = page_indices.into_iter().map(|page| PageMarkRow { tracker: tracker.clone(), series: series.clone(), chapter: chapter.clone(), pages: page_count, page, mark }).collect();
        self.store.save_page_marks(&rows, is_on)
    }
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn marks_belong_to_one_version_of_a_chapter() {
        let (old, new, t) = (Fixture::new(), Fixture::new(), |s: &str| s.to_owned());
        let core = old.open();
        let marks = |core: &Vendetta, chapter: &str, pages| core.page_marks(t("test"), t("a"), t(chapter), pages).unwrap();
        let mark = |core: &Vendetta, pages, places: &[u32], mark, is_on| core.set_page_mark(t("test"), t("a"), t("c1"), pages, places.to_vec(), mark, is_on).unwrap();
        mark(&core, 20, &[19, 0, 18], PageMark::Skipped, true);
        mark(&core, 20, &[3, 0], PageMark::Unpaired, true);
        assert_eq!(marks(&core, "c1", 20), PageMarks { skipped: vec![0, 18, 19], unpaired: vec![0, 3] });
        assert_eq!((marks(&core, "c2", 20), marks(&core, "c1", 21)), Default::default(), "another version has other pages");
        mark(&core, 20, &[18, 0], PageMark::Skipped, false);

        let to = new.open();
        block_on(to.restore_backup(core.create_backup().unwrap(), None)).unwrap();
        assert_eq!(marks(&to, "c1", 20), PageMarks { skipped: vec![19], unpaired: vec![0, 3] });
        mark(&to, 21, &[3], PageMark::Skipped, true);
        assert_eq!((marks(&to, "c1", 20), marks(&to, "c1", 21).skipped), (PageMarks::default(), vec![3]), "only the marks of the last version are stored");
        mark(&to, 0, &[5, 6], PageMark::Skipped, true);
        assert_eq!((marks(&to, "c1", 0).skipped, marks(&to, "c1", 21).skipped), (vec![5, 6], vec![3, 5, 6]), "from before all pages were found");
    }
}
