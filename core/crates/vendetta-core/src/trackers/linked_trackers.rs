//! Links one series on several trackers. The user confirms which entries belong together, and from then on a change to one is applied to all.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::all_sources::BUILT_IN;
use crate::backup::import::{ImportMatch, page_urls, merge_tracking};
use crate::library::PendingEdit;
use crate::log::{LogArea, mark_title};
use crate::{CoreError, LibraryEntry, Result, SeriesItem, Tracker, Tracking, TrackingField, TrackingStatus, Vendetta, describe_error};

/// A series on one tracker.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackerSeries {
    pub tracker: String,
    pub item: SeriesItem,
}

/// A tracker that doesn't have the series in the user's library anymore, although nobody removed it here.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GoneSeries {
    pub tracker: String,
    pub name: String,
    pub icon_path: Option<String>,
    /// The series on that tracker, for `resolve_removed_series`.
    pub series: String,
}

/// Another tracker that the series can be linked to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OtherTracker {
    pub id: String,
    pub name: String,
    pub icon_path: Option<String>,
    /// The series on that tracker, if it is linked.
    pub item: Option<SeriesItem>,
    /// Such as "Reading · Chapter 54".
    pub detail: Option<String>,
    /// Several series could match, and the user hasn't chosen one.
    pub needs_choice: bool,
}

#[uniffi::export]
impl Vendetta {
    /// The trackers that the user is signed in to, except the series' own one. A series from a source can be linked to all of them.
    pub fn other_trackers(&self, tracker: String, series: String) -> Result<Vec<OtherTracker>> {
        let (owner, series) = self.resolve_series(tracker, series);
        let ambiguous = self.series_options(owner.clone(), series.clone())?.ambiguous_trackers;
        let linked_series: HashMap<_, _> = self.store.linked_series(&owner, &series)?.into_iter().map(|t| (t.tracker, t.item)).collect();
        let mut trackers = vec![];
        for t in self.trackers()?.into_iter().filter(|t| !t.is_built_in && t.id != owner && (owner == BUILT_IN || t.account.is_some())) {
            let item = linked_series.get(&t.id).cloned();
            let detail = match &item {
                Some(item) => self.store.entry(&t.id, &item.id)?.map(|e| e.tracking.summary()),
                None => None,
            };
            trackers.push(OtherTracker { needs_choice: item.is_none() && ambiguous.contains(&t.id), id: t.id, name: t.name, icon_path: t.icon_path, item, detail });
        }
        Ok(trackers)
    }

    /// The trackers that lost the series, among its own one and those that it is linked to, until the user decided about it.
    pub fn trackers_without(&self, tracker: String, series: String) -> Result<Vec<GoneSeries>> {
        let (owner, series) = self.resolve_series(tracker, series);
        let linked = self.store.linked_series(&owner, &series)?.into_iter().map(|t| (t.tracker, t.item.id));
        let mut gone = vec![];
        for (tracker, series) in [(owner.clone(), series.clone())].into_iter().chain(linked) {
            if self.store.removed_series(&tracker)?.iter().any(|e| e.item.id == series)
                && let Some(Tracker { name, icon_path, .. }) = self.trackers()?.into_iter().find(|t| t.id == tracker)
            {
                gone.push(GoneSeries { tracker, name, icon_path, series });
            }
        }
        Ok(gone)
    }

    /// Searches for the series on another tracker, by its titles and by the links that both pages have.
    pub async fn match_on_tracker(&self, tracker: String, series: String, other: String) -> Result<ImportMatch> {
        let (owner, series) = self.resolve_series(tracker, series);
        let page = match self.cached_series(owner.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => self.load_series(owner, series).await?,
        };
        let titles: Vec<_> = [&page.info.title].into_iter().chain(&page.info.alt_titles).cloned().collect();
        let pages: Vec<_> = page_urls(&page).into_iter().map(str::to_owned).collect();
        self.match_series(&other, &titles, &pages).await
    }

