//! Suggests a random series to read next, weighted by how long it wasn't read.

use std::collections::HashSet;

use crate::dates::parse_timestamp;
use crate::model::SeriesItem;
use crate::store::now;
use crate::t;
use crate::{LibraryEntry, Result, TrackingStatus, Vendetta};

/// A suggested series and the reason for it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Suggestion {
    pub item: SeriesItem,
    pub reason: String,
}

const MONTH_SECONDS: i64 = 30 * 24 * 3600;

/// The weight of a series and the reason to show. `None` if the series has nothing to read.
fn weight_and_reason(entry: &LibraryEntry, now: i64) -> Option<(f64, String)> {
    use TrackingStatus::*;
    let months = |date: &Option<String>| date.as_deref().and_then(parse_timestamp).map_or(0, |at| ((now - at) / MONTH_SECONDS).max(0) as u64);
    if entry.unread_count == Some(0) {
        return None;
    }
    match entry.tracking.status {
        Completed | Dropped => None,
        Planned => Some(match months(&entry.added_at) {
            0 => (1.0, t::suggesting::PLANNED.get().to_owned()),
            n => (1.0 + n.min(12) as f64 / 4.0, t::suggesting::planned_for(n)),
        }),
        Reading | Rereading | OnHold => Some(match (months(&entry.read_at), entry.unread_count) {
            (0, Some(unread)) => (1.0 + f64::from(unread.min(20)) / 10.0, t::suggesting::unread(u64::from(unread))),
            (0, None) => (1.0, t::suggesting::STARTED.get().to_owned()),
            (n, _) => (1.0 + n.min(12) as f64 / 4.0, t::suggesting::not_read_for(n)),
        }),
    }
}

#[uniffi::export]
impl Vendetta {
    /// Suggests one of the `shown` series. `seen` has the previous suggestions in their order, and `chance` is a random number from 0 to 1.
    /// If none of them has something to read, all have the same weight.
    pub fn suggest_series(&self, tracker: String, shown: Vec<String>, seen: Vec<String>, chance: f64) -> Result<Option<Suggestion>> {
        let shown: HashSet<_> = shown.into_iter().collect();
        let mut entries: Vec<_> = self.library(tracker)?.into_iter().filter(|e| shown.contains(&e.item.id)).collect();
        // Every series is suggested once before one repeats, and never twice in a row.
        let mut seen_in_round = HashSet::new();
        for id in seen.iter().filter(|id| entries.iter().any(|e| e.item.id == **id)) {
            seen_in_round.insert(id);
            if seen_in_round.len() == entries.len() {
                seen_in_round.clear();
            }
        }
        entries.retain(|e| !seen_in_round.contains(&e.item.id) && Some(&e.item.id) != seen.last());
        let now = now();
        let mut weighted: Vec<_> = entries.iter().filter_map(|e| weight_and_reason(e, now).map(|(weight, reason)| (e, weight, reason))).collect();
        if weighted.is_empty() {
            weighted = entries.iter().map(|e| (e, 1.0, e.tracking.status.label())).collect();
        }
        let mut remaining = chance.clamp(0.0, 1.0) * weighted.iter().map(|(_, weight, _)| weight).sum::<f64>();
        let last_index = weighted.len().saturating_sub(1);
        Ok(weighted.into_iter().enumerate().find_map(|(i, (entry, weight, reason))| {
            remaining -= weight;
            (remaining <= 0.0 || i == last_index).then(|| Suggestion { item: entry.item.clone(), reason })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::format_iso;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn suggestions_prefer_long_unread_series() {
        let now = 2_000 * 24 * 3600;
        let weigh = |status: &str, dates: serde_json::Value| {
            let mut entry: LibraryEntry = serde_json::from_value(json!({ "item": { "id": "a", "title": "A" }, "tracking": { "status": status }, "addedAt": dates["added"], "readAt": dates["read"] })).unwrap();
            entry.unread_count = dates["unread"].as_u64().map(|n| n as u32);
            weight_and_reason(&entry, now)
        };
        let ago = |months: i64| format_iso(now - months * MONTH_SECONDS - 60);
        assert_eq!(weigh("reading", json!({ "unread": 0 })), None);
        assert_eq!(weigh("completed", json!({ "unread": 4 })), None);
        let (recent, old) = (weigh("planned", json!({ "added": ago(0) })).unwrap(), weigh("planned", json!({ "added": ago(8) })).unwrap());
        assert!(recent.0 < old.0 && old.1.contains('8'), "{old:?}");
        assert!(weigh("onHold", json!({ "read": ago(3), "unread": 7 })).unwrap().1.contains('3'));
        assert!(weigh("reading", json!({ "read": ago(0), "unread": 7 })).unwrap().1.contains('7'));
    }

    #[test]
    fn suggestions_repeat_only_after_all_were_shown() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for (id, status) in [("a", "planned"), ("b", "completed"), ("c", "planned")] {
            let item = SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
            core.set_tracking(t(), item, Some(serde_json::from_value(json!({ "status": status })).unwrap())).unwrap();
        }
        let next = |seen: &[&str], chance| core.suggest_series(t(), ["a", "b", "c"].map(str::to_owned).into(), seen.iter().map(|s| (*s).to_owned()).collect(), chance).unwrap().map(|s| s.item.id);
        let mut both = [next(&[], 0.0).unwrap(), next(&[], 1.0).unwrap()];
        both.sort();
        assert_eq!(both, ["a", "c"]);
        assert_eq!(next(&["a"], 0.5).as_deref(), Some("c"));
        assert_eq!(next(&["a", "c"], 0.5).as_deref(), Some("b"), "the completed series is suggested last");
        assert_eq!(next(&["a", "b", "c"], 0.5).as_deref(), Some("a"), "a new round starts");
        let mut seen = vec![];
        for _ in 0..9 {
            seen.push(core.suggest_series(t(), ["a", "b", "c"].map(str::to_owned).into(), seen.clone(), 0.5).unwrap().unwrap().item.id);
        }
        assert!(seen.chunks(3).all(|round| round.iter().collect::<HashSet<_>>().len() == 3) && seen.windows(2).all(|two| two[0] != two[1]), "{seen:?}");
        assert_eq!(core.suggest_series(t(), vec!["a".into()], vec!["a".into()], 0.5).unwrap(), None);
    }
}
