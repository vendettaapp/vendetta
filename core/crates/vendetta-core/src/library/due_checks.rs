//! Leaves out series from the checks in the background while no new chapter is due, if the user wants that.

use crate::library::days::DAY_SECONDS;
use crate::series::expected_release::release_interval;
use crate::sources::SourceLink;
use crate::store::{ChapterListKey, is_within, now};
use crate::{Result, Vendetta};

/// Every series is checked this often, whatever is expected. Less than a day, so that a check at the same time each day includes all series.
const MAX_WAIT_SECONDS: i64 = 20 * 3600;
/// Without a chapter for this long, a series is probably finished or on a break.
const BREAK_DAYS: i64 = 60;

/// A series to check, with the time of its last check.
pub(crate) struct SeriesToCheck {
    pub series: String,
    pub links: Vec<SourceLink>,
    pub checked_at: i64,
}

/// Whether a new chapter can be out by now. `times` are those of the known releases, in any order. If they say nothing, it can.
fn is_release_due(times: &[i64], now: i64) -> bool {
    let mut days: Vec<i64> = times.iter().map(|time| time.div_euclid(DAY_SECONDS)).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    let (Some(last), today) = (days.first(), now.div_euclid(DAY_SECONDS)) else { return true };
    if today - last > BREAK_DAYS {
        return false;
    }
    // Releases that are this much too early still count as regular, see `release_interval`.
    release_interval(&days).is_none_or(|interval| today >= last + interval - 1 - interval / 5)
}

impl Vendetta {
    /// Removes the series that a check in the background doesn't need to ask for now.
    pub(crate) fn retain_due_series(&self, series: &mut Vec<SeriesToCheck>) -> Result<()> {
        if !self.app_options()?.checks_only_when_due || series.is_empty() {
            return Ok(());
        }
        let (list_ids, times) = (self.store.chapter_list_ids()?, self.store.release_times(1)?);
        series.retain(|s| {
            // With several sources, the first one to have a chapter counts. Different days make the releases irregular, so nothing is left out.
            let releases: Vec<i64> = s.links.iter().filter_map(|l| times.get(list_ids.get(&ChapterListKey::from(l))?)).flatten().copied().collect();
            !is_within(s.checked_at, MAX_WAIT_SECONDS) || is_release_due(&releases, now())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_regular_series_wait_for_their_day() {
        let today = 1000;
        let due = |days_ago: &[i64]| is_release_due(&days_ago.iter().map(|n| (today - n) * DAY_SECONDS + 60).collect::<Vec<_>>(), today * DAY_SECONDS);
        let weekly = |last: i64| due(&[0, 7, 14, 21, 28].map(|n| last + n));
        assert_eq!([0, 1, 4, 5, 6, 7, 20].map(weekly), [false, false, false, true, true, true, true], "from two days before, as some come early");
        assert!(due(&[0, 1, 2, 3, 4]), "a daily one is always due");
        assert!(due(&[1, 3, 20, 21, 50]) && due(&[2, 9]) && due(&[]), "without a rhythm nothing is known");
        assert!(due(&[1, 1, 1, 1]), "one day with many chapters is no rhythm");
        assert!(!due(&[61, 68, 75, 82]) && !due(&[100]) && due(&[60]), "a series on a break");
    }
}
