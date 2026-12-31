//! The covers of a series, and the user's own covers and titles that replace those of the tracker.

use std::collections::{HashMap, HashSet};
use std::fs;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backup::FavoritePageRow;
use crate::library::organization::Bookmark;
use crate::model::{Component, NumberLayout, Page, Scores, SearchResults, SectionContent, SeriesItem, SeriesPage, Stat, Titles};
use crate::reader::favorites::FavoritePage;
use crate::reader::notices::ReaderNotice;
use crate::series::form::SeriesAnswer;
use crate::settings::options::TitleLanguage;
use crate::t;
use crate::{AppOptions, CachedPage, CachedSection, CachedSeries, CoreError, LibraryEntry, Result, Vendetta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesCover {
    /// The address of the full-size image.
    pub image: String,
    /// The address of a smaller version for lists.
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// A description, such as "Volume 4 · Korean".
    #[serde(default)]
    pub label: Option<String>,
}

/// A cover that the user chose for a series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomCover {
    pub tracker: String,
    pub series: String,
    pub cover: String,
    /// The tracker's cover, which is stored with the series.
    pub original: Option<String>,
}
type CustomCovers = HashMap<String, CustomCover>;

/// What the user changed about a series, and whether it is for adults only.
#[derive(Default)]
pub(crate) struct CustomDetails {
    cover: Option<String>,
    title: Option<String>,
    mature: bool,
}
#[derive(Default)]
pub(crate) struct DisplayDetails {
    by_series: HashMap<String, CustomDetails>,
    options: AppOptions,
}
impl DisplayDetails {
    /// The title in the language that the user chose for the country of origin. `None` if the tracker doesn't know it.
    fn title(&self, country: &Option<String>, titles: &Titles) -> Option<String> {
        match self.options.title_language(country.as_deref())? {
            TitleLanguage::Site => None,
            TitleLanguage::English => titles.english.clone(),
            TitleLanguage::Romanized => titles.romanized.clone(),
            TitleLanguage::Original => titles.original.clone(),
        }
        .filter(|title| !title.trim().is_empty())
    }
}

/// The prefix of a stored cover that is a file in the app's folder. The full path isn't stored, because the folder can move when the app is
/// updated.
const IMAGE_PREFIX: &str = "picture:";
/// The prefix of a cover in a backup that contains the image itself.
const EMBEDDED_IMAGE_PREFIX: &str = "data:;base64,";
/// The maximum total size of the favorite pages in a backup, which has to fit into memory.
const MAX_BACKUP_PAGE_BYTES: usize = 24 << 20;
/// The same for covers. Without a limit, a backup with hundreds of large pictures would be made, but be too large to restore.
const MAX_BACKUP_COVER_BYTES: usize = 96 << 20;

