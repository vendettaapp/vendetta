//! Every cover a tracker has of a series, and the one the reader likes better.

use std::collections::{HashMap, HashSet};
use std::fs;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::library::shelf::Bookmark;
use crate::model::{Component, Page, SearchResults, SectionContent, SeriesItem, SeriesPage};
use crate::series::form::SeriesAnswer;
use crate::t;
use crate::{CachedPage, CachedSection, CachedSeries, CoreError, HistoryEntry, LibraryEntry, Result, Vendetta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesCover {
    /// As large as there is.
    pub image: String,
    /// A smaller copy for lists.
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// Which one it is, such as "Volume 4 · Korean".
    #[serde(default)]
    pub label: Option<String>,
}

/// A cover the reader picked for a series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnCover {
    pub tracker: String,
    pub series: String,
    pub cover: String,
    /// The tracker's, for what is kept about the series.
    pub original: Option<String>,
}
type Own = HashMap<String, OwnCover>;

/// What the reader wants to see in place of the tracker's.
#[derive(Default)]
pub(crate) struct Look {
    cover: Option<String>,
    title: Option<String>,
    mature: bool,
}
/// By series.
type Looks = HashMap<String, Look>;

/// How the reader's own pictures are stored, because the folder they are in can move between updates of the app.
const PICTURE: &str = "picture:";
/// The same in a backup, with the picture itself.
const PACKED: &str = "data:;base64,";

#[uniffi::export]
impl Vendetta {
    /// Empty when the tracker has no more than the one it shows, and the reader has no picture of their own.
    pub async fn covers(&self, tracker: String, series: String) -> Result<Vec<SeriesCover>> {
        let (tracker, series) = self.real(tracker, series);
        let mut all = self.fetch::<Option<Vec<SeriesCover>>>(&tracker, "covers?", (&series,)).await?.unwrap_or_default();
        if let Some(own) = self.own(&tracker)?.remove(&series).filter(|o| o.cover.starts_with("file:")) {
            if all.is_empty() {
                all.extend(own.original.map(|image| SeriesCover { image, thumbnail: None, label: None }));
            }
            all.insert(0, SeriesCover { image: own.cover, thumbnail: None, label: Some(t::covers::YOUR_PICTURE.into()) });
        }
        Ok(all)
    }
    pub fn own_cover(&self, tracker: String, series: String) -> Result<Option<String>> {
        let (tracker, series) = self.real(tracker, series);
        Ok(self.own(&tracker)?.remove(&series).map(|o| o.cover))
    }
    /// Shown for this series everywhere. Nothing goes back to the tracker's.
    pub fn set_own_cover(&self, tracker: String, series: String, cover: Option<String>) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        // One of the reader's pictures again, by the address that was handed out.
        let cover = match cover.as_deref().and_then(|c| url::Url::parse(c).ok()).filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok()) {
            Some(path) => {
                let name = path.strip_prefix(&self.covers_dir).ok().and_then(|n| n.to_str()).filter(|_| path.exists());
                Some(format!("{PICTURE}{}", name.ok_or_else(|| CoreError::plugin(t::covers::THAT_PICTURE_ISNT_KEPT_ANYMORE.get()))?))
            }
            None => cover,
        };
        match cover {
            None => self.store.forget_cover(&tracker, &series)?,
            Some(cover) => {
                // What was remembered is still as the tracker sent it.
                let original = self.cached::<SeriesAnswer>(&tracker, "series", (&series,)).and_then(|(known, _)| known.info().cover.clone());
                let original = original.or(self.own(&tracker)?.remove(&series).and_then(|o| o.original));
                self.store.save_cover(&OwnCover { tracker, series, cover, original })?;
            }
        }
        self.tidy_pictures()
    }
    /// The same with a picture, such as a page. It is kept as it is, also in backups, so it should be no larger than a cover has to be.
    pub fn set_own_picture(&self, tracker: String, series: String, picture: Vec<u8>) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        let cover = self.keep_picture(&tracker, &series, &picture)?;
        self.set_own_cover(tracker, series, Some(cover))
    }
}

impl Vendetta {
    fn own(&self, tracker: &str) -> Result<Own> {
        let mut all = Own::new();
        for mut own in self.store.covers(tracker)? {
            if let Some(name) = own.cover.strip_prefix(PICTURE) {
                own.cover = url::Url::from_file_path(self.covers_dir.join(name)).map_err(|()| CoreError::internal("the data folder needs a full path"))?.into();
            }
            all.insert(own.series.clone(), own);
        }
        Ok(all)
    }