    /// Links the two series. From then on they share everything, such as sources and what was read. The progress of the more advanced one
    /// counts. Call `sync` for `tracker` afterwards.
    pub fn link_tracker_series(&self, tracker: String, item: SeriesItem, other: String, linked: SeriesItem) -> Result<()> {
        let (owner, item) = self.resolve_item(tracker, item);
        if owner == other {
            return Err(CoreError::internal("a series can't be tracked together with itself"));
        }
        let (item, linked) = (self.with_original_details(&owner, item)?, self.with_original_details(&other, linked)?);
        for (tracker, series) in [(&owner, &item.id), (&other, &linked.id)] {
            // The source where the series was found stays one of its sources.
            if tracker == BUILT_IN && self.store.source_links(tracker, series)?.is_empty() {
                self.store.add_source_link(tracker, series, &self.original_link(series)?)?;
            }
        }
        self.store.link_series((&owner, &item), (&other, &linked))?;
        self.set_removed(&other, &linked.id, false)?;
        let Some(progress) = self.tracking_of(&owner, &item.id)? else { return Ok(()) };
        // The progress is sent when the user signs in there.
        if other != BUILT_IN && self.store.account(&other)?.is_none() {
            return Ok(());
        }
        let existing = self.tracking_of(&other, &linked.id)?;
        let scaled_existing = existing.clone().map(|t| self.with_score_on_ten(&other, t)).transpose()?;
        // Notes and lists belong to one tracker.
        let incoming = Tracking { note: None, lists: vec![], ..self.with_score_on_ten(&owner, progress)? };
        let Some(incoming) = self.with_offset((&owner, &item.id), (&other, &linked.id), incoming)? else { return Ok(()) };
        let is_private = incoming.is_private;
        let mut merged_progress = self.convert_tracking(&other, merge_tracking(scaled_existing.as_ref(), incoming))?;
        merged_progress = self.without_unsupported_progress((&other, &linked.id), existing.as_ref(), merged_progress, false)?;
        if is_private && !merged_progress.is_private && existing.is_none() && other != BUILT_IN {
            return Ok(());
        }
        merged_progress.score = existing.as_ref().and_then(|t| t.score).or(merged_progress.score);
        if existing.as_ref() == Some(&merged_progress) {
            return Ok(());
        }
        if other == BUILT_IN { self.save_local_tracking(linked, Some(merged_progress)) } else { self.store.save_edit(&other, linked, Some(merged_progress)) }
    }
    /// Unlinks the series. The entry on the other tracker stays, and both keep the data that they shared until then.
    pub fn unlink_tracker_series(&self, tracker: String, series: String, other: String) -> Result<()> {
        let (owner, series) = self.resolve_series(tracker, series);
        let linked = self.store.linked_series(&owner, &series)?.into_iter().find(|t| t.tracker == other);
        self.store.unlink_series(&owner, &series, &other)?;
        self.exclude_tracker(&owner, &series, &other)?;
        // The other series must not be linked to this one automatically either.
        linked.map_or(Ok(()), |t| self.exclude_tracker(&other, &t.item.id, &owner))
    }
    /// The user doesn't want to choose the matching series.
    pub fn dismiss_tracker_match(&self, tracker: String, series: String, other: String) -> Result<()> {
        let (owner, series) = self.resolve_series(tracker, series);
        self.exclude_tracker(&owner, &series, &other)
    }

    /// Links series that were added or read on `tracker` within the last day to the other trackers, a few at a time. Returns whether a
    /// library changed. Series that can't be looked up now are tried again next time.
    pub async fn link_new_series(&self, tracker: String) -> Result<bool> {
        // Several libraries can change at the same time, and each looks for its own series.
        let _lock = self.linking.lock().await;
        let options = self.app_options()?;
        let yesterday = self.store.yesterday()?;
        let (mut did_link, mut options_of) = (false, HashMap::new());
        let others: Vec<_> = self.trackers()?.into_iter().filter(|t| t.account.is_some() && t.id != tracker && options.for_tracker(&t.id).links_new_series()).collect();
        if others.is_empty() {
            return Ok(false);
        }
        let private = self.private_series()?;
        for other in others {
            let can_hide = other.tracking.as_ref().is_some_and(|t| t.keeps.contains(&TrackingField::Private));
            let mut candidates = self.unlinked_entries(&tracker, &other.id)?;
            // A series that is private on another tracker or only in this app must not be added publicly either.
            let is_public = |e: &LibraryEntry| e.all_ids().all(|id| !private.contains(&self.resolve_series(tracker.clone(), id.clone())));
            candidates.retain(|e| e.updated_at.as_ref().is_some_and(|date| *date > yesterday) && (can_hide && e.tracking.is_private || is_public(e)));
            candidates.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            let mut remaining = 5;
            for LibraryEntry { item, .. } in candidates {
                if remaining == 0 {
                    break;
                }
                let (owner, series) = self.resolve_series(tracker.clone(), item.id.clone());
                let options_by_series = match options_of.entry(owner.clone()) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(self.store.all_series_options(&owner)?),
                };
                let series_options = options_by_series.get(&series).cloned().unwrap_or_default();
                if series_options.is_private || series_options.ambiguous_trackers.contains(&other.id) || series_options.excluded_trackers.contains(&other.id) {
                    continue;
                }
                remaining -= 1;
                match self.match_on_tracker(tracker.clone(), item.id.clone(), other.id.clone()).await {
                    Ok(result) => {
                        let outcome = if result.is_certain { "certain match" } else if result.candidates.is_empty() { "no match" } else { "no certain match" };
                        self.platform.log_note(LogArea::Trackers, format!("Looked for {} on {}: {outcome}", mark_title(&item.title), other.id));
                        // A match that is already linked to another series isn't certain.
                        let is_free = |linked: &SeriesItem| Ok::<_, CoreError>(!self.store.linked_series(&other.id, &linked.id)?.iter().any(|t| t.tracker == owner));
                        if let Some(linked) = result.candidates.first().filter(|_| result.is_certain) && is_free(linked)? {
                            self.link_tracker_series(tracker.clone(), item, other.id.clone(), linked.clone())?;
                            did_link = true;
                        } else if result.candidates.is_empty() {
                            self.exclude_tracker(&owner, &series, &other.id)?;
                        } else {
                            self.update_series_options(&owner, &series, |mut o| {
                                o.ambiguous_trackers.push(other.id.clone());
                                o
                            })?;
                        }
                    }
                    Err(e) => {
                        self.platform.log_warning(LogArea::Trackers, format!("Couldn't look up a series on {}: {}", other.id, e.log_text()));
                        if !describe_error(e).is_item_specific {
                            break;
                        }
                    }
                }
            }
        }
        Ok(did_link)
    }
}

