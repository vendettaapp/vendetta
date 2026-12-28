//! Notices what repeats. The same entries again and again become one entry each with a count, and a warning says when something happens
//! suspiciously often, such as a request that is made again as soon as it fails.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The longest group of entries that is recognized when it repeats.
const MAX_PERIOD: usize = 8;
/// Entries further apart aren't folded, as it matters then when each of them happened.
const MAX_GAP_MS: i64 = 10 * 60_000;
/// Something that happens more often within a minute gets a warning.
const MAX_PER_MINUTE: u32 = 20;
const MINUTE_MS: i64 = 60_000;
/// How long until the same thing gets another warning.
const WARNING_INTERVAL_MS: i64 = 60 * MINUTE_MS;
const MAX_FREQUENCIES: usize = 300;

/// The same for messages that differ only in how long something took or how large it was.
pub(super) fn repeat_key(kind: impl Hash, text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    let mut words = text.split(' ').peekable();
    while let Some(word) = words.next() {
        let is_measured = words.peek().is_some_and(|unit| matches!(unit.trim_end_matches([',', ':', '.', ')']), "ms" | "s" | "KB" | "MB" | "GB"));
        if is_measured && word.trim_start_matches('(').parse::<f64>().is_ok() { "#" } else { word }.hash(&mut hasher);
    }
    hasher.finish()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Repetition {
    pub count: u32,
    /// When it last happened, in milliseconds since 1970.
    pub last_at: i64,
}

/// A change to the last entries of the log: the last `removed` ones are repetitions of those before, whose new counts are in `entries`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fold {
    pub removed: usize,
    pub entries: Vec<Repetition>,
}

struct Cycle {
    /// The last entries of the log repeat in their order.
    period: usize,
    /// Which of them is expected next.
    next: usize,
    started_at: i64,
    saved_at: i64,
    is_saved: bool,
}

struct Frequency {
    since: i64,
    count: u32,
    warned_at: Option<i64>,
}

#[derive(Default)]
pub(super) struct Repeats {
    /// The last entries of the log with their keys.
    recent: VecDeque<(u64, Repetition)>,
    cycle: Option<Cycle>,
    frequencies: HashMap<u64, Frequency>,
}

impl Repeats {
    /// Counts an entry that a repetition expects next. `None` if there is no repetition, or if this entry ends it. Otherwise the fold is only
    /// there if it is time to write the counts.
    pub fn continue_cycle(&mut self, key: u64, at: i64) -> Option<Option<Fold>> {
        let cycle = self.cycle.as_mut()?;
        let index = self.recent.len() - cycle.period + cycle.next;
        let (expected, repetition) = &mut self.recent[index];
        if *expected != key || at - repetition.last_at > MAX_GAP_MS {
            return None;
        }
        *repetition = Repetition { count: repetition.count + 1, last_at: at };
        cycle.next = (cycle.next + 1) % cycle.period;
        cycle.is_saved = false;
        Some(if at >= cycle.save_due_at() { self.unsaved(at) } else { None })
    }
    /// Ends the last repetition. Returns a fold if the entry begins another one with those that are already in the log.
    pub fn start_cycle(&mut self, key: u64, at: i64) -> Option<Fold> {
        self.cycle = None;
        let period = self.find_period(key, at)?;
        Some(self.begin_cycle(period, at))
    }
    pub fn push(&mut self, key: u64, at: i64) {
        self.recent.push_back((key, Repetition { count: 1, last_at: at }));
        while self.recent.len() > 2 * MAX_PERIOD {
            self.recent.pop_front();
        }
    }
    /// The length of the group that the last entries and this one repeat.
    fn find_period(&self, key: u64, at: i64) -> Option<usize> {
        let length = self.recent.len();
        let is_near = |index: usize| at - self.recent[index].1.last_at <= MAX_GAP_MS;
        (1..=MAX_PERIOD).filter(|period| 2 * period - 1 <= length).find(|period| {
            let first = length + 1 - 2 * period;
            self.recent[first + period - 1].0 == key && (0..period - 1).all(|i| self.recent[first + i].0 == self.recent[first + period + i].0) && (first..length).all(is_near)
        })
    }
    /// Counts the second round, of which the current entry is the last, with the first one.
    fn begin_cycle(&mut self, period: usize, at: i64) -> Fold {
        let first = self.recent.len() + 1 - 2 * period;
        let mut second: Vec<_> = self.recent.drain(first + period..).map(|(_, repetition)| repetition).collect();
        second.push(Repetition { count: 1, last_at: at });
        for (entry, again) in self.recent.range_mut(first..).zip(&second) {
            entry.1 = Repetition { count: entry.1.count + again.count, last_at: again.last_at };
        }
        self.cycle = Some(Cycle { period, next: 0, started_at: at, saved_at: at, is_saved: true });
        Fold { removed: period - 1, entries: self.counts(period) }
    }
    fn counts(&self, period: usize) -> Vec<Repetition> {
        self.recent.range(self.recent.len() - period..).map(|(_, repetition)| *repetition).collect()
    }
    /// The counts that aren't in the file yet.
    pub fn unsaved(&mut self, now: i64) -> Option<Fold> {
        let cycle = self.cycle.as_mut().filter(|c| !c.is_saved)?;
        (cycle.is_saved, cycle.saved_at) = (true, now);
        let period = cycle.period;
        Some(Fold { removed: 0, entries: self.counts(period) })
    }
    /// When the counts have to be written, so that not much is missing after a crash.
    pub fn save_due_at(&self) -> Option<i64> {
        self.cycle.as_ref().filter(|c| !c.is_saved).map(Cycle::save_due_at)
    }

