//! One series on several trackers. The reader says which ones belong together, and from then on a change to one goes to all.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::backup::import::{ImportMatch, links, merged};
use crate::t;
use crate::{CoreError, Result, SeriesItem, SourceLink, Tracking, Vendetta};

/// One of a group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Twin {
    /// The same for all that belong together.
    pub cluster: String,
    pub tracker: String,
    pub item: SeriesItem,
}

/// Another tracker that a series could be on too.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OtherTracker {
    pub id: String,
    pub name: String,
    pub icon_path: Option<String>,
    /// What it is there, once the reader picked it.
    pub item: Option<SeriesItem>,
    /// Such as "Reading · Chapter 54".
    pub detail: Option<String>,
}

#[uniffi::export]
impl Vendetta {
    /// The ones that the reader is signed in to, besides the series' own. A series from a source can also be linked to the others.
    pub fn other_trackers(&self, tracker: String, series: String) -> Result<Vec<OtherTracker>> {
        let (own, series) = self.real(tracker, series);
        let twins: HashMap<_, _> = self.store.twins(&own, &series)?.into_iter().map(|t| (t.tracker, t.item)).collect();
        let mut all = vec![];
        for t in self.trackers()?.into_iter().filter(|t| !t.is_built_in && t.id != own && (own == BUILT_IN || t.account.is_some())) {
            let item = twins.get(&t.id).cloned();
            let detail = match &item {
                Some(item) => self.store.library(&t.id)?.into_iter().find(|e| e.item.id == item.id).map(|e| {
                    let chapter = e.tracking.chapter.map(t::chapters::chapter);
                    [Some(e.tracking.status.label().to_owned()), chapter].into_iter().flatten().collect::<Vec<_>>().join(" · ")
                }),
                None => None,
            };
            all.push(OtherTracker { id: t.id, name: t.name, icon_path: t.icon_path, item, detail });
        }
        Ok(all)
    }

    /// Looks for the series on another tracker, by its names and by the pages that both link to.
    pub async fn match_on_tracker(&self, tracker: String, series: String, other: String) -> Result<ImportMatch> {
        let (own, series) = self.real(tracker, series);
        let page = match self.cached_series(own.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => self.series(own, series).await?,
        };
        let titles: Vec<_> = [&page.info.title].into_iter().chain(&page.info.alt_titles).cloned().collect();
        let pages: Vec<_> = links(&page).into_iter().map(str::to_owned).collect();
        self.find_series(&other, &titles, &pages).await
    }

    /// Tracks the series there too, with the same sources to read it from. What is further stays. Call `sync` for the series' own tracker afterwards.
    pub fn track_together(&self, tracker: String, item: SeriesItem, other: String, twin: SeriesItem) -> Result<()> {
        let (own, item) = self.real_item(tracker, item);
        if own == other {
            return Err(CoreError::internal("a series can't be tracked together with itself"));
        }
        let (item, twin) = (self.undressed(&own, item)?, self.undressed(&other, twin)?);
        self.store.join_twins((&own, &item), (&other, &twin))?;
        self.share_links((&own, &item.id), (&other, &twin.id))?;
        let Some(here) = self.tracking_of(&own, &item.id)? else { return Ok(()) };
        // It goes along with the account, once there is one.
        if other != BUILT_IN && self.store.account(&other)?.is_none() {
            return Ok(());
        }
        let there = self.tracking_of(&other, &twin.id)?;
        let known = there.clone().map(|t| self.on_ten(&other, t)).transpose()?;
        let mut wanted = self.translated(&other, merged(known.as_ref(), self.on_ten(&own, here)?))?;
        wanted.score = there.as_ref().and_then(|t| t.score).or(wanted.score);
        if there.as_ref() == Some(&wanted) { Ok(()) } else { self.store.edit(&other, twin, Some(wanted)) }
    }
    /// It stays in that tracker's library as it is.
    pub fn stop_tracking_together(&self, tracker: String, series: String, other: String) -> Result<()> {
        let (own, series) = self.real(tracker, series);
        self.store.leave_twins(&own, &series, &other)
    }
}