impl Vendetta {
    /// The tracking of a series that comes back to a library. The trackers that it is linked to may have changed in the meantime, so they count,
    /// except for a lower progress.
    pub(crate) fn caught_up(&self, tracker: &str, series: &str, mut tracking: Tracking) -> Result<Tracking> {
        for linked in self.store.linked_series(tracker, series)? {
            let Some(progress) = self.tracking_of(&linked.tracker, &linked.item.id)? else { continue };
            // Notes and lists belong to one tracker.
            let progress = Tracking { note: None, lists: vec![], ..self.with_score_on_ten(&linked.tracker, progress)? };
            let Some(progress) = self.with_offset((&linked.tracker, &linked.item.id), (tracker, series), progress)? else { continue };
            let progress = self.without_unsupported_progress((tracker, series), Some(&tracking), self.convert_tracking(tracker, progress)?, false)?;
            tracking = merge_tracking(Some(&progress), tracking);
        }
        Ok(tracking)
    }
    fn exclude_tracker(&self, tracker: &str, series: &str, other: &str) -> Result<()> {
        self.update_series_options(tracker, series, |mut o| {
            o.ambiguous_trackers.retain(|t| t != other);
            if !o.excluded_trackers.iter().any(|t| t == other) {
                o.excluded_trackers.push(other.to_owned());
            }
            o
        })
    }
    /// Remembers whether the user removed the series from the library of a tracker. This only matters for linked series.
    pub(crate) fn set_removed(&self, tracker: &str, series: &str, is_removed: bool) -> Result<()> {
        let was_removed = self.store.series_options(tracker, series)?.removed_from.iter().any(|t| t == tracker);
        if was_removed == is_removed || is_removed && self.store.linked_series(tracker, series)?.is_empty() {
            return Ok(());
        }
        self.update_series_options(tracker, series, |mut o| {
            o.removed_from.retain(|t| t != tracker);
            o.removed_from.extend(is_removed.then(|| tracker.to_owned()));
            o
        })
    }
    /// Whether the user removed the series here or on the tracker's site, and didn't add it again.
    fn is_removed(&self, tracker: &str, series: &str) -> Result<bool> {
        Ok(self.store.series_options(tracker, series)?.removed_from.iter().any(|t| t == tracker) || self.store.removed_series(tracker)?.iter().any(|e| e.item.id == series))
    }
    pub(crate) fn tracking_of(&self, tracker: &str, series: &str) -> Result<Option<Tracking>> {
        Ok(self.store.entry(tracker, series)?.map(|e| e.tracking))
    }
    /// Scores are converted to a scale from 0 to 10 before they go to another tracker.
    pub(crate) fn with_score_on_ten(&self, tracker: &str, tracking: Tracking) -> Result<Tracking> {
        let max_score = if tracker == BUILT_IN { None } else { self.manifest(tracker).ok().and_then(|m| m.tracking?.score).map(|s| s.max) };
        Ok(Tracking { score: tracking.score.map(|s| s * 10.0 / max_score.unwrap_or(10.0)), ..tracking })
    }

    /// Applies a change to the linked series on other trackers. Only the changed fields are copied, because the others may be more advanced
    /// or have another score. A series that is removed from one library stays in the others.
    pub(crate) fn update_linked_trackers(&self, tracker: &str, series: &str, previous: Option<Tracking>, current: Tracking, should_update: impl Fn(&str) -> bool) -> Result<()> {
        let linked_series: Vec<_> = self.store.linked_series(tracker, series)?.into_iter().filter(|t| should_update(&t.tracker)).collect();
        if linked_series.is_empty() {
            return Ok(());
        }
        // Notes and lists belong to one tracker.
        let prepare = |t: Tracking| self.with_score_on_ten(tracker, Tracking { note: None, lists: vec![], ..t });
        let (previous, current) = (previous.map(prepare).transpose()?, prepare(current)?);
        for linked in linked_series {
            let is_built_in = linked.tracker == BUILT_IN;
            if !is_built_in && self.store.account(&linked.tracker)?.is_none() {
                continue;
            }
            let existing = self.tracking_of(&linked.tracker, &linked.item.id)?;
            if existing.is_none() && self.is_removed(&linked.tracker, &linked.item.id)? {
                continue;
            }
            let with_offset = |t: Tracking| self.with_offset((tracker, series), (&linked.tracker, &linked.item.id), t);
            // A tracker whose entry starts with a later season has nothing to update yet.
            let Some(current) = with_offset(current.clone())? else { continue };
            let base = previous.clone().map(|t| Ok::<_, CoreError>(with_offset(t.clone())?.unwrap_or(Tracking { chapter: None, volume: None, ..t }))).transpose()?;
            let mut base = base.map(|t| self.convert_tracking(&linked.tracker, t)).transpose()?;
            let moves_on = current.is_in_later_volume(base.as_ref());
            let first_volume = |t: &Tracking| Tracking { volume: t.volume.clone().or(Some("1".into())), ..t.clone() };
            // Chapter 1 of the second volume isn't a step back from chapter 10 without a volume.
            let known = existing.as_ref().map(|e| if moves_on && base.as_ref().is_some_and(|b| b.volume.is_none() && !e.has_higher_chapter(b)) { first_volume(e) } else { e.clone() });
            base = base.map(|b| if moves_on { first_volume(&b) } else { b });
            let edit = PendingEdit { series: linked.item.id.clone(), base, desired: Some(self.convert_tracking(&linked.tracker, current.clone())?) };
            let mut updated = edit.merged_with(known.as_ref()).map(|t| self.without_unsupported_progress((&linked.tracker, &linked.item.id), existing.as_ref(), t, false)).transpose()?;
            // A private series isn't added to a tracker that can't hide it.
            if current.is_private && existing.is_none() && !is_built_in && updated.as_ref().is_none_or(|w| !w.is_private) {
                continue;
            }
            if let (Some(updated), Some(existing)) = (&mut updated, &existing)
                && !updated.has_same_position(existing) && current.status == TrackingStatus::Reading && matches!(existing.status, TrackingStatus::Planned | TrackingStatus::OnHold)
            {
                updated.status = current.status;
            }
            let updated = updated.map(|w| self.with_status_dates((&linked.tracker, &linked.item.id), existing.as_ref(), w)).transpose()?;
            if existing == updated {
                continue;
            }
            self.clear_unread_if_completed(&linked.tracker, &linked.item.id, updated.as_ref())?;
            if is_built_in {
                self.save_local_tracking(linked.item, updated)?;
            } else {
                self.store.save_edit(&linked.tracker, linked.item, updated)?;
            }
        }
        Ok(())
    }

