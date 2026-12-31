//! Calendar arithmetic without time zones. Days are counted from 1 January 1970.

use std::sync::{Arc, RwLock};

const DAY: i64 = 86_400;

/// Writes dates as the user's country does, in the language of the app. Only the system knows how.
#[uniffi::export(with_foreign)]
pub trait DateWriter: Send + Sync {
    /// `starts_at` is the start of the day as if in UTC, in seconds since 1970.
    fn write_date(&self, starts_at: i64, parts: DateParts) -> String;
}
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum DateParts {
    /// Such as "Dec 24".
    DayAndMonth,
    /// Such as "Dec 24, 2026".
    WithYear,
    /// Such as "12/24/2026", which has the same length on every day.
    Numbers,
}
static DATE_WRITER: RwLock<Option<Arc<dyn DateWriter>>> = RwLock::new(None);

/// For all libraries, as texts that have no library name dates too.
#[uniffi::export]
pub fn set_date_writer(writer: Arc<dyn DateWriter>) {
    *DATE_WRITER.write().unwrap() = Some(writer);
}

/// Without a writer, as in tests, dates are written like "2026-12-24".
pub(crate) fn date_text((year, month, day): (i64, i64, i64), parts: DateParts) -> String {
    let writer = DATE_WRITER.read().unwrap().clone();
    match writer {
        Some(writer) => writer.write_date(days_from_date(year, month, day) * DAY, parts),
        None if parts == DateParts::DayAndMonth => format!("{month:02}-{day:02}"),
        None => format!("{year}-{month:02}-{day:02}"),
    }
}

/// The number of days since 1970. Counts months from March, because the leap day is then the last day of a year.
pub(crate) fn days_from_date(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + (153 * ((month + 9) % 12) + 2) / 5 + day - 1 - 719_468
}
/// The year, month and day of the month. Month and day start at 1.
pub(crate) fn date_from_days(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let (era, of_era) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let from_march = (5 * of_year + 2) / 153;
    let month = if from_march < 10 { from_march + 3 } else { from_march - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * from_march + 2) / 5 + 1)
}

/// Parses the day of an ISO 8601 date.
pub(crate) fn parse_day(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| days_from_date(year, month, day))
}

/// Parses an ISO 8601 date into seconds since 1970. Without a time zone, UTC is assumed.
pub(crate) fn parse_timestamp(date: &str) -> Option<i64> {
    let day = parse_day(date)? * DAY;
    let Some(time) = date.get(11..) else { return Some(day) };
    let end = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let seconds = |clock: &str| clock.split(':').zip([3600, 60, 1]).try_fold(0, |sum, (part, worth)| Some(sum + part.split('.').next()?.parse::<i64>().ok()? * worth));
    // The colon is optional: +09:00 or +0900.
    let offset = |text: &str| match text.split_at_checked(2) {
        Some((hours, minutes)) if text.len() == 4 => Some(seconds(hours)? + seconds(minutes)? / 60),
        _ => seconds(text),
    };
    let ahead = match time.get(end..end + 1) {
        Some("+") => offset(&time[end + 1..])?,
        Some("-") => -offset(&time[end + 1..])?,
        _ => 0,
    };
    Some(day + seconds(&time[..end])? - ahead)
}

/// Parses the date of an HTTP header into seconds since 1970, such as "Mon, 28 Dec 2026 09:30:12 GMT".
pub(crate) fn parse_http_date(date: &str) -> Option<i64> {
    let mut parts = date.split_once(',')?.1.split_whitespace();
    let (day, month, year, time) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let month = 1 + ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| *m == month)?;
    parse_timestamp(&format!("{year}-{month:02}-{day:0>2}T{time}Z"))
}

/// Formats seconds since 1970 as `2026-12-22T21:00:00Z`.
pub(crate) fn format_iso(seconds: i64) -> String {
    let (year, month, day) = date_from_days(seconds.div_euclid(DAY));
    let time = seconds.rem_euclid(DAY);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", time / 3600, time / 60 % 60, time % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_of_http_headers_are_parsed() {
        assert_eq!(parse_http_date("Tue, 22 Dec 2026 21:00:00 GMT"), parse_timestamp("2026-12-22T21:00:00Z"));
        assert_eq!(parse_http_date("Fri, 1 Jan 2027 00:00:01 GMT"), parse_timestamp("2027-01-01T00:00:01Z"));
        for wrong in ["", "Tue, 22", "Tue, 22 Foo 2026 21:00:00 GMT", "2026-12-22T21:00:00Z"] {
            assert_eq!(parse_http_date(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn dates_are_written_out() {
        assert_eq!(format_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_iso(1_798_761_599), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn moments_are_read() {
        let moments = [
            ("1970-01-02", 86_400), ("1970-01-01T01:02:03Z", 3723), ("1970-01-01T01:00:00.123+02:30", -5400), ("1970-01-01T00:00-01:00", 3600),
            ("1970-01-01T12:00:00+0900", 10_800), ("1970-01-01T00:00:00.5-0530", 19_800), ("1970-01-01T09:00+09", 0),
        ];
        for (text, time) in moments {
            assert_eq!(parse_timestamp(text), Some(time), "{text}");
        }
        assert_eq!(["", "soon", "1970-01-01Tx"].map(parse_timestamp), [None; 3]);
        assert_eq!(parse_timestamp(&format_iso(1_798_761_599)), Some(1_798_761_599));
    }

    #[test]
    fn days_and_dates_agree() {
        for day in (-800_000..800_000).step_by(97) {
            let (y, m, d) = date_from_days(day);
            assert_eq!(days_from_date(y, m, d), day);
        }
        assert_eq!(parse_day("2024-02-29T10:00:00Z"), Some(days_from_date(2024, 3, 1) - 1));
        assert_eq!(["", "2024-13-01", "é024-01-01", "soon"].map(parse_day), [None; 4]);
    }
}
