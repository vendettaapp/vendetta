//! Favorite pages. A copy of each image is saved, so that it stays available without the source.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::model::SeriesItem;
use crate::reader::crop_windows;
use crate::series::custom_covers::ApplyDetails;
use crate::store::{begin_action, now};
use crate::t;
use crate::{Result, Undo, Vendetta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct FavoritePage {
    pub id: String,
    pub item: SeriesItem,
    /// The id of the chapter on the tracker.
    pub chapter: String,
    #[serde(rename = "name")]
    pub chapter_name: String,
    /// The index among all pages from the source, from 0.
    pub page: u32,
    #[serde(rename = "pages")]
    pub page_count: u32,
    /// The center of the saved part of a long page, from 0 to 1. None if the whole page is saved.
    #[serde(rename = "middle")]
    pub center_y: Option<f64>,
    /// The url of the saved copy. None if the image wasn't part of a backup, because there were too many.
    #[serde(rename = "picture")]
    pub image_url: Option<String>,
    /// Seconds since 1970. Set when added.
    pub added_at: i64,
}

/// The favorite pages of one series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FavoriteSeries {
    pub item: SeriesItem,
    pub pages: Vec<FavoritePage>,
}

/// Centers that are closer than this fraction of the page belong to the same saved part.
const SAME_PART_DISTANCE: f64 = 0.06;

/// The favorite in `pages` that shows this page, or the part of it around `center_y`.
#[uniffi::export]
pub fn find_favorite_page(pages: &[FavoritePage], chapter: &str, page: u32, center_y: f64) -> Option<FavoritePage> {
    pages.iter().filter(|p| p.chapter == chapter && p.page == page).find(|p| p.center_y.is_none_or(|m| (m - center_y).abs() < SAME_PART_DISTANCE)).cloned()
}

/// The center of the part to save: `center_y` for a long page, of which only the visible part is saved, otherwise None.
#[uniffi::export]
pub fn favorite_crop_center(height_ratio: f64, center_y: f64) -> Option<f64> {
    crop_windows::is_long_page(height_ratio).then_some(center_y)
}