    /// Every picture has a name of its own, so that no copy of an earlier one is shown in its place.
    fn keep_picture(&self, tracker: &str, series: &str, picture: &[u8]) -> Result<String> {
        let key = Sha256::new().chain_update([tracker, series, ""].join("\n")).chain_update(picture).finalize();
        let name = key[..16].iter().map(|b| format!("{b:02x}")).collect::<String>();
        fs::create_dir_all(&self.covers_dir)?;
        fs::write(self.covers_dir.join(&name), picture)?;
        Ok(format!("{PICTURE}{name}"))
    }
    /// Removes those that no series has anymore.
    pub(crate) fn tidy_pictures(&self) -> Result<()> {
        let Ok(files) = fs::read_dir(&self.covers_dir) else { return Ok(()) };
        let used: HashSet<_> = self.store.all_covers()?.into_iter().filter_map(|cover| Some(cover.strip_prefix(PICTURE)?.to_owned())).collect();
        for file in files.flatten().filter(|f| !used.contains(&*f.file_name().to_string_lossy())) {
            fs::remove_file(file.path())?;
        }
        Ok(())
    }

    /// For a backup, which has to do without the files.
    pub(crate) fn pack_covers(&self, covers: &mut [OwnCover]) {
        for own in covers {
            if let Some(picture) = own.cover.strip_prefix(PICTURE).and_then(|name| fs::read(self.covers_dir.join(name)).ok()) {
                own.cover = format!("{PACKED}{}", STANDARD.encode(picture));
            }
        }
    }
    /// From a backup. Whoever made it doesn't get to name files.
    pub(crate) fn unpack_covers(&self, covers: Vec<OwnCover>) -> Result<Vec<OwnCover>> {
        let mut unpacked = vec![];
        for own in covers {
            if let Some(text) = own.cover.strip_prefix(PACKED) {
                let Ok(picture) = STANDARD.decode(text) else { continue };
                unpacked.push(OwnCover { cover: self.keep_picture(&own.tracker, &own.series, &picture)?, ..own });
            } else if !own.cover.starts_with(PICTURE) && !own.cover.starts_with("file:") {
                unpacked.push(own);
            }
        }
        Ok(unpacked)
    }

    fn looks(&self, tracker: &str) -> Result<Looks> {
        let mut all: Looks = self.own(tracker)?.into_iter().map(|(series, own)| (series, Look { cover: Some(own.cover), ..Default::default() })).collect();
        for (series, options) in self.store.series_options(tracker)?.into_iter().filter(|(_, o)| !o.title.is_empty()) {
            all.entry(series).or_default().title = Some(options.title);
        }
        for series in self.store.mature(tracker)? {
            all.entry(series).or_default().mature = true;
        }
        Ok(all)
    }
    /// Not every list says which series are for adults only, such as a tracker's library. So one that does is remembered.
    pub(crate) fn learn_mature<'a>(&self, tracker: &str, items: impl IntoIterator<Item = &'a SeriesItem>) -> Result<()> {
        let mature: Vec<_> = items.into_iter().filter(|i| i.mature).map(|i| i.id.as_str()).collect();
        if mature.is_empty() { Ok(()) } else { self.store.add_mature(tracker, &mature) }
    }
    /// With the reader's covers and titles in place of the tracker's.
    pub(crate) fn dressed<T: Dress>(&self, tracker: &str, mut value: T) -> Result<T> {
        let own = self.looks(tracker)?;
        if !own.is_empty() {
            value.dress(&own);
        }
        Ok(value)
    }
    /// The other way round, before an item is stored.
    pub(crate) fn undressed(&self, tracker: &str, mut item: SeriesItem) -> Result<SeriesItem> {
        let own = self.own(tracker)?.remove(&item.id);
        // A picture may have been replaced since the item was handed out.
        if item.cover.as_deref().is_some_and(|c| c.starts_with("file:") || own.as_ref().is_some_and(|o| o.cover == c)) {
            item.cover = own.and_then(|o| o.original);
        }
        // The tracker's name went to the front of the others.
        let title = self.store.series_options(tracker)?.remove(&item.id).map(|o| o.title);
        if title.is_some_and(|t| t == item.title) && !item.other_titles.is_empty() {
            item.title = item.other_titles.remove(0);
        }
        Ok(item)
    }
}

