//! When the user last read each series, for everything that asks whether a series was left alone.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::listed_id;
use crate::dates::parse_timestamp;
use crate::library::text_search::parse_number;
use crate::{LibraryEntry, Result, Vendetta};

/// Progress that was imported from another app. The library only knows when it was imported, not when it was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ImportedProgress {
    pub chapter: String,
    /// In seconds since 1970.
    pub read_at: i64,
}

impl Vendetta {
    /// When the user last read each series, in seconds since 1970, by its id in the library. Not every tracker has that date, so the history of
    /// this device counts as well, and otherwise the last change. Imported progress counts from when it was read instead of when it was imported.
    pub(crate) fn last_activities(&self, tracker: &str, entries: &[LibraryEntry]) -> Result<HashMap<String, i64>> {
        let (read_here, imported) = (self.last_read_times(tracker)?, self.imported_progress(tracker)?);
        let date = |date: &Option<String>| date.as_deref().and_then(parse_timestamp);
        Ok(entries.iter().filter_map(|e| {
            let read_here = e.all_ids().filter_map(|id| read_here.get(id)).max().copied();
            let imported = e.all_ids().filter_map(|id| imported.get(id)).find(|i| is_imported_chapter(&i.chapter, e.tracking.chapter.as_deref()));
            let at = match imported {
                Some(imported) => read_here.max(Some(imported.read_at)),
                None => read_here.max(date(&e.read_at)).or_else(|| date(&e.updated_at)),
            };
            Some((e.item.id.clone(), at?))
        }).collect())
    }
    /// By the ids in the tracker's library.
    fn imported_progress(&self, tracker: &str) -> Result<HashMap<String, ImportedProgress>> {
        let mut found = HashMap::new();
        for owner in self.trackers_in(tracker.to_owned())? {
            let options = self.store.all_series_options(&owner)?.into_iter();
            found.extend(options.filter_map(|(id, o)| Some((if owner == tracker { id } else { listed_id(&owner, &id) }, o.imported_progress?))));
        }
        Ok(found)
    }
}

/// Whether the progress is still the imported one. Trackers that only store whole numbers have 12 instead of 12.5. A higher number was read later.
fn is_imported_chapter(imported: &str, current: Option<&str>) -> bool {
    let [imported_number, current_number] = [Some(imported), current].map(parse_number);
    Some(imported) == current || current_number.is_some() && (current_number == imported_number || current_number == imported_number.map(f64::floor))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::format_iso;
    use crate::model::LibraryRailKind;
    use crate::store::now;
    use crate::tests::Fixture;
    use crate::{SeriesItem, SeriesOptions, Tracking};

    const DAY_SECONDS: i64 = 86_400;

    /// The series that the user was reading and left alone.
    fn inactive(core: &Vendetta) -> Vec<String> {
        core.library_rail("test".into(), LibraryRailKind::Inactive).unwrap().into_iter().map(|item| item.id).collect()
    }

    #[test]
    fn imported_progress_counts_from_when_it_was_read() {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), chapter: Some("50".into()), ..Default::default() };
        let updated_today = |(id, read): (&str, &str)| LibraryEntry {
            item: item(id), tracking: Tracking { chapter: Some(read.into()), ..Default::default() }, updated_at: Some(format_iso(now())),
            read_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let library = [("same", "5"), ("rounded", "12"), ("read further", "13"), ("read the extra chapter", "12.5")];
        core.store.replace_library("test", &library.map(updated_today)).unwrap();
        assert!(inactive(&core).is_empty());
        for (id, chapter) in [("same", "5"), ("rounded", "12.5"), ("read further", "12.5"), ("read the extra chapter", "12")] {
            let imported = Some(ImportedProgress { chapter: chapter.into(), read_at: now() - 200 * DAY_SECONDS });
            core.store.save_series_options("test", id, &SeriesOptions { imported_progress: imported, ..Default::default() }).unwrap();
        }
        let mut found = inactive(&core);
        found.sort();
        assert_eq!(found, ["rounded", "same"]);
        core.set_tracking("test".into(), item("same"), Some(Tracking { chapter: Some("6".into()), ..Default::default() })).unwrap();
        assert_eq!(inactive(&core), ["rounded"], "more was read here");
    }
}