impl Vendetta {
    pub(crate) fn tracking_of(&self, tracker: &str, series: &str) -> Result<Option<Tracking>> {
        Ok(self.store.library(tracker)?.into_iter().find(|e| e.item.id == series).map(|e| e.tracking))
    }
    /// What each can be read from. The ones that a side already had stay its first.
    fn share_links(&self, a: (&str, &str), b: (&str, &str)) -> Result<()> {
        let links = |(tracker, series): (&str, &str)| self.source_links(tracker.to_owned(), series.to_owned());
        let (of_a, of_b) = (links(a)?, links(b)?);
        for ((tracker, series), here, there) in [(a, &of_a, &of_b), (b, &of_b, &of_a)] {
            let is_here = |link: &SourceLink| here.iter().any(|l| (l.place, &l.source, &l.manga) == (link.place, &link.source, &link.manga));
            if there.iter().all(is_here) {
                continue;
            }
            // The last one linked is the first in the list.
            for link in here.iter().chain(there.iter().filter(|l| !is_here(l))).rev() {
                self.link_source(tracker.to_owned(), series.to_owned(), link.clone())?;
            }
        }
        Ok(())
    }
    /// Scores go from 0 to 10 on their way to another tracker.
    fn on_ten(&self, tracker: &str, tracking: Tracking) -> Result<Tracking> {
        let most = if tracker == BUILT_IN { None } else { self.manifest(tracker).ok().and_then(|m| m.tracking?.score).map(|s| s.max) };
        Ok(Tracking { score: tracking.score.map(|s| s * 10.0 / most.unwrap_or(10.0)), ..tracking })
    }

    /// Passes a change on. What was taken out of one library stays in the others.
    pub(crate) fn tell_twins(&self, tracker: &str, series: &str, tracking: &Tracking, passes_on: impl Fn(&str) -> bool) -> Result<()> {
        let twins: Vec<_> = self.store.twins(tracker, series)?.into_iter().filter(|t| passes_on(&t.tracker)).collect();
        if twins.is_empty() {
            return Ok(());
        }
        let tracking = self.on_ten(tracker, tracking.clone())?;
        for twin in twins {
            let is_here = twin.tracker == BUILT_IN;
            if !is_here && self.store.account(&twin.tracker)?.is_none() {
                continue;
            }
            let there = self.tracking_of(&twin.tracker, &twin.item.id)?;
            let mut wanted = self.translated(&twin.tracker, tracking.clone())?;
            if let Some(there) = &there {
                // Not every tracker has scores or volumes, which says nothing about the ones there.
                wanted.score = wanted.score.or(there.score);
                if wanted.chapter == there.chapter {
                    wanted.volume = wanted.volume.or(there.volume.clone());
                }
            }
            if there.as_ref() == Some(&wanted) {
                continue;
            }
            if is_here {
                self.set_own_tracking(twin.item, Some(wanted))?;
            } else {
                self.store.edit(&twin.tracker, twin.item, Some(wanted))?;
            }
        }
        Ok(())
    }