    /// Counts how often something happens. Returns the count if there should be a warning about it.
    pub fn count(&mut self, key: u64, at: i64) -> Option<u32> {
        if self.frequencies.len() > MAX_FREQUENCIES {
            self.frequencies.retain(|_, f| at - f.since < MINUTE_MS || f.warned_at.is_some_and(|w| at - w < WARNING_INTERVAL_MS));
        }
        let frequency = self.frequencies.entry(key).or_insert(Frequency { since: at, count: 0, warned_at: None });
        // Also if the clock was set back.
        if !(0..MINUTE_MS).contains(&(at - frequency.since)) {
            (frequency.since, frequency.count) = (at, 0);
        }
        frequency.count += 1;
        let count = frequency.count;
        if count <= MAX_PER_MINUTE || frequency.warned_at.is_some_and(|warned| at - warned < WARNING_INTERVAL_MS) {
            return None;
        }
        frequency.warned_at = Some(at);
        // One warning is enough for a group that repeats.
        if let Some(cycle) = &self.cycle {
            for (other, _) in self.recent.range(self.recent.len() - cycle.period..) {
                if let Some(f) = self.frequencies.get_mut(other) {
                    f.warned_at = Some(at);
                }
            }
        }
        Some(count)
    }
    /// The next entries begin another file.
    pub fn forget_recent(&mut self) {
        self.recent.clear();
        self.cycle = None;
    }
}

impl Cycle {
    /// Less and less often, so that a loop that runs for hours doesn't fill the file with counts.
    fn save_due_at(&self) -> i64 {
        self.saved_at + 2000.max((self.saved_at - self.started_at) / 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_that_differ_in_the_time_they_took_are_the_same() {
        let key = |text: &str| repeat_key(1, text);
        assert_eq!(key("GET https://site.example: status 503 after 312 ms"), key("GET https://site.example: status 503 after 5 ms"));
        assert_eq!(key("done in 2.5 s, 12 MB"), key("done in 9 s, 3.1 MB"));
        assert_ne!(key("downloaded chapter 5"), key("downloaded chapter 6"));
        assert_ne!(repeat_key(1, "a"), repeat_key(2, "a"));
    }

    #[test]
    fn counts_are_written_less_and_less_often() {
        let mut repeats = Repeats::default();
        repeats.push(1, 0);
        assert!(repeats.start_cycle(1, 500).is_some());
        let mut written = 1;
        // Twice a second for ten hours.
        for n in 2..72_000 {
            written += repeats.continue_cycle(1, n * 500).unwrap().is_some() as u32;
        }
        assert!((20..150).contains(&written), "{written}");
        assert_eq!(repeats.recent.back().unwrap().1.count, 72_000);
    }

    #[test]
    fn what_happens_often_gets_one_warning() {
        let mut repeats = Repeats::default();
        let warnings = |repeats: &mut Repeats, times: &mut dyn Iterator<Item = i64>| times.filter(|at| repeats.count(1, *at).is_some()).count();
        assert_eq!(warnings(&mut repeats, &mut (0..100).map(|n| n * 4000)), 0, "15 times a minute");
        assert_eq!(warnings(&mut repeats, &mut (0..600).map(|n| 1_000_000 + n * 2000)), 1, "30 times a minute");
        assert_eq!(warnings(&mut repeats, &mut (0..60).map(|n| 10_000_000 + n * 1000)), 1, "again hours later");
    }
}
