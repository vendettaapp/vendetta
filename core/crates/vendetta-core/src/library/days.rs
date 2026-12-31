//! The local day of a time, which depends on the time zone and on the hour at which the user's day ends.

use crate::store::now;
use crate::{Result, Vendetta};

pub(crate) const DAY_SECONDS: i64 = 86_400;

/// The offset from UTC from a point in time on. With summer time, a chapter read at night in summer stays on its day in winter.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct UtcOffsetChange {
    /// Seconds since 1970.
    pub starts_at: i64,
    /// The seconds to add to UTC to get local time.
    pub offset_seconds: i32,
}

pub(crate) struct LocalDays {
    /// Oldest first.
    offsets: Vec<UtcOffsetChange>,
    /// The time after midnight at which the user's day ends.
    day_end_seconds: i64,
}

impl LocalDays {
    #[cfg(test)]
    pub(crate) fn new(offsets: Vec<UtcOffsetChange>) -> Self {
        Self { offsets, day_end_seconds: 0 }
    }
    /// The local time at `at`, in seconds since 1970 as if it were UTC.
    fn local_time(&self, at: i64) -> i64 {
        local_seconds(&self.offsets, at)
    }
    /// The number of the local day at `at`, counted from 1970.
    pub(crate) fn day_of(&self, at: i64) -> i64 {
        (self.local_time(at) - self.day_end_seconds).div_euclid(DAY_SECONDS)
    }
    /// The local hour at `at`, from 0 to 23.
    pub(crate) fn hour_of(&self, at: i64) -> i64 {
        self.local_time(at).rem_euclid(DAY_SECONDS) / 3600
    }
    pub(crate) fn today(&self) -> i64 {
        self.day_of(now())
    }
}

/// The local time at `at`, in seconds since 1970 in that time zone.
pub(crate) fn local_seconds(offsets: &[UtcOffsetChange], at: i64) -> i64 {
    // Times before the first change use its offset, too.
    let index = offsets.partition_point(|c| c.starts_at <= at).saturating_sub(1);
    at + offsets.get(index).map_or(0, |c| i64::from(c.offset_seconds))
}

impl Vendetta {
    pub(crate) fn local_days(&self, offsets: Vec<UtcOffsetChange>) -> Result<LocalDays> {
        Ok(LocalDays { offsets, day_end_seconds: i64::from(self.app_options()?.day_end_hour) * 3600 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_use_the_offset_of_their_time() {
        let hours = |n: f64| (n * 3600.0) as i64;
        let summer = 100 * DAY_SECONDS;
        let days = |day_end_seconds| LocalDays { offsets: vec![UtcOffsetChange { starts_at: 0, offset_seconds: 5 * 3600 + 1800 }, UtcOffsetChange { starts_at: summer, offset_seconds: 6 * 3600 + 1800 }], day_end_seconds };
        // A quarter past midnight, and one before it.
        assert_eq!([18.75, 18.25].map(|n| days(0).day_of(10 * DAY_SECONDS + hours(n))), [11, 10]);
        assert_eq!([17.75, 17.25].map(|n| days(0).day_of(110 * DAY_SECONDS + hours(n))), [111, 110]);
        assert_eq!([18.75, 22.75].map(|n| days(4 * 3600).day_of(10 * DAY_SECONDS + hours(n))), [10, 11], "days end at four");
        assert_eq!([days(4 * 3600).hour_of(10 * DAY_SECONDS + hours(18.75)), days(0).hour_of(110 * DAY_SECONDS + hours(17.25))], [0, 23]);
        assert_eq!(days(0).day_of(-hours(5.25)), 0, "times before the first change use its offset");
        assert_eq!(LocalDays { offsets: vec![], day_end_seconds: 0 }.day_of(DAY_SECONDS), 1);
    }
}