/// The name that stands there becomes the first of the others, unless it was changed already.
fn rename(title: &mut String, others: &mut Vec<String>, own: Option<&String>) {
    if let Some(own) = own.filter(|own| *own != title) {
        others.insert(0, std::mem::replace(title, own.clone()));
    }
}

/// Has series in it that can have another cover or title.
pub(crate) trait Dress {
    fn dress(&mut self, own: &Looks);
}
impl Dress for SeriesItem {
    fn dress(&mut self, own: &Looks) {
        if let Some(own) = own.get(&self.id) {
            self.cover = own.cover.clone().or(self.cover.take());
            rename(&mut self.title, &mut self.other_titles, own.title.as_ref());
            self.mature |= own.mature;
        }
    }
}
impl<T: Dress> Dress for Vec<T> {
    fn dress(&mut self, own: &Looks) {
        self.iter_mut().for_each(|t| t.dress(own));
    }
}
impl<T: Dress> Dress for Option<T> {
    fn dress(&mut self, own: &Looks) {
        self.iter_mut().for_each(|t| t.dress(own));
    }
}
impl Dress for Component {
    fn dress(&mut self, own: &Looks) {
        self.lists_mut().into_iter().for_each(|items| items.dress(own));
        if let Self::Comments(c) = self {
            c.items.iter_mut().for_each(|r| r.series.dress(own));
        }
    }
}
impl Dress for Page {
    fn dress(&mut self, own: &Looks) {
        self.sections.iter_mut().for_each(|s| s.component.dress(own));
    }
}
impl Dress for SeriesPage {
    fn dress(&mut self, own: &Looks) {
        self.page.dress(own);
        let Some(own) = own.get(&self.info.id) else { return };
        self.info.cover = own.cover.clone().or(self.info.cover.take());
        rename(&mut self.info.title, &mut self.info.alt_titles, own.title.as_ref());
        for section in &mut self.page.sections {
            if let Some(Component::Header(header)) = &mut section.component {
                header.cover = own.cover.clone().or(header.cover.take());
                if let Some(title) = own.title.as_ref().filter(|t| **t != header.title) {
                    header.subtitle = Some(std::mem::replace(&mut header.title, title.clone()));
                }
            }
        }
    }
}
macro_rules! dress {
    ($($type:ident . $field:ident),+) => {$(
        impl Dress for $type {
            fn dress(&mut self, own: &Looks) {
                self.$field.dress(own);
            }
        }
    )+};
}
dress!(SectionContent.component, SearchResults.items, LibraryEntry.item, HistoryEntry.item, Bookmark.item, CachedPage.value, CachedSection.value, CachedSeries.value);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use futures::executor::block_on;
    use serde_json::json;

    #[test]
    fn an_own_cover_shows_everywhere_but_isnt_stored() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let page = json!({ "info": { "id": "a", "title": "A", "cover": "theirs" }, "page": { "sections": [
            { "id": "h", "component": { "type": "seriesHeader", "title": "A", "cover": "theirs" } },
            { "id": "g", "component": { "type": "coverGrid", "items": [{ "id": "a", "title": "A", "cover": "theirs" }, { "id": "b", "title": "B", "cover": "b" }] } },
        ] } });
        let page: SeriesPage = serde_json::from_value(page).unwrap();
        core.store.cache_page("test", &core.cache_key("test", "series", &("a",)).unwrap(), &serde_json::to_string(&page).unwrap()).unwrap();
        core.set_own_cover(t(), "a".into(), Some("mine".into())).unwrap();

        let shown = core.cached_series(t(), "a".into()).unwrap().value;
        assert_eq!(shown.info.cover.as_deref(), Some("mine"));
        let text = serde_json::to_string(&shown.page).unwrap();
        assert!(!text.contains("theirs") && text.matches("mine").count() == 2 && text.contains(r#""cover":"b""#));

        let Some(Component::Series(crate::model::SeriesSet { items, .. })) = shown.page.sections[1].component.clone() else { panic!() };
        let tracking = serde_json::from_value(json!({ "status": "reading" })).unwrap();
        core.set_tracking(t(), items[0].clone(), Some(tracking)).unwrap();
        assert_eq!(core.library(t()).unwrap()[0].item.cover.as_deref(), Some("mine"));
        core.set_own_cover(t(), "a".into(), None).unwrap();
        assert_eq!(core.library(t()).unwrap()[0].item.cover.as_deref(), Some("theirs"));
    }

    #[test]
    fn what_a_list_calls_mature_is_mature_everywhere() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let item = |id: &str, mature: bool| SeriesItem { id: id.into(), title: id.into(), mature, ..Default::default() };
        for id in ["a", "b"] {
            core.set_tracking(t(), item(id, false), Some(serde_json::from_value(json!({ "status": "reading" })).unwrap())).unwrap();
        }
        let mature = || core.library(t()).unwrap().into_iter().filter(|e| e.item.mature).map(|e| e.item.id).collect::<String>();
        assert_eq!(mature(), "");
        core.learn_mature("test", &[item("a", true), item("b", false), item("c", true)]).unwrap();
        core.learn_mature("other", &[item("b", true)]).unwrap();
        assert_eq!(mature(), "a");
        core.store.remove_mature("test", "a").unwrap();
        assert_eq!(mature(), "");
    }

    #[test]
    fn an_own_title_shows_everywhere_but_isnt_stored() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let named = |title: &str| crate::SeriesOptions { title: title.into(), ..Default::default() };
        let item: SeriesItem = serde_json::from_value(json!({ "id": "a", "title": "Theirs", "other_titles": ["Another"] })).unwrap();
        let tracking = || Some(serde_json::from_value(json!({ "status": "reading" })).unwrap());
        core.set_tracking(t(), item, tracking()).unwrap();
        core.set_series_options(t(), "a".into(), named(" Mine ")).unwrap();
        let shown = core.library(t()).unwrap().remove(0).item;
        assert_eq!((shown.title.as_str(), shown.other_titles.first().map(String::as_str)), ("Mine", Some("Theirs")));
        // Dressed twice or stored again, it is still the same.
        assert_eq!(core.dressed("test", shown.clone()).unwrap(), shown);
        core.set_tracking(t(), shown, tracking()).unwrap();
        core.set_series_options(t(), "a".into(), named("")).unwrap();
        assert_eq!(core.library(t()).unwrap()[0].item.title, "Theirs");
    }

    #[test]
    fn a_picture_of_the_readers_own() {
        let (old, new, t) = (Fixture::new(), Fixture::new(), || "test".to_owned());
        let core = old.open();
        block_on(core.install_tracker(t(), None)).unwrap();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A", "cover": "theirs" })).unwrap();
        core.set_tracking(t(), item, Some(serde_json::from_value(json!({ "status": "reading" })).unwrap())).unwrap();
        let shown = |core: &Vendetta| core.library(t()).unwrap()[0].item.cover.clone().unwrap();
        let file = |address: String| url::Url::parse(&address).unwrap().to_file_path().unwrap();

        core.set_own_picture(t(), "a".into(), b"one".into()).unwrap();
        let first = file(shown(&core));
        assert_eq!(fs::read(&first).unwrap(), b"one");
        core.clear_cache().unwrap();
        core.set_own_picture(t(), "a".into(), b"two".into()).unwrap();
        assert_ne!(file(shown(&core)), first);
        assert!(!first.exists());

        let mut backup = core.make_backup().unwrap();
        for _ in 0..2 {
            let to = new.open();
            block_on(to.restore_backup(backup)).unwrap();
            assert_eq!(fs::read(file(shown(&to))).unwrap(), b"two");
            backup = to.make_backup().unwrap();
        }

        let second = file(shown(&core));
        core.set_own_cover(t(), "a".into(), None).unwrap();
        assert_eq!(shown(&core), "theirs");
        assert!(!second.exists());
        let named = ["picture:../vendetta.db", "file:///etc/passwd"].map(|cover| OwnCover { tracker: t(), series: "a".into(), cover: cover.into(), original: None });
        assert_eq!(core.unpack_covers(named.into()).unwrap(), []);
    }

    #[test]
    fn review2_set_own_cover_with_picture_url_deletes_file() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        core.set_own_picture(t(), "a".into(), b"my-page".into()).unwrap();
        let url = core.own_cover(t(), "a".into()).unwrap().unwrap();
        let path = url::Url::parse(&url).unwrap().to_file_path().unwrap();
        assert!(path.exists());

        // Passing back the file:// URL returned by covers()/own_cover() (as CoverViewer does).
        core.set_own_cover(t(), "a".into(), Some(url)).unwrap();
        assert!(path.exists(), "set_own_cover stored raw file:// and tidy_pictures deleted the cover file");
    }
}