#[uniffi::export]
impl Vendetta {
    /// Loads all covers of a series. Empty if the tracker has only the one that it shows and the user has no custom image.
    pub async fn fetch_covers(&self, tracker: String, series: String) -> Result<Vec<SeriesCover>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let mut covers = self.fetch::<Option<Vec<SeriesCover>>>(&tracker, "covers?", (&series,)).await?.unwrap_or_default();
        if let Some(custom_cover) = self.custom_covers(&tracker)?.remove(&series).filter(|custom_cover| custom_cover.cover.starts_with("file:")) {
            if covers.is_empty() {
                covers.extend(custom_cover.original.map(|image| SeriesCover { image, thumbnail: None, label: None }));
            }
            covers.insert(0, SeriesCover { image: custom_cover.cover, thumbnail: None, label: Some(t::covers::YOUR_PICTURE.into()) });
        }
        Ok(covers)
    }
    pub fn custom_cover(&self, tracker: String, series: String) -> Result<Option<String>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        Ok(self.custom_covers(&tracker)?.remove(&series).map(|custom_cover| custom_cover.cover))
    }
    /// Replaces the cover of the series everywhere. `None` restores the tracker's cover.
    pub fn set_custom_cover(&self, tracker: String, series: String, cover: Option<String>) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        // The user chose an existing custom image again, by the address that the app was given.
        let cover = match cover.as_deref().and_then(|address| url::Url::parse(address).ok()).filter(|url| url.scheme() == "file").and_then(|url| url.to_file_path().ok()) {
            Some(path) => {
                let name = path.strip_prefix(&self.covers_dir).ok().and_then(|name| name.to_str()).filter(|_| path.exists());
                Some(format!("{IMAGE_PREFIX}{}", name.ok_or_else(|| CoreError::plugin(t::covers::THAT_PICTURE_ISNT_KEPT_ANYMORE.get()))?))
            }
            None => cover,
        };
        match cover {
            None => self.store.remove_custom_cover(&tracker, &series)?,
            Some(cover) => self.save_custom_cover(tracker, series, cover)?,
        }
        self.delete_unused_images()
    }
    /// Uses an image as the cover, for example a page. It is stored unchanged and is part of backups, so it should be no larger than a cover
    /// needs to be.
    pub fn set_custom_cover_image(&self, tracker: String, series: String, picture: Vec<u8>) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let cover = self.save_image(&tracker, &series, &picture)?;
        self.set_custom_cover(tracker, series, Some(cover))
    }
    /// Uses a page as the cover, as `set_custom_cover_image` does. An earlier image stays in the app's folder until the next change of a cover,
    /// so that Undo can restore it.
    pub fn use_page_as_cover(&self, tracker: String, series: String, picture: Vec<u8>) -> Result<ReaderNotice> {
        let (tracker, series) = self.resolve_series(tracker, series);
        self.delete_unused_images()?;
        let previous = self.custom_cover(tracker.clone(), series.clone())?;
        let cover = self.save_image(&tracker, &series, &picture)?;
        self.save_custom_cover(tracker, series, cover)?;
        Ok(ReaderNotice::CoverChanged { previous })
    }
}

impl Vendetta {
    fn save_custom_cover(&self, tracker: String, series: String, cover: String) -> Result<()> {
        // The cached page still contains the tracker's cover.
        let original = self.cached::<SeriesAnswer>(&tracker, "series", (&series,)).and_then(|(page, _)| page.info().cover.clone());
        let original = original.or(self.custom_covers(&tracker)?.remove(&series).and_then(|custom_cover| custom_cover.original));
        self.store.save_custom_cover(&CustomCover { tracker, series, cover, original })
    }
    fn custom_covers(&self, tracker: &str) -> Result<CustomCovers> {
        let mut covers = CustomCovers::new();
        for mut custom_cover in self.store.custom_covers(tracker)? {
            custom_cover.cover = self.image_url(custom_cover.cover)?;
            covers.insert(custom_cover.series.clone(), custom_cover);
        }
        Ok(covers)
    }
    /// Converts the stored name of a custom image to a file address. Other addresses stay the same.
    pub(crate) fn image_url(&self, stored: String) -> Result<String> {
        let Some(name) = stored.strip_prefix(IMAGE_PREFIX) else { return Ok(stored) };
        Ok(url::Url::from_file_path(self.covers_dir.join(name)).map_err(|()| CoreError::internal("the data folder needs a full path"))?.into())
    }

    /// Stores an image under a name that depends on its content, so that no cached version of an earlier image is shown.
    pub(crate) fn save_image(&self, tracker: &str, series: &str, image: &[u8]) -> Result<String> {
        let key = Sha256::new().chain_update([tracker, series, ""].join("\n")).chain_update(image).finalize();
        let name = key[..16].iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        fs::create_dir_all(&self.covers_dir)?;
        fs::write(self.covers_dir.join(&name), image)?;
        Ok(format!("{IMAGE_PREFIX}{name}"))
    }
    /// Deletes the images that are no longer used.
    pub(crate) fn delete_unused_images(&self) -> Result<()> {
        let Ok(files) = fs::read_dir(&self.covers_dir) else { return Ok(()) };
        // Libraries that were set aside have images there as well.
        if self.has_set_aside_library() {
            return Ok(());
        }
        let used_names: HashSet<_> = self.store.custom_cover_images()?.into_iter().filter_map(|image| Some(image.strip_prefix(IMAGE_PREFIX)?.to_owned())).collect();
        for file in files.flatten().filter(|file| !used_names.contains(&*file.file_name().to_string_lossy())) {
            fs::remove_file(file.path())?;
        }
        Ok(())
    }