    /// Sends what changed on other trackers along with this one. Their problems show when they are looked at.
    pub(crate) async fn sync_twins(&self, tracker: &str) -> Result<()> {
        for other in self.store.twin_trackers_waiting(tracker)? {
            if self.store.account(&other)?.is_some()
                && let Err(e) = self.sync_one(&other, false).await
            {
                self.platform.log(format!("{other} has to wait: {e}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fixture, package_with, publish};
    use crate::{Account, TrackingStatus};
    use futures::executor::block_on;
    use serde_json::json;

    const OTHER: &str = r#"
export default {
  search: { query: () => ({ items: [{ id: "x", title: "Else" }, { id: "b1", title: "The One" }], cursor: null }) },
  series: (id) => ({ info: { id, title: "The One" }, page: { sections: [] } }),
};"#;

    #[test]
    fn a_change_goes_to_all_trackers_that_have_it() {
        let f = Fixture::new();
        let score = json!({ "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0, "max": 100, "step": 10 } } });
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", OTHER, score));
        let (core, a, b) = (f.open(), "test", "second");
        block_on(core.install_tracker(a.into(), None)).unwrap();
        core.store.save_tracker(b, "1.0.0", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let account = Account { id: "me".into(), name: "Me".into(), avatar: None };
        core.store.save_account(b, &account).unwrap();
        let at = |chapter: &str, score| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score };
        let tracked = |tracker: &str| core.store.library(tracker).unwrap().into_iter().map(|e| (e.item.id, e.tracking)).collect::<Vec<_>>();

        let found = block_on(core.match_on_tracker(a.into(), "a1".into(), a.into())).unwrap();
        assert!(found.is_certain && found.candidates[0].id == "b1");

        // The second is on a scale to 10, the first to 100.
        core.set_tracking(b.into(), item("b1"), Some(at("9", None))).unwrap();
        core.set_tracking(a.into(), item("a1"), Some(at("5", Some(80.0)))).unwrap();
        core.track_together(a.into(), item("a1"), b.into(), item("b1")).unwrap();
        assert_eq!(tracked(b), [("b1".to_owned(), at("9", Some(8.0)))], "the one that is further stays");
        core.set_tracking(a.into(), item("a1"), Some(at("12", Some(80.0)))).unwrap();
        assert_eq!(tracked(b)[0].1, at("12", Some(8.0)));

        // Both ways, but only with an account.
        core.set_tracking(b.into(), item("b1"), Some(at("13", Some(9.0)))).unwrap();
        assert_eq!(tracked(a)[0].1, at("12", Some(80.0)));
        core.store.save_account(a, &account).unwrap();
        core.set_tracking(b.into(), item("b1"), Some(at("14", Some(9.0)))).unwrap();
        assert_eq!(tracked(a)[0].1, at("14", Some(90.0)));

        core.set_tracking(a.into(), item("a1"), None).unwrap();
        assert_eq!((tracked(a).len(), tracked(b).len()), (0, 1), "removing is for one library only");
        core.stop_tracking_together(a.into(), "a1".into(), b.into()).unwrap();
        core.set_tracking(a.into(), item("a1"), Some(at("20", None))).unwrap();
        assert_eq!(tracked(b)[0].1.chapter.as_deref(), Some("14"));
    }

    /// Something was read from a source first, and only later linked to a tracker.
    #[test]
    fn a_series_of_a_source_takes_its_source_and_progress_along() {
        let core = Fixture::new().open();
        core.store.save_tracker("other", "1.0.0", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let chapter = |n: &str| crate::series::chapters::group(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": n }] })).unwrap()).remove(0);
        let at = |tracker: &str| core.store.library(tracker).unwrap().into_iter().next().and_then(|e| e.tracking.chapter);
        let own = "d:7:/m/1";
        let known = SourceLink { place: crate::SourcePlace::Device, source: "9".into(), source_name: "Nine".into(), manga: "n".into(), title: "The One".into(), cover: None, detail: None };
        core.store.link("other", "o1", &known).unwrap();

        core.set_tracking(BUILT_IN.into(), item(own), Some(chapter("3").progress(None))).unwrap();
        core.track_together(BUILT_IN.into(), item(own), "other".into(), item("o1")).unwrap();
        let sources = |tracker: &str, series: &str| core.source_links(tracker.into(), series.into()).unwrap().into_iter().map(|l| l.source).collect::<Vec<_>>();
        assert_eq!((sources("other", "o1"), sources(BUILT_IN, own)), (vec!["9".to_owned(), "7".into()], vec!["7".to_owned(), "9".into()]), "each keeps its first");
        assert_eq!(at("other"), None, "nobody is signed in there");

        core.store.save_account("other", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        assert!(core.finish_chapter(BUILT_IN.into(), item(own), chapter("4")).unwrap());
        assert_eq!((at(BUILT_IN).as_deref(), at("other").as_deref()), (Some("4"), Some("4")));
        assert!(!core.finish_chapter("other".into(), item("o1"), chapter("2")).unwrap(), "read long ago");
        // A tracker that isn't to be updated stays out of it.
        core.change_setting("updatesTracker".into(), crate::FormValue::On { on: false }, Some("other".into())).unwrap();
        assert!(!core.finish_chapter("other".into(), item("o1"), chapter("6")).unwrap());
        assert!(core.finish_chapter(BUILT_IN.into(), item(own), chapter("6")).unwrap());
        assert_eq!((at(BUILT_IN).as_deref(), at("other").as_deref()), (Some("6"), Some("4")));
        // Reading something new adds it only when that is wanted.
        assert!(!core.finish_chapter(BUILT_IN.into(), item("d:7:/m/2"), chapter("1")).unwrap());
        core.change_setting("addsWhenReading".into(), crate::FormValue::On { on: true }, Some(BUILT_IN.into())).unwrap();
        assert!(core.finish_chapter(BUILT_IN.into(), item("d:7:/m/2"), chapter("1")).unwrap());
    }

    #[test]
    fn groups_grow_and_have_one_of_each_tracker() {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let twins = |t: &str, s: &str| core.store.twins(t, s).unwrap().into_iter().map(|w| w.item.id).collect::<Vec<_>>();
        core.store.join_twins(("a", &item("a1")), ("b", &item("b1"))).unwrap();
        core.store.join_twins(("c", &item("c1")), ("b", &item("b1"))).unwrap();
        assert_eq!(twins("a", "a1"), ["b1", "c1"]);
        core.store.join_twins(("a", &item("a1")), ("b", &item("b2"))).unwrap();
        assert_eq!((twins("a", "a1"), twins("b", "b1").len()), (vec!["b2".to_owned(), "c1".into()], 0));
        core.store.leave_twins("a", "a1", "b").unwrap();
        assert_eq!(twins("a", "a1"), ["c1"]);
        core.store.leave_twins("a", "a1", "c").unwrap();
        assert!(twins("c", "c1").is_empty());
    }

    #[test]
    fn review2_track_together_rescales_existing_target_score() {
        let f = Fixture::new();
        let score = json!({ "tracking": { "statuses": ["reading", "completed"], "score": { "min": 0, "max": 100, "step": 10 } } });
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", OTHER, score));
        let (core, other, own) = (f.open(), "test", "second");
        block_on(core.install_tracker(other.into(), None)).unwrap();
        core.store.save_tracker(own, "1.0.0", "", "").unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let at = |chapter: &str, score| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score };

        // `other` uses a 0..100 scale and already has score 50.
        core.set_tracking(other.into(), item("t1"), Some(at("5", Some(50.0)))).unwrap();
        core.set_tracking(own.into(), item("s1"), Some(at("5", None))).unwrap();
        core.track_together(own.into(), item("s1"), other.into(), item("t1")).unwrap();
        let kept = core.store.library(other).unwrap().into_iter().find(|e| e.item.id == "t1").unwrap();
        assert_eq!(kept.tracking.score, Some(50.0), "existing 0..100 score on target tracker was rescaled again");
    }

    #[test]
    fn review2_tell_twins_skips_built_in_tracker() {
        let f = Fixture::new();
        let core = f.open();
        core.store.save_tracker("other", "1.0.0", "", "").unwrap();
        let account = Account { id: "me".into(), name: "Me".into(), avatar: None };
        core.store.save_account("other", &account).unwrap();
        let item = |id: &str| SeriesItem { id: id.into(), title: "The One".into(), ..Default::default() };
        let at = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: None, score: None };

        core.set_tracking(BUILT_IN.into(), item("d:7:/m/1"), Some(at("3"))).unwrap();
        core.set_tracking("other".into(), item("o1"), Some(at("3"))).unwrap();
        core.track_together(BUILT_IN.into(), item("d:7:/m/1"), "other".into(), item("o1")).unwrap();

        // Editing on the external tracker should propagate back to the built-in tracker.
        core.set_tracking("other".into(), item("o1"), Some(at("8"))).unwrap();
        let own = core.store.library(BUILT_IN).unwrap().into_iter().find(|e| e.item.id == "d:7:/m/1").unwrap();
        assert_eq!(own.tracking.chapter.as_deref(), Some("8"), "edit on twin tracker did not propagate to app.sources");
        assert!(!own.pending, "app.sources edits should be settled locally");
    }

    #[test]
    fn review2_join_twins_collides_with_old_cluster_name() {
        let core = Fixture::new().open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let twins = |t: &str, s: &str| core.store.twins(t, s).unwrap().into_iter().map(|w| w.item.id).collect::<Vec<_>>();

        core.store.join_twins(("a", &item("a1")), ("b", &item("b1"))).unwrap();
        core.store.join_twins(("a", &item("a1")), ("c", &item("c1"))).unwrap();
        // `a1` leaves the {a1, b1, c1} cluster, leaving {b1, c1} in cluster "a a1".
        core.store.leave_twins("b", "b1", "a").unwrap();
        assert!(twins("a", "a1").is_empty());

        // Later linking `a1` to `d1` must not re-attach `a1` to {b1, c1}.
        core.store.join_twins(("a", &item("a1")), ("d", &item("d1"))).unwrap();
        assert_eq!(twins("a", "a1"), ["d1"], "reused cluster name silently re-merged unlinked twins");
    }
}
