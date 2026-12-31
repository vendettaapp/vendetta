//! Reads a series that is linked on two trackers at random, here and on another device, while the connection comes and goes. Nothing that was
//! read may be lost, whatever the order.

use std::collections::HashMap;

use crate::library::text_search::parse_number;
use crate::trackers::differences::tests::install_tracker_with;
use super::changes::Random;
use super::*;

const SERIES: [(&str, &str); 2] = [("one", "a"), ("two", "b")];

/// The two trackers have other scores and statuses. Their sites are only maps here.
struct World {
    core: Arc<Vendetta>,
    sites: HashMap<&'static str, Tracking>,
    random: Random,
    log: Vec<String>,
    /// Whether the user reads on while something is sent.
    is_reading: bool,
}

fn item(id: &str) -> SeriesItem {
    SeriesItem { id: id.into(), title: "The One".into(), chapter: Some("90".into()), ..Default::default() }
}
fn chapter(number: f64) -> Chapter {
    Chapter { id: format!("c{number}"), number: Some(number.to_string()), name: format!("Chapter {number}"), ..Default::default() }
}
fn progress(tracking: &Tracking) -> f64 {
    parse_number(tracking.chapter.as_deref()).unwrap_or(0.0)
}

impl World {
    fn new(seed: u64) -> Self {
        let core = Fixture::new().open();
        install_tracker_with(&core, "one", json!({ "statuses": ["reading", "rereading", "completed", "onHold", "planned"], "score": { "min": 0.5, "max": 10, "step": 0.5 }, "volumes": true, "keeps": ["startedAt", "finishedAt", "rereads"] }));
        install_tracker_with(&core, "two", json!({ "statuses": ["reading", "completed", "onHold", "planned"], "score": { "min": 5, "max": 100, "step": 5 } }));
        for (tracker, _) in SERIES {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let mut world = Self { core, sites: HashMap::new(), random: Random::new(seed), log: vec![], is_reading: true };
        let start = Tracking { status: TrackingStatus::Reading, chapter: Some("3".into()), ..Default::default() };
        world.core.set_tracking("one".into(), item("a"), Some(start)).unwrap();
        world.core.link_tracker_series("one".into(), item("a"), "two".into(), item("b")).unwrap();
        SERIES.iter().for_each(|(tracker, _)| world.sync(tracker));
        world
    }
    fn here(&self, tracker: &str) -> Tracking {
        self.core.store.library(tracker).unwrap().remove(0).tracking
    }
    /// Sends what is waiting and fetches the library, as `send_and_fetch` does.
    fn sync(&mut self, tracker: &'static str) {
        for edit in self.core.store.pending_edits(tracker).unwrap() {
            let target = edit.merged_with(self.sites.get(tracker)).unwrap();
            // The user can read on while the edit is on its way.
            if self.is_reading && self.random.below(6) == 0 {
                self.read_here();
            }
            self.sites.insert(tracker, target.clone());
            self.core.store.complete_edit(tracker, &edit, Some(&target)).unwrap();
        }
        let id = SERIES.iter().find(|(t, _)| *t == tracker).unwrap().1;
        let entries: Vec<_> = self.sites.get(tracker).map(|site| serde_json::from_value(json!({ "item": item(id), "tracking": site })).unwrap()).into_iter().collect();
        self.core.store.replace_library(tracker, &entries).unwrap();
    }
    /// The next chapter, or one that was already read.
    fn read_here(&mut self) {
        let (tracker, id) = self.random.pick(&SERIES);
        let next = progress(&self.here(tracker)).floor() + self.random.pick(&[1.0, 1.0, 1.0, 1.5, 0.0, -2.0]);
        let next = next.max(1.0);
        self.log.push(format!("read {next} on {tracker}"));
        let is_new = next > progress(&self.here(tracker));
        self.core.finish_chapter(tracker.into(), item(id), chapter(next), false).unwrap();
        // What was read on the site of one tracker reaches the other one with the next new chapter.
        for (tracker, _) in SERIES.into_iter().filter(|(other, _)| is_new || *other == tracker) {
            assert!(progress(&self.here(tracker)) >= next, "{tracker} is behind what was read: {:#?}", self.log);
        }
    }
    fn step(&mut self) {
        let (tracker, id) = self.random.pick(&SERIES);
        match self.random.below(10) {
            0..=3 => self.read_here(),
            4 | 5 => {
                self.log.push(format!("sync {tracker}"));
                self.sync(tracker);
            }
            6 => {
                let site = self.sites.get_mut(tracker).unwrap();
                site.chapter = Some((progress(site).floor() + 2.0).to_string());
                self.log.push(format!("read {:?} on the site of {tracker}", site.chapter));
            }
            7 => {
                let score = self.random.below(19) as f64 / 2.0 + 0.5;
                let score = if tracker == "one" { score } else { score * 10.0 };
                self.log.push(format!("score {score} on {tracker}"));
                let before = self.here(tracker);
                self.core.set_tracking(tracker.into(), item(id), Some(Tracking { score: Some(score), ..before })).unwrap();
                let scores = SERIES.map(|(t, _)| self.here(t).score.unwrap());
                assert_eq!(scores[0] * 10.0, scores[1], "{:#?}", self.log);
            }
            8 => {
                let status = self.random.pick(&[TrackingStatus::OnHold, TrackingStatus::Completed, TrackingStatus::Reading]);
                self.log.push(format!("{status:?} on {tracker}"));
                self.core.set_tracking(tracker.into(), item(id), Some(Tracking { status, ..self.here(tracker) })).unwrap();
                assert_eq!(SERIES.map(|(t, _)| self.here(t).status), [status; 2], "{:#?}", self.log);
            }
            _ => {
                self.log.push("compare the trackers".into());
                let ids = self.core.tracker_differences(None).unwrap().into_iter().map(|d| d.id).collect();
                self.core.resolve_tracker_differences(None, ids).unwrap();
                assert_eq!(self.core.tracker_differences(None).unwrap(), [], "{:#?}", self.log);
            }
        }
    }
}

#[test]
fn nothing_that_was_read_is_lost_on_linked_trackers() {
    for seed in 0..150 {
        let mut world = World::new(seed);
        for _ in 0..40 {
            let state = |world: &World| SERIES.map(|(t, _)| (progress(&world.here(t)), progress(&world.sites[t])));
            let before = state(&world);
            world.step();
            for ((before, after), (tracker, _)) in before.iter().zip(state(&world)).zip(SERIES) {
                assert!(after.0 >= before.0 && after.1 >= before.1, "{tracker} went from {before:?} to {after:?} with seed {seed}: {:#?}", world.log);
            }
        }
        world.is_reading = false;
        for _ in 0..2 {
            SERIES.iter().for_each(|(tracker, _)| world.sync(tracker));
        }
        for (tracker, _) in SERIES {
            assert_eq!(world.here(tracker), world.sites[tracker], "seed {seed}: {:#?}", world.log);
        }
    }
}