    /// Replaces the file names in a backup by the images themselves, until the size limit is reached. Restoring ignores the other names.
    pub(crate) fn embed_cover_images(&self, covers: &mut [CustomCover]) {
        self.embed_covers_up_to(MAX_BACKUP_COVER_BYTES, covers);
    }
    fn embed_covers_up_to(&self, mut remaining_bytes: usize, covers: &mut [CustomCover]) {
        for custom_cover in covers {
            if let Some(image) = self.load_image(&custom_cover.cover).filter(|image| image.len() <= remaining_bytes) {
                remaining_bytes -= image.len();
                custom_cover.cover = format!("{EMBEDDED_IMAGE_PREFIX}{}", STANDARD.encode(image));
            }
        }
    }
    fn load_image(&self, stored: &str) -> Option<Vec<u8>> {
        fs::read(self.covers_dir.join(stored.strip_prefix(IMAGE_PREFIX)?)).ok()
    }
    /// Adds the images of the newest favorite pages to a backup until the size limit is reached.
    pub(crate) fn embed_page_images(&self, pages: &mut [FavoritePageRow]) {
        let mut remaining_bytes = MAX_BACKUP_PAGE_BYTES;
        for row in pages {
            let image = row.page.image_url.take().and_then(|image| self.load_image(&image)).filter(|image| image.len() <= remaining_bytes);
            remaining_bytes -= image.as_ref().map_or(0, Vec::len);
            row.page.image_url = image.map(|image| format!("{EMBEDDED_IMAGE_PREFIX}{}", STANDARD.encode(image)));
        }
    }
    pub(crate) fn restore_page_images(&self, pages: &mut [FavoritePageRow]) -> Result<()> {
        for FavoritePageRow { tracker, page } in pages {
            let image = page.image_url.take().and_then(|address| STANDARD.decode(address.strip_prefix(EMBEDDED_IMAGE_PREFIX)?).ok());
            page.image_url = image.map(|image| self.save_image(tracker, &page.item.id, &image)).transpose()?;
        }
        Ok(())
    }
    /// Saves the images from a backup. References to files are ignored, because a manipulated backup could name any file.
    pub(crate) fn restore_cover_images(&self, covers: Vec<CustomCover>) -> Result<Vec<CustomCover>> {
        let mut restored = vec![];
        for custom_cover in covers {
            if let Some(encoded) = custom_cover.cover.strip_prefix(EMBEDDED_IMAGE_PREFIX) {
                let Ok(image) = STANDARD.decode(encoded) else { continue };
                restored.push(CustomCover { cover: self.save_image(&custom_cover.tracker, &custom_cover.series, &image)?, ..custom_cover });
            } else if !custom_cover.cover.starts_with(IMAGE_PREFIX) && !custom_cover.cover.starts_with("file:") {
                restored.push(custom_cover);
            }
        }
        Ok(restored)
    }