    /// Syncs the other trackers that have pending changes of linked series. Their errors are shown when the user opens them.
    pub(crate) async fn sync_linked_trackers(&self, tracker: &str) -> Result<()> {
        for other in self.store.linked_trackers_with_pending_edits(tracker)? {
            if self.store.account(&other)?.is_some()
                && let Err(e) = self.sync_tracker(&other, false, true).await
            {
                self.platform.log_warning(LogArea::Trackers, format!("The changes of {other} have to wait: {}", e.log_text()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fixture, package_with, publish};
    use crate::trackers::differences::tests::install_tracker_with;
    use crate::Account;
    use futures::executor::block_on;
    use serde_json::json;

    const OTHER: &str = r#"
export default {
  search: { query: () => ({ items: [{ id: "x", title: "Else" }, { id: "b1", title: "The One" }], cursor: null }) },
  series: (id) => ({ info: { id, title: "The One" }, page: { sections: [] } }),
};"#;

    #[test]
    fn changes_are_applied_to_all_linked_trackers() {
        let fixture = Fixture::new();
        let score = json!({ "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0, "max": 100, "step": 10 } } });
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", OTHER, score));
        let (core, a, b) = (fixture.open(), "test", "second");
        block_on(core.install_tracker(a.into(), None)).unwrap();
        core.store.save_tracker(b, "1.0.0", "", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let account = Account { id: "me".into(), name: "Me".into(), avatar: None };
        core.store.save_account(b, &account).unwrap();
        let reading = |chapter: &str, score| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), score, ..Default::default() };
        let entries = |tracker: &str| core.store.library(tracker).unwrap().into_iter().map(|e| (e.item.id, e.tracking)).collect::<Vec<_>>();

        let result = block_on(core.match_on_tracker(a.into(), "a1".into(), a.into())).unwrap();
        assert!(result.is_certain && result.candidates[0].id == "b1");

        // The second tracker's scores go up to 10, the first tracker's up to 100.
        core.set_tracking(b.into(), item("b1"), Some(reading("9", None))).unwrap();
        core.set_tracking(a.into(), item("a1"), Some(reading("5", Some(80.0)))).unwrap();
        core.link_tracker_series(a.into(), item("a1"), b.into(), item("b1")).unwrap();
        assert_eq!(entries(b), [("b1".to_owned(), reading("9", Some(8.0)))], "the one that is further stays");
        core.set_tracking(a.into(), item("a1"), Some(reading("12", Some(80.0)))).unwrap();
        assert_eq!(entries(b)[0].1, reading("12", Some(8.0)));

        // Changes go both ways, but only to trackers with an account.
        core.set_tracking(b.into(), item("b1"), Some(reading("13", Some(9.0)))).unwrap();
        assert_eq!(entries(a)[0].1, reading("12", Some(80.0)));
        core.store.save_account(a, &account).unwrap();
        core.set_tracking(b.into(), item("b1"), Some(reading("14", Some(9.0)))).unwrap();
        assert_eq!(entries(a)[0].1, reading("14", Some(80.0)), "the score didn't change this time");
        core.set_tracking(b.into(), item("b1"), Some(reading("14", Some(7.0)))).unwrap();
        assert_eq!(entries(a)[0].1, reading("14", Some(70.0)));

        core.set_tracking(a.into(), item("a1"), None).unwrap();
        assert_eq!((entries(a).len(), entries(b).len()), (0, 1), "removing is for one library only");
        core.unlink_tracker_series(a.into(), "a1".into(), b.into()).unwrap();
        core.set_tracking(a.into(), item("a1"), Some(reading("20", None))).unwrap();
        assert_eq!(entries(b)[0].1.chapter.as_deref(), Some("14"));
    }

    #[test]
    fn a_link_to_the_other_tracker_is_a_certain_match() {
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", OTHER, json!({ "seriesAddresses": ["https://site.example/comic/{id}"] })));
        let core = fixture.open();
        block_on(core.install_tracker("test".into(), None)).unwrap();
        let find_with_link = |page: &str| block_on(core.match_series("test", &["Another Name".into()], &[page.to_owned()])).unwrap();
        let certain = find_with_link("https://www.site.example/comic/z9");
        assert_eq!((certain.is_certain, certain.candidates[0].id.as_str()), (true, "z9"));
        assert!(!find_with_link("https://elsewhere.example/comic/z9").is_certain);
    }

    #[test]
    fn the_more_advanced_tracker_keeps_its_progress() {
        let core = Fixture::new().open();
        for tracker in ["one", "two"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let tracking = |status, chapter: &str, score| Tracking { status, chapter: Some(chapter.into()), score, ..Default::default() };
        let set = |tracker: &str, id: &str, tracking| core.set_tracking(tracker.into(), item(id), Some(tracking)).unwrap();
        let tracking_on_two = || core.tracking_of("two", "b").unwrap().unwrap();
        use TrackingStatus::*;
        set("one", "a", tracking(Reading, "5", None));
        set("two", "b", tracking(Completed, "12", None));
        core.link_tracker_series("one".into(), item("a"), "two".into(), item("b")).unwrap();
        let chapter = |n: &str| crate::series::chapters::group_uploads(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": n }] })).unwrap()).remove(0);
        assert!(core.finish_chapter("one".into(), item("a"), chapter("6"), false).unwrap().is_saved);
        assert_eq!(tracking_on_two(), tracking(Completed, "12", None));
        set("one", "a", tracking(Reading, "6", Some(8.0)));
        assert_eq!(tracking_on_two(), tracking(Completed, "12", Some(8.0)), "a score has nothing to do with the place");
        set("one", "a", tracking(Reading, "3", Some(8.0)));
        assert_eq!(tracking_on_two(), tracking(Completed, "3", Some(8.0)), "going back by hand counts everywhere");
        core.store.save_edit("two", item("b"), Some(tracking(OnHold, "3", Some(8.0)))).unwrap();
        assert!(core.finish_chapter("one".into(), item("a"), chapter("4"), false).unwrap().is_saved);
        assert_eq!(tracking_on_two(), tracking(Reading, "4", Some(8.0)), "whoever reads on isn't holding it");
    }

    /// Signed in to "one" and "two", where the series `a` and `b` are linked, both at chapter 5 and without pending edits.
    fn open_linked() -> (std::sync::Arc<Vendetta>, impl Fn(&str, &str, Option<&str>), impl Fn(&str) -> Option<String>) {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let reading = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };
        for (tracker, id) in [("one", "a"), ("two", "b")] {
            install_tracker_with(&core, tracker, json!({ "statuses": ["reading", "completed"] }));
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
            core.set_tracking(tracker.into(), item(id), Some(reading("5"))).unwrap();
            settle(&core, tracker);
        }
        core.link_tracker_series("one".into(), item("a"), "two".into(), item("b")).unwrap();
        let (setter, reader) = (core.clone(), core.clone());
        let set = move |tracker: &str, id: &str, chapter: Option<&str>| {
            let tracking = chapter.map(reading);
            setter.change_tracking(tracker.into(), vec![crate::TrackingChange { item: item(id), tracking }]).unwrap();
        };
        let chapter_on = move |tracker: &str| reader.store.library(tracker).unwrap().into_iter().next().and_then(|e| e.tracking.chapter);
        (core, set, chapter_on)
    }
    /// As if all edits were sent.
    fn settle(core: &Vendetta, tracker: &str) {
        core.store.pending_edits(tracker).unwrap().iter().for_each(|edit| core.store.complete_edit(tracker, edit, edit.desired.as_ref()).unwrap());
    }

    #[test]
    fn a_series_removed_from_one_tracker_stays_removed_there() {
        let (core, set, chapter_on) = open_linked();
        set("one", "a", None);
        set("two", "b", Some("6"));
        assert_eq!((chapter_on("one"), chapter_on("two")), (None, Some("6".into())));
        assert_eq!(core.tracker_differences(None).unwrap(), [], "the user wants it this way");
        set("one", "a", Some("6"));
        set("two", "b", Some("7"));
        assert_eq!(chapter_on("one").as_deref(), Some("7"), "the user added it again");
        set("one", "a", None);
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        core.link_tracker_series("two".into(), item("b"), "one".into(), item("a")).unwrap();
        set("two", "b", Some("8"));
        assert_eq!(chapter_on("one").as_deref(), Some("8"), "the user linked it again");
        let removal = core.change_tracking("one".into(), vec![crate::TrackingChange { item: item("a"), tracking: None }]).unwrap().unwrap();
        core.undo(removal).unwrap();
        set("two", "b", Some("9"));
        assert_eq!(chapter_on("one").as_deref(), Some("9"), "removing it was undone");
    }

    #[test]
    fn a_series_removed_on_the_site_waits_for_the_users_decision() {
        let (core, set, chapter_on) = open_linked();
        settle(&core, "one");
        core.store.replace_library("one", &[]).unwrap();
        assert_eq!(core.removed_series("one".into()).unwrap().len(), 1, "it is linked, although nothing was read here");
        set("two", "b", Some("6"));
        assert_eq!(chapter_on("one"), None);
        core.resolve_removed_series("one".into(), vec!["a".into()], false).unwrap();
        set("two", "b", Some("7"));
        assert_eq!(chapter_on("one"), None, "the user doesn't want it there");
    }

    #[test]
    fn a_series_that_comes_back_has_the_progress_of_the_other_tracker() {
        let (core, set, chapter_on) = open_linked();
        let trackers_without = |tracker: &str, id: &str| core.trackers_without(tracker.into(), id.into()).unwrap().into_iter().map(|gone| (gone.tracker, gone.series)).collect::<Vec<_>>();
        assert_eq!(trackers_without("one", "a"), []);
        settle(&core, "one");
        core.store.replace_library("one", &[]).unwrap();
        set("two", "b", Some("8"));
        let gone = [("one".to_owned(), "a".to_owned())];
        assert_eq!((trackers_without("one", "a"), trackers_without("two", "b")), (gone.to_vec(), gone.to_vec()), "both pages say it");
        core.resolve_removed_series("one".into(), vec!["a".into()], true).unwrap();
        assert_eq!((chapter_on("one").as_deref(), chapter_on("two").as_deref()), (Some("8"), Some("8")));
        assert_eq!(trackers_without("two", "b"), []);
    }

    /// The second tracker stores all fields, and the first only some of them.
    #[test]
    fn details_are_copied_to_trackers_that_store_them() {
        let fixture = Fixture::new();
        let tracking_options = |fields: &[&str]| json!({ "tracking": { "statuses": ["reading", "rereading", "completed"], "keeps": fields } });
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", OTHER, tracking_options(&["startedAt", "rereads", "moods"])));
        let core = fixture.open();
        let (a, b) = ("test", "second");
        block_on(core.install_tracker(a.into(), None)).unwrap();
        let mut manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(core.trackers_dir.join(a).join("manifest.json")).unwrap()).unwrap();
        manifest["id"] = b.into();
        manifest["tracking"]["keeps"] = json!(["startedAt", "finishedAt", "rereads", "note", "private", "lists", "priority"]);
        std::fs::create_dir_all(core.trackers_dir.join(b)).unwrap();
        std::fs::write(core.trackers_dir.join(b).join("manifest.json"), manifest.to_string()).unwrap();
        core.store.save_tracker(b, "1.0.0", "", "", "").unwrap();
        for tracker in [a, b] {
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let tracking_on = |tracker: &str| core.store.library(tracker).unwrap().into_iter().next().map(|e| e.tracking).unwrap();
        let full_tracking = Tracking {
            started_at: Some("2026-03".into()), rereads: Some(2), note: Some("mine".into()), lists: vec!["Best".into()],
            priority: Some(crate::Priority::High), status: TrackingStatus::Rereading, ..Default::default()
        };
        core.set_tracking(b.into(), item("b1"), Some(full_tracking.clone())).unwrap();
        assert_eq!(tracking_on(b), full_tracking);
        core.link_tracker_series(b.into(), item("b1"), a.into(), item("a1")).unwrap();
        assert_eq!(tracking_on(a), Tracking { note: None, lists: vec![], priority: None, ..full_tracking.clone() });

        // Finishing a reread counts once on both trackers, and fields that the first one doesn't store stay unchanged on the second.
        core.set_tracking(a.into(), item("a1"), Some(Tracking { status: TrackingStatus::Completed, ..tracking_on(a) })).unwrap();
        assert_eq!((tracking_on(a).rereads, tracking_on(b).rereads), (Some(3), Some(3)));
        assert_eq!((tracking_on(b).note, tracking_on(b).lists, tracking_on(b).priority), (full_tracking.note.clone(), full_tracking.lists.clone(), full_tracking.priority));

        // A private series isn't added to a tracker that can't hide it.
        core.unlink_tracker_series(b.into(), "b1".into(), a.into()).unwrap();
        core.set_tracking(a.into(), item("a1"), None).unwrap();
        core.set_tracking(b.into(), item("b1"), Some(Tracking { is_private: true, ..full_tracking })).unwrap();
        core.link_tracker_series(b.into(), item("b1"), a.into(), item("a1")).unwrap();
        core.set_tracking(b.into(), item("b1"), Some(Tracking { chapter: Some("9".into()), ..tracking_on(b) })).unwrap();
        assert!(core.store.library(a).unwrap().is_empty());
    }

    #[test]
    fn new_series_are_linked_when_the_match_is_certain() {
        const PLUGIN: &str = r#"
const names = { a1: "The One", a2: "The Oner", a3: "Nothing", a4: "The One", a5: "The One", a6: "The Oner" };
export default {
  search: { query: (q) => ({ items: q.includes("Nothing") ? [] : [{ id: "b1", title: "The One" }], cursor: null }) },
  series: (id) => ({ info: { id, title: names[id] }, page: { sections: [] } }),
};"#;
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", PLUGIN, json!({ "tracking": { "statuses": ["reading"], "keeps": ["private"] } })));
        let core = fixture.open();
        let (a, b) = ("test", "second");
        block_on(core.install_tracker(a.into(), None)).unwrap();
        std::fs::create_dir_all(core.trackers_dir.join(b)).unwrap();
        for file in std::fs::read_dir(core.trackers_dir.join(a)).unwrap().map(|fixture| fixture.unwrap()) {
            let text = std::fs::read_to_string(file.path()).unwrap();
            std::fs::write(core.trackers_dir.join(b).join(file.file_name()), text.replace(r#""id":"test""#, r#""id":"second""#).replace(r#""id": "test""#, r#""id": "second""#).replace(r#"["private"]"#, "[]")).unwrap();
        }
        core.store.save_tracker(b, "1.0.0", "", "", "").unwrap();
        for tracker in [a, b] {
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let set_tracking = |id: &str, tracking: Tracking| core.set_tracking(a.into(), SeriesItem { id: id.into(), title: id.into(), ..Default::default() }, Some(tracking)).unwrap();
        let link_new = || block_on(core.link_new_series(a.into())).unwrap();
        let entries_on_b = || core.store.library(b).unwrap().into_iter().map(|e| (e.item.id, e.tracking.chapter)).collect::<Vec<_>>();
        let needs_choice = |id: &str| core.other_trackers(a.into(), id.into()).unwrap()[0].needs_choice;
        let reading = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };

        set_tracking("a1", reading("7"));
        assert!(!link_new(), "nobody wants that by default");
        core.change_setting("linksNew".into(), crate::FormValue::Toggle { is_on: true }, Some(b.into())).unwrap();
        // The series was read long ago.
        let entry = core.store.library(a).unwrap().remove(0);
        core.store.restore_entry(a, &LibraryEntry { updated_at: Some("2020-01-01T00:00:00Z".into()), ..entry }).unwrap();
        assert!(!link_new() && entries_on_b().is_empty());

        set_tracking("a1", reading("8"));
        // Only one library is linked at a time. The other call waits for the lock.
        let lock = core.linking.try_lock().unwrap();
        let mut waiting_call = Box::pin(core.link_new_series(a.into()));
        assert!(futures_util::FutureExt::now_or_never(&mut waiting_call).is_none());
        drop(lock);
        set_tracking("a2", reading("1"));
        set_tracking("a3", reading("1"));
        set_tracking("a5", Tracking { is_private: true, ..reading("1") });
        // A series that is private on a third tracker.
        set_tracking("a6", reading("1"));
        let private_item = SeriesItem { id: "c6".into(), title: "c6".into(), ..Default::default() };
        core.store.save_tracker("third", "1.0.0", "", "", "").unwrap();
        core.store.link_series((a, &SeriesItem { id: "a6".into(), ..private_item.clone() }), ("third", &private_item)).unwrap();
        core.store.save_edit("third", private_item, Some(Tracking { is_private: true, ..reading("1") })).unwrap();
        assert!(block_on(waiting_call).unwrap());
        assert_eq!(entries_on_b(), [("b1".to_owned(), Some("8".to_owned()))]);
        assert_eq!((needs_choice("a1"), needs_choice("a2"), needs_choice("a3"), needs_choice("a5"), needs_choice("a6")), (false, true, false, false, false));

        // Another series with the same title, whose match is already linked.
        set_tracking("a4", reading("1"));
        assert!(!link_new());
        assert!(needs_choice("a4") && core.store.linked_series(a, "a1").unwrap().len() == 1);
        // Saving the options of a page that was open before must not remove the open question.
        core.set_series_options(a.into(), "a4".into(), crate::SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
        assert!(needs_choice("a4"));
        core.dismiss_tracker_match(a.into(), "a4".into(), b.into()).unwrap();
        assert!(!link_new() && !needs_choice("a4"));
        // A series that the user unlinked isn't linked again.
        core.unlink_tracker_series(a.into(), "a1".into(), b.into()).unwrap();
        assert!(!link_new() && core.store.linked_series(a, "a1").unwrap().is_empty());
    }

    /// The series was read from a source first and only linked to a tracker later.
    #[test]
    fn linking_shares_sources_and_progress() {
        let core = Fixture::new().open();
        core.store.save_tracker("other", "1.0.0", "", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let chapter = |n: &str| crate::series::chapters::group_uploads(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": n }] })).unwrap()).remove(0);
        let chapter_on = |tracker: &str| core.store.library(tracker).unwrap().into_iter().next().and_then(|e| e.tracking.chapter);
        let source_series = "d:7:/m/1";
        let link = crate::SourceLink { backend: crate::SourceBackend::Device, source: "9".into(), source_name: "Nine".into(), manga: "n".into(), title: "The One".into(), cover: None, detail: None };
        core.store.add_source_link("other", "o1", &link).unwrap();

        core.set_tracking(BUILT_IN.into(), item(source_series), Some(chapter("3").progress(None))).unwrap();
        core.link_tracker_series(BUILT_IN.into(), item(source_series), "other".into(), item("o1")).unwrap();
        let sources = |tracker: &str, series: &str| core.source_links(tracker.into(), series.into()).unwrap().into_iter().map(|l| l.source).collect::<Vec<_>>();
        assert_eq!((sources("other", "o1"), sources(BUILT_IN, source_series)), (vec!["7".to_owned(), "9".into()], vec!["7".to_owned(), "9".into()]), "first where it was read until now");
        assert_eq!(chapter_on("other"), None, "nobody is signed in there");

        core.store.save_account("other", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        assert!(core.finish_chapter(BUILT_IN.into(), item(source_series), chapter("4"), false).unwrap().is_saved);
        assert_eq!((chapter_on(BUILT_IN).as_deref(), chapter_on("other").as_deref()), (Some("4"), Some("4")));
        assert!(!core.finish_chapter("other".into(), item("o1"), chapter("2"), false).unwrap().is_saved, "read long ago");
        // A tracker that shouldn't be updated keeps its progress.
        core.change_setting("updatesTracker".into(), crate::FormValue::Toggle { is_on: false }, Some("other".into())).unwrap();
        assert!(!core.finish_chapter("other".into(), item("o1"), chapter("6"), false).unwrap().is_saved);
        assert!(core.finish_chapter(BUILT_IN.into(), item(source_series), chapter("6"), false).unwrap().is_saved);
        assert_eq!((chapter_on(BUILT_IN).as_deref(), chapter_on("other").as_deref()), (Some("6"), Some("4")));
        // Reading a new series adds it to the library only if the setting allows it.
        assert!(!core.finish_chapter(BUILT_IN.into(), item("d:7:/m/2"), chapter("1"), false).unwrap().is_saved);
        core.change_setting("addsWhenReading".into(), crate::FormValue::Text { text: "always".into() }, Some(BUILT_IN.into())).unwrap();
        assert!(core.finish_chapter(BUILT_IN.into(), item("d:7:/m/2"), chapter("1"), false).unwrap().is_saved);
    }

    #[test]
    fn progress_never_goes_down_where_numbers_restart_in_a_later_volume() {
        let item = || SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        let at = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };
        let expected = |plain: &str, volume: &str, chapter: &str| (plain.to_owned(), (volume.to_owned(), chapter.to_owned()));
        // From whichever tracker the user reads.
        for tracker in ["plain", "volumes"] {
            let core = Fixture::new().open();
            for (id, volumes) in [("plain", false), ("volumes", true)] {
                crate::trackers::differences::tests::install_tracker_with(&core, id, json!({ "statuses": ["reading"], "volumes": volumes }));
                core.store.save_tracker(id, "1.0.0", "", "", "").unwrap();
                core.store.save_account(id, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
                core.store.save_edit(id, item(), Some(at("10"))).unwrap();
                // As if it was sent.
                let edit = core.store.pending_edits(id).unwrap().remove(0);
                core.store.complete_edit(id, &edit, edit.desired.as_ref()).unwrap();
            }
            core.store.link_series(("plain", &item()), ("volumes", &item())).unwrap();
            let position = |id: &str| core.tracking_of(id, "a").unwrap().map(|t| (t.volume.unwrap_or_default(), t.chapter.unwrap_or_default())).unwrap();
            let read = |volume: &str, number: &str| {
                let chapter = crate::Chapter { id: "x".into(), volume: Some(volume.into()), number: Some(number.into()), ..Default::default() };
                core.finish_chapter(tracker.into(), item(), chapter, false).unwrap();
                (position("plain").1, position("volumes"))
            };
            assert_eq!(read("2", "1"), expected("10", "2", "1"), "{tracker}");
            assert_eq!(read("2", "2"), expected("10", "2", "2"));
            assert_eq!(core.store.pending_edits("plain").unwrap(), [], "nothing to send");
            assert_eq!(core.tracker_differences(None).unwrap(), []);
            assert_eq!(read("2", "1"), expected("10", "2", "2"), "read again");
            assert_eq!(read("2", "11"), expected("11", "2", "11"));
            assert_eq!(read("3", "1"), expected("11", "3", "1"));
            assert_eq!(core.store.pending_edits("plain").unwrap()[0].desired, Some(at("11")));
            core.set_tracking("plain".into(), item(), Some(at("3"))).unwrap();
            assert_eq!(position("plain").1, "3", "set by hand");
        }
    }

    #[test]
    fn linked_groups_have_one_series_of_each_tracker() {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let linked_series = |t: &str, s: &str| core.store.linked_series(t, s).unwrap().into_iter().map(|w| w.item.id).collect::<Vec<_>>();
        core.store.link_series(("a", &item("a1")), ("b", &item("b1"))).unwrap();
        core.store.link_series(("c", &item("c1")), ("b", &item("b1"))).unwrap();
        assert_eq!(linked_series("a", "a1"), ["b1", "c1"]);
        core.store.link_series(("a", &item("a1")), ("b", &item("b2"))).unwrap();
        assert_eq!((linked_series("a", "a1"), linked_series("b", "b1").len()), (vec!["b2".to_owned(), "c1".into()], 0));
        core.store.unlink_series("a", "a1", "b").unwrap();
        assert_eq!(linked_series("a", "a1"), ["c1"]);
        core.store.unlink_series("a", "a1", "c").unwrap();
        assert!(linked_series("c", "c1").is_empty());
    }

    #[test]
    fn linking_keeps_the_score_of_the_other_tracker() {
        let fixture = Fixture::new();
        let score = json!({ "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0, "max": 100, "step": 10 } } });
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", OTHER, score));
        let (core, other, tracker) = (fixture.open(), "test", "second");
        block_on(core.install_tracker(other.into(), None)).unwrap();
        core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let reading = |chapter: &str, score| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), score, ..Default::default() };

        // `other` uses a 0..100 scale and already has score 50.
        core.set_tracking(other.into(), item("t1"), Some(reading("5", Some(50.0)))).unwrap();
        core.set_tracking(tracker.into(), item("s1"), Some(reading("5", None))).unwrap();
        core.link_tracker_series(tracker.into(), item("s1"), other.into(), item("t1")).unwrap();
        let entry = core.store.library(other).unwrap().into_iter().find(|e| e.item.id == "t1").unwrap();
        assert_eq!(entry.tracking.score, Some(50.0), "existing 0..100 score on target tracker was rescaled again");
    }

    #[test]
    fn changes_are_applied_to_the_built_in_tracker() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.store.save_tracker("other", "1.0.0", "", "", "").unwrap();
        let account = Account { id: "me".into(), name: "Me".into(), avatar: None };
        core.store.save_account("other", &account).unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let reading = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };

        core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), Some(reading("3"))).unwrap();
        core.set_tracking("other".into(), item("o1"), Some(reading("3"))).unwrap();
        core.link_tracker_series(BUILT_IN.into(), item("d:7:/m/1"), "other".into(), item("o1")).unwrap();

        // Editing on the external tracker should propagate back to the built-in tracker.
        core.set_tracking("other".into(), item("o1"), Some(reading("8"))).unwrap();
        let entry = core.store.library(BUILT_IN).unwrap().into_iter().find(|e| e.item.id == "d:7:/m/1").unwrap();
        assert_eq!(entry.tracking.chapter.as_deref(), Some("8"), "edit on twin tracker did not propagate to app.sources");
        assert!(!entry.is_pending, "app.sources edits should be settled locally");
    }

    #[test]
    fn unlinked_series_stay_apart_after_linking_another() {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let linked_series = |t: &str, s: &str| core.store.linked_series(t, s).unwrap().into_iter().map(|w| w.item.id).collect::<Vec<_>>();

        core.store.link_series(("a", &item("a1")), ("b", &item("b1"))).unwrap();
        core.store.link_series(("a", &item("a1")), ("c", &item("c1"))).unwrap();
        // `a1` leaves the {a1, b1, c1} cluster, leaving {b1, c1} in cluster "a a1".
        core.store.unlink_series("b", "b1", "a").unwrap();
        assert!(linked_series("a", "a1").is_empty());

        // Later linking `a1` to `d1` must not re-attach `a1` to {b1, c1}.
        core.store.link_series(("a", &item("a1")), ("d", &item("d1"))).unwrap();
        assert_eq!(linked_series("a", "a1"), ["d1"], "reused cluster name silently re-merged unlinked twins");
    }
}
