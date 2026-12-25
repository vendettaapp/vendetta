//! What the reader wants of single series, other than how they are read: private, quiet, always downloaded, or not at all.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::undo::Undo;
use crate::model::{SeriesInfo, SeriesItem};
use crate::settings::options::choices;
use crate::t;
use crate::{Result, Vendetta};

choices! {
    /// How many unread chapters of a series stay on the device, whatever is read.
    KeepReady { #[default] Off = t::keep_ready::OFF, Next3 = t::keep_ready::NEXT3, Next5 = t::keep_ready::NEXT5, Next10 = t::keep_ready::NEXT10, All = t::keep_ready::ALL }
}
impl KeepReady {
    pub(crate) fn count(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::Next3 => Some(3),
            Self::Next5 => Some(5),
            Self::Next10 => Some(10),
            Self::All => Some(usize::MAX),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct SeriesOptions {
    /// Reading it leaves no history, and the tracker isn't told.
    pub is_private: bool,
    /// No notifications about it.
    pub is_quiet: bool,
    pub ready: KeepReady,
    /// The reader's own words. The tracker never gets them.
    #[uniffi(default = "")]
    pub note: String,
    /// What the reader calls it, instead of the tracker's name. Empty for the latter.
    #[uniffi(default = "")]
    pub title: String,
}

impl SeriesInfo {
    /// For lists.
    pub(crate) fn item(self) -> SeriesItem {
        SeriesItem { id: self.id, title: self.title, other_titles: self.alt_titles, cover: self.cover, genres: self.genres, chapter: self.latest_chapter, mature: self.mature, ..Default::default() }
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn series_options(&self, tracker: String, series: String) -> Result<SeriesOptions> {
        let (tracker, series) = self.real(tracker, series);
        Ok(self.store.series_options(&tracker)?.remove(&series).unwrap_or_default())
    }
    pub fn set_series_options(&self, tracker: String, series: String, options: SeriesOptions) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        self.store.set_series_options(&tracker, &series, &SeriesOptions { note: options.note.trim().to_owned(), title: options.title.trim().to_owned(), ..options })
    }
    /// Whether reading a series leaves anything behind, by all settings that have a say.
    pub fn reads_privately(&self, tracker: String, series: String, is_mature: bool) -> Result<bool> {
        let options = self.app_options()?;
        Ok(options.is_private || options.hides_mature_reading && is_mature || self.series_options(tracker, series)?.is_private)
    }

    /// Those that the reader isn't interested in stay out of lists and search, but not out of the library. The last one first.
    pub fn unwanted_series(&self, tracker: String) -> Result<Vec<SeriesItem>> {
        if tracker != BUILT_IN {
            return self.dressed(&tracker, self.store.unwanted(&tracker)?);
        }
        let mut all = vec![];
        for tracker in self.all_trackers()? {
            all.extend(self.dressed(&tracker, self.store.unwanted(&tracker)?)?.into_iter().map(|i| listed_item(&tracker, i)));
        }
        Ok(all)
    }
    pub fn set_unwanted(&self, tracker: String, item: SeriesItem, unwanted: bool) -> Result<Arc<Undo>> {
        let (tracker, item) = self.real_item(tracker, item);
        let undo = self.undo_unwanted(&tracker, &item, unwanted);
        if unwanted { self.store.add_unwanted(&tracker, &self.undressed(&tracker, item)?) } else { self.store.remove_unwanted(&tracker, &item.id) }?;
        Ok(undo)
    }
}

impl Vendetta {
    pub(crate) fn unwanted_ids(&self, tracker: &str) -> Result<HashSet<String>> {
        Ok(self.unwanted_series(tracker.to_owned())?.into_iter().map(|i| i.id).collect())
    }
    /// The ids of series that give no notifications.
    pub(crate) fn quiet_series(&self, tracker: &str) -> Result<HashSet<String>> {
        Ok(self.store.series_options(tracker)?.into_iter().filter(|(_, o)| o.is_quiet).map(|(series, _)| series).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn single_series_are_private() {
        let (fixture, t, s) = (Fixture::new(), || "test".to_owned(), |s: &str| s.to_owned());
        let core = fixture.open();
        core.set_series_options(t(), s("a"), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        let is_private = |series: &str, is_mature| core.reads_privately(t(), s(series), is_mature).unwrap();
        assert_eq!([is_private("a", false), is_private("b", true)], [true, false]);
        core.set_app_options(crate::AppOptions { hides_mature_reading: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!([is_private("b", false), is_private("b", true)], [false, true]);
        core.set_series_options(t(), s("a"), SeriesOptions { note: " For later\n".into(), ..Default::default() }).unwrap();
        assert_eq!(core.series_options(t(), s("a")).unwrap().note, "For later");
        core.set_series_options(t(), s("a"), SeriesOptions { note: " ".into(), ..Default::default() }).unwrap();
        assert!(!is_private("a", false) && core.store.series_options("test").unwrap().is_empty());
    }
}