    pub(crate) fn display_details(&self, tracker: &str) -> Result<DisplayDetails> {
        let mut by_series: HashMap<String, CustomDetails> = self.custom_covers(tracker)?.into_iter().map(|(series, custom_cover)| (series, CustomDetails { cover: Some(custom_cover.cover), ..Default::default() })).collect();
        for (series, options) in self.store.all_series_options(tracker)?.into_iter().filter(|(_, options)| !options.title.is_empty()) {
            by_series.entry(series).or_default().title = Some(options.title);
        }
        for series in self.store.mature(tracker)? {
            by_series.entry(series).or_default().mature = true;
        }
        Ok(DisplayDetails { by_series, options: self.app_options()? })
    }
    /// Remembers which series are for adults only, because some lists don't contain that information, such as a tracker's library.
    pub(crate) fn save_mature_ids<'a>(&self, tracker: &str, items: impl IntoIterator<Item = &'a SeriesItem>) -> Result<()> {
        let mature: Vec<_> = items.into_iter().filter(|item| item.mature).map(|item| item.id.as_str()).collect();
        if mature.is_empty() { Ok(()) } else { self.store.add_mature(tracker, &mature) }
    }
    /// Replaces the tracker's covers and titles by those that the user chose.
    pub(crate) fn with_display_details<T: ApplyDetails>(&self, tracker: &str, mut value: T) -> Result<T> {
        value.apply_details(&self.display_details(tracker)?);
        Ok(value)
    }
    /// The same for series of several trackers.
    pub(crate) fn with_display_details_for_all(&self, items: Vec<(String, SeriesItem)>) -> Result<Vec<(String, SeriesItem)>> {
        let mut details = HashMap::new();
        for (tracker, _) in &items {
            if !details.contains_key(tracker) {
                details.insert(tracker.clone(), self.display_details(tracker)?);
            }
        }
        Ok(items.into_iter().map(|(tracker, mut item)| { item.apply_details(&details[&tracker]); (tracker, item) }).collect())
    }
    /// Restores the tracker's covers and titles, before an item is stored.
    pub(crate) fn with_original_details(&self, tracker: &str, mut item: SeriesItem) -> Result<SeriesItem> {
        let custom_cover = self.custom_covers(tracker)?.remove(&item.id);
        // The image may have been replaced since the item was created.
        if item.cover.as_deref().is_some_and(|cover| cover.starts_with("file:") || custom_cover.as_ref().is_some_and(|custom_cover| custom_cover.cover == cover)) {
            item.cover = custom_cover.and_then(|custom_cover| custom_cover.original);
        }
        // The tracker's title was moved to the front of the other titles.
        let custom_title = self.store.series_options(tracker, &item.id)?.title;
        if !custom_title.is_empty() && custom_title == item.title && !item.other_titles.is_empty() {
            item.title = item.other_titles.remove(0);
        }
        // The tracker's title may also have been replaced by the title in another language.
        if let Some(original_title) = item.titles.as_mut().and_then(|titles| titles.site.take()) {
            item.other_titles.retain(|title| *title != original_title);
            if item.original_title.as_ref() == Some(&original_title) {
                item.original_title = item.titles.as_ref().and_then(|titles| titles.original.clone());
            }
            // A former title is kept, because sources may still use it.
            item.other_titles.insert(0, std::mem::replace(&mut item.title, original_title));
        }
        item.caption = Default::default();
        Ok(item)
    }
}

/// Replaces the title and moves the previous one to the front of the other titles.
fn replace_title(title: &mut String, other_titles: &mut Vec<String>, custom_title: Option<&String>) {
    if let Some(custom_title) = custom_title.filter(|custom_title| *custom_title != title) {
        other_titles.insert(0, std::mem::replace(title, custom_title.clone()));
    }
}

/// Replaces the title by the one in the user's language. Returns the previous and the new title if it changed.
fn apply_title_language(title: &mut String, other_titles: &mut Vec<String>, titles: &mut Option<Titles>, country: &Option<String>, details: &DisplayDetails) -> Option<(String, String)> {
    let titles = titles.as_mut().filter(|titles| titles.site.is_none())?;
    let chosen_title = details.title(country, titles).filter(|chosen_title| chosen_title != title)?;
    other_titles.retain(|t| *t != chosen_title);
    other_titles.insert(0, title.clone());
    let original_title = std::mem::replace(title, chosen_title.clone());
    titles.site = Some(original_title.clone());
    Some((original_title, chosen_title))
}

/// Types that contain series whose cover and title the user can change.
pub(crate) trait ApplyDetails {
    fn apply_details(&mut self, details: &DisplayDetails);
}
impl ApplyDetails for SeriesItem {
    fn apply_details(&mut self, details: &DisplayDetails) {
        if let Some((original_title, chosen_title)) = apply_title_language(&mut self.title, &mut self.other_titles, &mut self.titles, &self.country, details) {
            // The line below the title must differ from the title.
            self.original_title = self.original_title.take().map(|subtitle| if subtitle == chosen_title { original_title } else { subtitle });
        }
        if let Some(custom) = details.by_series.get(&self.id) {
            self.cover = custom.cover.clone().or(self.cover.take());
            replace_title(&mut self.title, &mut self.other_titles, custom.title.as_ref());
            self.mature |= custom.mature;
        }
        if details.options.hides_ratings {
            self.score = None;
            self.stats.retain(|s| !is_rating(s));
        }
        self.caption = self.make_caption();
    }
}