#[uniffi::export]
impl Vendetta {
    /// The favorites of one series, or all of the tracker whose series title contains `query`. The series with the latest favorite comes first.
    pub fn favorite_pages(&self, tracker: String, series: Option<String>, query: String) -> Result<Vec<FavoriteSeries>> {
        let is_everywhere = tracker == BUILT_IN;
        let trackers = if series.is_some() { vec![] } else { self.trackers_in(tracker.clone())? };
        let (tracker, series) = self.resolve_optional_series(tracker, series);
        let separated = if series.is_some() { Default::default() } else { self.restricted_series()? };
        let query = query.trim().to_lowercase();
        let (mut pages, mut customizations) = (vec![], HashMap::new());
        for (tracker, mut page) in self.store.favorite_pages(&if series.is_some() { vec![tracker] } else { trackers }, series.as_deref())? {
            if !customizations.contains_key(&tracker) {
                customizations.insert(tracker.clone(), self.display_details(&tracker)?);
            }
            page.apply_details(&customizations[&tracker]);
            let has_matching_title = std::iter::once(&page.item.title).chain(&page.item.other_titles).any(|t| t.to_lowercase().contains(&query));
            if series.is_none() && (!has_matching_title || self.is_locked(&separated, &tracker, &page.item.id)) {
                continue;
            }
            let image_url = page.image_url.map(|p| self.image_url(p)).transpose()?;
            let item = if is_everywhere { listed_item(&tracker, page.item) } else { page.item };
            pages.push(FavoritePage { item, image_url, ..page });
        }
        let mut groups: Vec<FavoriteSeries> = vec![];
        for page in pages {
            match groups.iter_mut().find(|f| f.item.id == page.item.id) {
                Some(same) => same.pages.push(page),
                None => groups.push(FavoriteSeries { item: page.item.clone(), pages: vec![page] }),
            }
        }
        Ok(groups)
    }
    /// Saves `image` as a favorite.
    pub fn add_favorite_page(&self, tracker: String, page: FavoritePage, image: Vec<u8>) -> Result<FavoritePage> {
        let (tracker, item) = self.resolve_item(tracker, page.item);
        let key = [&tracker, &item.id, &page.chapter, &page.page.to_string(), &page.center_y.map(|m| m.to_string()).unwrap_or_default()].map(String::as_str).join("\n");
        let id = Sha256::digest(key)[..12].iter().map(|b| format!("{b:02x}")).collect();
        let image = Some(self.save_image(&tracker, &item.id, &image)?);
        let page = FavoritePage { id, item: self.with_original_details(&tracker, item)?, image_url: image, added_at: now(), ..page };
        let _action = begin_action()?;
        self.store.add_favorite_page(&tracker, &page)?;
        self.delete_unused_images()?;
        Ok(page)
    }
    pub fn remove_favorite_pages(&self, ids: Vec<String>) -> Result<Arc<Undo>> {
        let action = begin_action()?;
        self.store.remove_favorite_pages(&ids)?;
        Ok(Undo::for_action(&action, t::reader::PAGE_DROPPED.get()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures::executor::block_on;

    fn page(series: &str, chapter: &str, page: u32, center_y: Option<f64>) -> FavoritePage {
        let item = SeriesItem { id: series.into(), title: format!("Series {series}"), ..Default::default() };
        FavoritePage { id: String::new(), item, chapter: chapter.into(), chapter_name: chapter.into(), page, page_count: 20, center_y, image_url: None, added_at: 0 }
    }
    fn bytes(page: &FavoritePage) -> Vec<u8> {
        let file = url::Url::parse(page.image_url.as_ref().unwrap()).unwrap().to_file_path().unwrap();
        std::fs::read(file).unwrap()
    }

    #[test]
    fn favorites_keep_their_images() {
        let (old, new, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let core = old.open();
        for (n, one) in [page("a", "c1", 4, None), page("b", "c9", 2, Some(0.5)), page("a", "c2", 1, None)].into_iter().enumerate() {
            core.add_favorite_page(t(), one, vec![n as u8]).unwrap();
        }
        // Adding the same page again doesn't create another favorite.
        core.add_favorite_page(t(), page("a", "c2", 1, None), vec![2]).unwrap();
        let of = |core: &Vendetta, series: Option<&str>, query: &str| core.favorite_pages(t(), series.map(str::to_owned), query.into()).unwrap();
        assert_eq!((of(&core, None, "").len(), of(&core, None, "series B ").len(), of(&core, None, "else").len()), (2, 1, 0));
        let a = of(&core, Some("a"), "").remove(0).pages;
        assert_eq!(a.iter().map(|p| (p.chapter.as_str(), bytes(p))).collect::<std::collections::BTreeMap<_, _>>(), [("c1", vec![0]), ("c2", vec![2])].into());

        let undo = core.remove_favorite_pages(vec![a[0].id.clone()]).unwrap();
        assert_eq!(of(&core, Some("a"), "")[0].pages.len(), 1);
        core.undo(undo).unwrap();
        assert_eq!(of(&core, Some("a"), "")[0].pages.len(), 2);
        // Changing a cover deletes unused images, but not those of favorites.
        core.set_custom_cover(t(), "a".into(), None).unwrap();

        let to = new.open();
        for _ in 0..2 {
            block_on(to.restore_backup(core.create_backup().unwrap(), None)).unwrap();
            let b = of(&to, Some("b"), "").remove(0).pages;
            assert_eq!((b.len(), bytes(&b[0])), (1, vec![1]));
        }
    }

    #[test]
    fn favorites_are_found_by_page_and_part() {
        let kept = [page("a", "c1", 4, None), page("a", "c1", 7, Some(0.3))];
        let at = |chapter, page, center_y| find_favorite_page(&kept, chapter, page, center_y).map(|p| p.page);
        assert_eq!([at("c1", 4, 0.9), at("c1", 7, 0.33), at("c1", 7, 0.8), at("c2", 4, 0.5)], [Some(4), Some(7), None, None]);
    }
}
