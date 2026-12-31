//! Restores single series from a backup, for example after an edit by mistake. `restore_backup` skips the libraries of signed-in trackers.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::backup::local_backups::WayBack;
use crate::library::privacy::{Disclosure, Surface};
use crate::library::text_search::{NameKey, parse_number};
use crate::model::SeriesItem;
use crate::store::begin_action;
use crate::t;
use crate::{Result, Tracking, Vendetta};

/// A series whose tracking differs from the backup.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChangedSeries {
    pub tracker: String,
    pub tracker_name: String,
    pub item: SeriesItem,
    /// Such as "Now: Reading · Chapter 3".
    pub current_text: String,
    pub backup_text: String,
    pub tracking: Tracking,
}

fn describe_tracking(tracking: &Tracking) -> String {
    let chapter = tracking.chapter.as_ref().map(t::chapters::chapter);
    let volume = tracking.volume.as_ref().map(t::chapters::volume);
    let score = tracking.score.map(t::lists::score);
    [Some(tracking.status.label()), volume, chapter, score].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

#[uniffi::export]
impl Vendetta {
    /// The series whose tracking differs between the content of a backup and the current libraries: first removed series, then series with lower progress, then
    /// series that only have more progress. Series added after the backup and locked series are left out.
    pub fn series_changed_since(&self, backup: Vec<u8>) -> Result<Vec<ChangedSeries>> {
        // Without an account the tracker's library isn't on this device, and a restored series would only be a pending edit that could overwrite
        // newer changes.
        let names: HashMap<_, _> = self.trackers()?.into_iter().filter(|t| t.account.is_some()).map(|t| (t.id, t.name)).collect();
        let mut libraries: HashMap<String, HashMap<String, Tracking>> = HashMap::new();
        let (mut changed, privacy) = (vec![], self.privacy_rules()?);
        for row in super::parse_backup(&backup)?.tables.library {
            let Some(tracker_name) = names.get(&row.tracker) else { continue };
            if self.disclosure(&privacy, Surface::App, &row.tracker, &row.entry.item) == Disclosure::Hidden {
                continue;
            }
            if !libraries.contains_key(&row.tracker) {
                libraries.insert(row.tracker.clone(), self.store.library(&row.tracker)?.into_iter().map(|e| (e.item.id, e.tracking)).collect());
            }
            let (current, previous) = (libraries[&row.tracker].get(&row.entry.item.id), row.entry.tracking);
            let rank = match current {
                None => 0,
                Some(current) if (current.status, &current.chapter, &current.volume, current.score) == (previous.status, &previous.chapter, &previous.volume, previous.score) => continue,
                Some(current) => {
                    let position = |t: &Tracking| parse_number(t.chapter.as_deref()).unwrap_or_default();
                    if position(current).partial_cmp(&position(&previous)) == Some(Ordering::Greater) { 2 } else { 1 }
                }
            };
            let current_text = current.map_or_else(|| t::backup::NOT_IN_THE_LIBRARY.get().to_owned(), describe_tracking);
            changed.push((rank, ChangedSeries {
                tracker_name: tracker_name.clone(),
                current_text: t::backup::now(current_text),
                backup_text: t::backup::before(describe_tracking(&previous)),
                item: self.with_display_details(&row.tracker, row.entry.item)?,
                tracking: previous,
                tracker: row.tracker,
            }));
        }
        changed.sort_by_cached_key(|(rank, s)| (*rank, NameKey::of_title(&s.item.title)));
        Ok(changed.into_iter().map(|(_, s)| s).collect())
    }

    /// Sets the tracking of each series to `tracking`, after creating a local backup of the current state. Call `sync` afterwards.
    pub fn restore_series(&self, series: Vec<ChangedSeries>) -> Result<()> {
        self.create_way_back(WayBack::Restoring)?;
        let _action = begin_action()?;
        for s in series {
            // Linked trackers aren't changed: the user picks the series of each tracker separately.
            self.save_tracking(s.tracker, s.item, Some(s.tracking), true, |_| false)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::Fixture;
    use crate::all_sources::BUILT_IN;
    use crate::{Account, CategoryRule, SeriesItem, Tracking, TrackingStatus};
    use serde_json::json;

    fn account() -> Account {
        Account { id: "me".into(), name: "Me".into(), avatar: None }
    }

    #[test]
    fn single_series_can_be_restored() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_account("test", &account()).unwrap();
        let set = |id: &str, tracking: Option<(&str, f64)>| {
            let tracking = tracking.map(|(chapter, score)| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), score: Some(score), ..Default::default() });
            core.set_tracking(t(), serde_json::from_value(json!({ "id": id, "title": id })).unwrap(), tracking).unwrap();
        };
        for id in ["same", "further", "back", "gone"] {
            set(id, Some(("5", 8.0)));
        }
        let backup = core.create_backup().unwrap();
        set("further", Some(("9", 8.0)));
        set("back", Some(("1", 8.0)));
        set("gone", None);
        set("new", Some(("1", 1.0)));
        let changed = core.series_changed_since(backup.clone()).unwrap();
        assert_eq!(changed.iter().map(|s| s.item.id.as_str()).collect::<Vec<_>>(), ["gone", "back", "further"]);
        assert_eq!((changed[0].current_text.as_str(), changed[1].current_text.as_str(), changed[1].backup_text.as_str()), ("Now: not in the library", "Now: Reading · Chapter 1 · Score 8", "Then: Reading · Chapter 5 · Score 8"));
        core.add_category(t(), "Secret".into()).unwrap();
        core.set_category_rule(t(), "Secret".into(), CategoryRule::Locked).unwrap();
        core.set_category_membership(t(), "Secret".into(), vec!["further".into()], true).unwrap();
        assert_eq!(core.series_changed_since(backup.clone()).unwrap(), changed[..2], "locked series are left out");
        core.restore_series(changed[..2].to_vec()).unwrap();
        let mut chapters: Vec<_> = core.library(t()).unwrap().into_iter().map(|e| (e.item.id, e.tracking.chapter.unwrap())).collect();
        chapters.sort();
        let entry = |id: &str, chapter: &str| (id.to_owned(), chapter.to_owned());
        assert_eq!(chapters, [entry("back", "5"), entry("further", "9"), entry("gone", "5"), entry("new", "1"), entry("same", "5")]);
    }

    #[test]
    fn restores_only_selected_series_of_signed_in_trackers() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_account("test", &account()).unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let reading_at = |chapter: &str, volume: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: Some(volume.into()), ..Default::default() };
        let source_series = crate::all_sources::series_id(crate::sources::SourceBackend::Device, "1", "own");
        core.set_tracking(t(), item("a"), Some(reading_at("5", "1"))).unwrap();
        core.set_tracking(BUILT_IN.into(), item(&source_series), Some(reading_at("5", "1"))).unwrap();
        core.store.link_series(("test", &item("a")), (BUILT_IN, &item(&source_series))).unwrap();
        let backup = core.create_backup().unwrap();
        core.save_tracking(t(), item("a"), Some(reading_at("10", "1")), true, |_| false).unwrap();
        core.save_tracking(BUILT_IN.into(), item(&source_series), Some(reading_at("12", "1")), true, |_| false).unwrap();
        let changed = core.series_changed_since(backup.clone()).unwrap();
        assert_eq!(changed.len(), 2, "each tracker has its own row");
        core.restore_series(changed.into_iter().filter(|s| s.tracker == "test").collect()).unwrap();
        let chapter = |tracker: &str, id: &str| core.tracking_of(tracker, id).unwrap().unwrap().chapter.unwrap();
        assert_eq!((chapter("test", "a"), chapter(BUILT_IN, &source_series)), ("5".to_owned(), "12".to_owned()));

        core.save_tracking(t(), item("a"), Some(reading_at("5", "2")), true, |_| false).unwrap();
        let backup = core.create_backup().unwrap();
        core.save_tracking(t(), item("a"), Some(reading_at("5", "3")), true, |_| false).unwrap();
        let changed = core.series_changed_since(backup.clone()).unwrap();
        assert_eq!((changed[0].backup_text.as_str(), changed[0].current_text.as_str()), ("Then: Reading · Volume 2 · Chapter 5", "Now: Reading · Volume 3 · Chapter 5"));

        core.store.clear_library("test").unwrap();
        core.store.remove_account("test").unwrap();
        assert!(core.series_changed_since(backup.clone()).unwrap().is_empty(), "the tracker has no account");
    }
}