fn is_rating(stat: &Stat) -> bool {
    stat.icon.as_deref() == Some("star")
}

fn hide_rating(stat: &mut Stat) {
    let main = std::mem::replace(&mut stat.value, "•••".into());
    stat.scores.get_or_insert(Scores { main, average: None, counts: vec![], note: None });
}

/// Hides the scores until the user taps them. Written reviews stay visible.
fn hide_ratings(page: &mut Page) {
    page.sections.retain_mut(|section| match &mut section.component {
        Some(Component::Header(header)) => {
            // The publication status can also have a star, but in a color.
            header.facts.retain(|c| c.icon.as_deref() != Some("star") || c.accent.is_some());
            true
        }
        Some(Component::Numbers(numbers)) => match numbers.layout {
            NumberLayout::Strip => {
                numbers.items.iter_mut().filter(|s| is_rating(s)).for_each(hide_rating);
                true
            }
            // Some trackers only have the scores of other sites.
            NumberLayout::Sites if section.id == "ratings" => {
                numbers.items.iter_mut().for_each(hide_rating);
                true
            }
            // The distribution of the scores.
            NumberLayout::Sites | NumberLayout::Columns => section.id != "scores",
            _ => true,
        },
        _ => true,
    });
}
impl<T: ApplyDetails> ApplyDetails for Vec<T> {
    fn apply_details(&mut self, details: &DisplayDetails) {
        self.iter_mut().for_each(|item| item.apply_details(details));
    }
}
impl<T: ApplyDetails> ApplyDetails for Option<T> {
    fn apply_details(&mut self, details: &DisplayDetails) {
        self.iter_mut().for_each(|item| item.apply_details(details));
    }
}
impl ApplyDetails for Component {
    fn apply_details(&mut self, details: &DisplayDetails) {
        self.series_lists_mut().into_iter().for_each(|items| items.apply_details(details));
        if let Self::Comments(comments) = self {
            comments.items.iter_mut().for_each(|comment| comment.series.apply_details(details));
        }
    }
}
impl ApplyDetails for Page {
    fn apply_details(&mut self, details: &DisplayDetails) {
        self.sections.iter_mut().for_each(|section| section.component.apply_details(details));
    }
}
impl ApplyDetails for SeriesPage {
    fn apply_details(&mut self, details: &DisplayDetails) {
        self.page.apply_details(details);
        if details.options.hides_ratings {
            hide_ratings(&mut self.page);
        }
        if let Some((original_title, chosen_title)) = apply_title_language(&mut self.info.title, &mut self.info.alt_titles, &mut self.info.titles, &self.info.country, details) {
            for header in self.page.sections.iter_mut().filter_map(|section| match &mut section.component { Some(Component::Header(header)) => Some(header), _ => None }) {
                if header.title == original_title {
                    header.title = chosen_title.clone();
                    header.subtitle = header.subtitle.take().map(|subtitle| if subtitle == chosen_title { original_title.clone() } else { subtitle });
                }
            }
        }
        let Some(custom) = details.by_series.get(&self.info.id) else { return };
        self.info.cover = custom.cover.clone().or(self.info.cover.take());
        replace_title(&mut self.info.title, &mut self.info.alt_titles, custom.title.as_ref());
        for section in &mut self.page.sections {
            if let Some(Component::Header(header)) = &mut section.component {
                header.cover = custom.cover.clone().or(header.cover.take());
                if let Some(title) = custom.title.as_ref().filter(|t| **t != header.title) {
                    header.subtitle = Some(std::mem::replace(&mut header.title, title.clone()));
                }
            }
        }
    }
}
macro_rules! apply_details {
    ($($type:ident . $field:ident),+) => {$(
        impl ApplyDetails for $type {
            fn apply_details(&mut self, details: &DisplayDetails) {
                self.$field.apply_details(details);
            }
        }
    )+};
}
apply_details!(SectionContent.component, SearchResults.items, LibraryEntry.item, Bookmark.item, FavoritePage.item, CachedPage.value, CachedSection.value, CachedSeries.value);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures::executor::block_on;
    use serde_json::json;

    #[test]
    fn hidden_ratings_are_only_in_the_scores() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let answer = json!({
            "id": "a", "title": "A", "status": "hiatus", "readers": 5, "score": { "value": "8.9" }, "ratings": [{ "label": "X", "value": "7.3" }],
            "reviews": [{ "text": "Good", "author": "Nami" }], "related": [{ "id": "b", "title": "B", "score": "9.1", "stats": [{ "icon": "star", "value": "9.1" }, { "icon": "person", "value": "3" }] }],
        });
        core.cache_response("test", "series", ("a",), &answer).unwrap();
        let page_json = || serde_json::to_value(core.cached_series(tracker(), "a".into()).unwrap().value.page).unwrap();
        let before = page_json().to_string();
        assert!(before.contains("9.1") && before.contains(r#""ratings""#));
        core.set_app_options(AppOptions { hides_ratings: true, ..core.app_options().unwrap() }).unwrap();
        let page = page_json();
        let numbers = page["sections"].as_array().unwrap().iter().find(|s| s["id"] == "numbers").unwrap();
        let first = &numbers["component"]["items"][0];
        assert_eq!((first["value"].as_str(), first["scores"]["main"].as_str()), (Some("•••"), Some("8.9")));
        let sites = page["sections"].as_array().unwrap().iter().find(|s| s["id"] == "ratings").unwrap();
        let site = &sites["component"]["items"][0];
        assert_eq!((site["value"].as_str(), site["scores"]["main"].as_str()), (Some("•••"), Some("7.3")));
        let after = page.to_string();
        assert!(!after.contains("9.1") && after.contains("Good") && after.contains(r#""value":"3""#));
        assert_eq!(before.matches("On Hiatus").count(), after.matches("On Hiatus").count());
        assert_eq!(core.series_overview(tracker(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }).score, None);
    }

    #[test]
    fn covers_in_a_backup_have_a_limit() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let sizes = [600, 600, 300];
        let mut covers: Vec<_> = sizes.iter().enumerate().map(|(i, size)| CustomCover { tracker: "test".into(), series: i.to_string(), cover: core.save_image("test", &i.to_string(), &vec![0; *size]).unwrap(), original: None }).collect();
        core.embed_covers_up_to(1000, &mut covers);
        assert_eq!(covers.iter().map(|c| c.cover.starts_with(EMBEDDED_IMAGE_PREFIX)).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(core.restore_cover_images(covers).unwrap().len(), 2, "the other one isn't a link to nothing");
        // Together with the pages and a third more for the encoding, there is room for everything else.
        assert!(((MAX_BACKUP_COVER_BYTES + MAX_BACKUP_PAGE_BYTES) / 3 * 4) as u64 <= crate::backup::max_backup_file_bytes() * 2 / 3);
    }

    #[test]
    fn a_custom_cover_is_shown_everywhere_but_not_stored() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let page = json!({ "info": { "id": "a", "title": "A", "cover": "theirs" }, "page": { "sections": [
            { "id": "h", "component": { "type": "seriesHeader", "title": "A", "cover": "theirs" } },
            { "id": "g", "component": { "type": "coverGrid", "items": [{ "id": "a", "title": "A", "cover": "theirs" }, { "id": "b", "title": "B", "cover": "b" }] } },
        ] } });
        let page: SeriesPage = serde_json::from_value(page).unwrap();
        core.store.cache_page("test", &core.cache_key("test", "series", &("a",)).unwrap(), &serde_json::to_string(&page).unwrap()).unwrap();
        core.set_custom_cover(tracker(), "a".into(), Some("mine".into())).unwrap();

        let shown = core.cached_series(tracker(), "a".into()).unwrap().value;
        assert_eq!(shown.info.cover.as_deref(), Some("mine"));
        let text = serde_json::to_string(&shown.page).unwrap();
        assert!(!text.contains("theirs") && text.matches("mine").count() == 2 && text.contains(r#""cover":"b""#));

        let Some(Component::Series(crate::model::SeriesSet { items, .. })) = shown.page.sections[1].component.clone() else { panic!() };
        let tracking = serde_json::from_value(json!({ "status": "reading" })).unwrap();
        core.set_tracking(tracker(), items[0].clone(), Some(tracking)).unwrap();
        assert_eq!(core.library(tracker()).unwrap()[0].item.cover.as_deref(), Some("mine"));
        core.set_custom_cover(tracker(), "a".into(), None).unwrap();
        assert_eq!(core.library(tracker()).unwrap()[0].item.cover.as_deref(), Some("theirs"));
    }

    #[test]
    fn series_marked_as_mature_in_one_list_are_mature_everywhere() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let item = |id: &str, mature: bool| SeriesItem { id: id.into(), title: id.into(), mature, ..Default::default() };
        for id in ["a", "b"] {
            core.set_tracking(tracker(), item(id, false), Some(serde_json::from_value(json!({ "status": "reading" })).unwrap())).unwrap();
        }
        let mature = || core.library(tracker()).unwrap().into_iter().filter(|e| e.item.mature).map(|e| e.item.id).collect::<String>();
        assert_eq!(mature(), "");
        core.save_mature_ids("test", &[item("a", true), item("b", false), item("c", true)]).unwrap();
        core.save_mature_ids("other", &[item("b", true)]).unwrap();
        assert_eq!(mature(), "a");
        core.store.remove_mature("test", "a").unwrap();
        assert_eq!(mature(), "");
    }

    #[test]
    fn a_custom_title_is_shown_everywhere_but_not_stored() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let with_title = |title: &str| crate::SeriesOptions { title: title.into(), ..Default::default() };
        let item: SeriesItem = serde_json::from_value(json!({ "id": "a", "title": "Theirs", "other_titles": ["Another"] })).unwrap();
        let tracking = || Some(serde_json::from_value(json!({ "status": "reading" })).unwrap());
        core.set_tracking(tracker(), item, tracking()).unwrap();
        core.set_series_options(tracker(), "a".into(), with_title(" Mine ")).unwrap();
        let shown = core.library(tracker()).unwrap().remove(0).item;
        assert_eq!((shown.title.as_str(), shown.other_titles.first().map(String::as_str)), ("Mine", Some("Theirs")));
        // Applying it twice or storing the result doesn't change it.
        assert_eq!(core.with_display_details("test", shown.clone()).unwrap(), shown);
        core.set_tracking(tracker(), shown, tracking()).unwrap();
        core.set_series_options(tracker(), "a".into(), with_title("")).unwrap();
        assert_eq!(core.library(tracker()).unwrap()[0].item.title, "Theirs");
    }

    #[test]
    fn titles_are_shown_in_the_chosen_language() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let item = |id: &str, country: &str| -> SeriesItem {
            let titles = json!({ "english": "Frieren", "romanized": "Sousou no Frieren", "original": "葬送のフリーレン" });
            serde_json::from_value(json!({ "id": id, "title": "Frieren", "originalTitle": "葬送のフリーレン", "otherTitles": ["葬送のフリーレン"], "country": country, "titles": titles })).unwrap()
        };
        let choose = |id: &str, language: &str| core.change_setting(id.into(), crate::FormValue::Text { text: language.into() }, None).unwrap();
        choose("titlesJapanese", "original");
        choose("titlesKorean", "romanized");
        let shown = core.with_display_details("test", vec![item("a", "JP"), item("b", "KR"), item("c", "FR"), SeriesItem { titles: None, ..item("d", "JP") }]).unwrap();
        assert_eq!(shown.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["葬送のフリーレン", "Sousou no Frieren", "Frieren", "Frieren"]);
        assert_eq!((shown[0].original_title.as_deref(), &shown[0].other_titles), (Some("Frieren"), &vec!["Frieren".to_owned()]));

        // The tracker's title is the one that is stored. A custom title takes precedence over both.
        assert_eq!(core.with_display_details("test", shown.clone()).unwrap(), shown);
        assert_eq!(core.with_original_details("test", shown[0].clone()).unwrap(), item("a", "JP"));
        core.set_series_options(tracker(), "b".into(), crate::SeriesOptions { title: "Mine".into(), ..Default::default() }).unwrap();
        let with_custom_title = core.with_display_details("test", item("b", "KR")).unwrap();
        assert_eq!((with_custom_title.title.as_str(), &with_custom_title.other_titles[..2]), ("Mine", &["Sousou no Frieren".to_owned(), "Frieren".to_owned()][..]));
        let restored = core.with_original_details("test", with_custom_title).unwrap();
        assert_eq!((restored.title.as_str(), restored.titles.unwrap().site), ("Frieren", None));

        let page = json!({ "info": { "id": "a", "title": "Frieren", "country": "JP", "titles": { "original": "葬送のフリーレン" } }, "page": { "sections": [
            { "id": "h", "component": { "type": "header", "title": "Frieren", "subtitle": "葬送のフリーレン" } },
        ] } });
        let page = core.with_display_details("test", serde_json::from_value::<SeriesPage>(page).unwrap()).unwrap();
        let Some(Component::Header(header)) = &page.page.sections[0].component else { panic!() };
        assert_eq!((page.info.title.as_str(), header.title.as_str(), header.subtitle.as_deref()), ("葬送のフリーレン", "葬送のフリーレン", Some("Frieren")));
    }

    #[test]
    fn custom_images_are_saved_backed_up_and_deleted() {
        let (first_device, second_device, tracker) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let core = first_device.open();
        block_on(core.install_tracker(tracker(), None)).unwrap();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A", "cover": "theirs" })).unwrap();
        core.set_tracking(tracker(), item, Some(serde_json::from_value(json!({ "status": "reading" })).unwrap())).unwrap();
        let cover_of = |core: &Vendetta| core.library(tracker()).unwrap()[0].item.cover.clone().unwrap();
        let path_of = |address: String| url::Url::parse(&address).unwrap().to_file_path().unwrap();

        core.set_custom_cover_image(tracker(), "a".into(), b"one".into()).unwrap();
        let first_file = path_of(cover_of(&core));
        assert_eq!(fs::read(&first_file).unwrap(), b"one");
        core.clear_cache().unwrap();
        core.set_custom_cover_image(tracker(), "a".into(), b"two".into()).unwrap();
        assert_ne!(path_of(cover_of(&core)), first_file);
        assert!(!first_file.exists());

        let mut backup = core.create_backup().unwrap();
        for _ in 0..2 {
            let restored = second_device.open();
            block_on(restored.restore_backup(backup, None)).unwrap();
            assert_eq!(fs::read(path_of(cover_of(&restored))).unwrap(), b"two");
            backup = restored.create_backup().unwrap();
        }

        let second_file = path_of(cover_of(&core));
        core.set_custom_cover(tracker(), "a".into(), None).unwrap();
        assert_eq!(cover_of(&core), "theirs");
        assert!(!second_file.exists());
        let manipulated = ["picture:../vendetta.db", "file:///etc/passwd"].map(|cover| CustomCover { tracker: tracker(), series: "a".into(), cover: cover.into(), original: None });
        assert_eq!(core.restore_cover_images(manipulated.into()).unwrap(), []);
    }

    #[test]
    fn using_a_page_as_cover_can_be_undone() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let cover = || core.custom_cover(tracker(), "a".into()).unwrap();
        let use_page = |image: &[u8]| match core.use_page_as_cover(tracker(), "a".into(), image.into()).unwrap() {
            ReaderNotice::CoverChanged { previous } => previous,
            other => panic!("{other:?}"),
        };
        assert_eq!(use_page(b"one"), None);
        let first = cover();
        assert_eq!(use_page(b"two"), first);
        core.set_custom_cover(tracker(), "a".into(), first.clone()).unwrap();
        assert_eq!((cover(), fs::read_dir(&core.covers_dir).unwrap().count()), (first, 1));

        for image in [b"3", b"4", b"5"] {
            use_page(image);
        }
        assert_eq!(fs::read_dir(&core.covers_dir).unwrap().count(), 2, "only the last cover is kept for Undo");
    }

    #[test]
    fn choosing_the_same_custom_image_again_keeps_its_file() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        core.set_custom_cover_image(tracker(), "a".into(), b"my-page".into()).unwrap();
        let url = core.custom_cover(tracker(), "a".into()).unwrap().unwrap();
        let path = url::Url::parse(&url).unwrap().to_file_path().unwrap();
        assert!(path.exists());

        // The app passes the file address that it got from `fetch_covers` or `custom_cover`.
        core.set_custom_cover(tracker(), "a".into(), Some(url)).unwrap();
        assert!(path.exists(), "the file of the chosen cover was deleted");
    }
}
