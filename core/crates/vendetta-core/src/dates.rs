//! Calendar arithmetic without time zones. Days are counted from 1 January 1970.

const DAY: i64 = 86_400;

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
    let ahead = match time.get(end..end + 1) {
        Some("+") => seconds(&time[end + 1..])?,
        Some("-") => -seconds(&time[end + 1..])?,
        _ => 0,
    };
    Some(day + seconds(&time[..end])? - ahead)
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
    fn dates_are_written_out() {
        assert_eq!(format_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_iso(1_798_761_599), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn moments_are_read() {
        for (text, time) in [("1970-01-02", 86_400), ("1970-01-01T01:02:03Z", 3723), ("1970-01-01T01:00:00.123+02:30", -5400), ("1970-01-01T00:00-01:00", 3600)] {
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
