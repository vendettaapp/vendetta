//! Recent and expected chapter releases of the series that the user is reading, by day.

use std::collections::{BTreeMap, HashMap};

use crate::all_sources::{BUILT_IN, parse_series_id, to_uploads};
use crate::library::text_search::parse_number;
use crate::library::LibraryEntry;
use crate::library::days::DAY_SECONDS;
use crate::model::{Publication, SeriesItem};
use crate::series::chapter_numbers::{is_implausible_after, listed_chapter_ids};
use crate::series::expected_release::release_interval;
use crate::store::{ChapterListKey, now};
use crate::t;
use crate::{GroupRule, Result, Vendetta};

/// How many days `new_releases` goes back.
const RECENT_DAYS: i64 = 30;
/// The number of days whose releases are used to calculate the interval. Monthly series need more than a year.
const INTERVAL_HISTORY_DAYS: i64 = 400;
/// Series without a release for this many days are left out.
const MAX_INACTIVE_DAYS: i64 = 180;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AgendaDay {
    /// A title such as "Today", or `None` for days that the apps show as a date.
    pub title: Option<String>,
    /// Noon of that day, in seconds since 1970.
    pub timestamp: i64,
    pub rows: Vec<AgendaRow>,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AgendaRow {
    pub item: SeriesItem,
    /// The released chapters, or how often chapters are released.
    pub text: String,
    pub is_read: bool,
}

#[uniffi::export]
impl Vendetta {
    /// The chapters released in the last weeks, newest first. `offset` is the local offset from UTC in seconds.
    pub fn new_releases(&self, tracker: String, offset: i32) -> Result<Vec<AgendaDay>> {
        let offset = i64::from(offset);
        let today = local_day(now(), offset);
        let mut released = self.store.releases_since(now() - (RECENT_DAYS + 1) * DAY_SECONDS)?;
        let mut days: BTreeMap<i64, Vec<(i64, AgendaRow)>> = BTreeMap::new();
        let mut rules: HashMap<String, HashMap<String, Vec<GroupRule>>> = HashMap::new();
        for (entry, lists) in self.active_series(&tracker)? {
            // Several sources can have the same chapter. The earliest release counts.
            let mut chapters: HashMap<String, (f64, i64)> = HashMap::new();
            let (owner, series) = self.resolve_series(tracker.clone(), entry.item.id.clone());
            if !rules.contains_key(&owner) {
                rules.insert(owner.clone(), self.store.all_group_rules(&owner)?);
            }
            let options = self.store.series_options(&owner, &series)?;
            let rules = &rules[&owner];
            let rules = rules.get(&series).unwrap_or(&rules[""]);
            for release in lists.iter().filter_map(|l| released.remove(l)).flatten() {
                let latest = parse_number(entry.item.chapter.as_deref());
                let id = listed_chapter_ids(std::slice::from_ref(&release.chapter)).remove(&release.chapter.id).unwrap_or_default();
                let label = options.correct_label(&id, release.chapter.number.as_deref(), |n| latest.is_some_and(|latest| is_implausible_after(latest, n)));
                let Some(number) = parse_number(label.as_deref()) else { continue };
                if to_uploads(std::slice::from_ref(&release.chapter)).uploads.iter().all(|u| u.is_hidden(rules)) {
                    continue;
                }
                let first = chapters.entry(crate::series::chapters::normalize_number(&number.to_string())).or_insert((number, release.out_at));
                first.1 = first.1.min(release.out_at);
            }
            let mut by_day: BTreeMap<i64, (i64, Vec<f64>)> = BTreeMap::new();
            for (number, out_at) in chapters.into_values() {
                let day_entry = by_day.entry(local_day(out_at, offset).min(today)).or_default();
                *day_entry = (day_entry.0.max(out_at), std::mem::take(&mut day_entry.1).into_iter().chain([number]).collect());
            }
            for (day, (latest, mut numbers)) in by_day.into_iter().filter(|(day, _)| today - day < RECENT_DAYS) {
                numbers.sort_by(f64::total_cmp);
                let is_read = numbers.last() <= parse_number(entry.tracking.chapter.as_deref()).as_ref();
                days.entry(-day).or_default().push((-latest, AgendaRow { item: entry.item.clone(), text: describe_chapters(&numbers), is_read }));
            }
        }
        Ok(days.into_iter().map(|(day, mut rows)| {
            rows.sort_by(|a, b| (a.0, &a.1.item.title).cmp(&(b.0, &b.1.item.title)));
            let title = match today + day {
                0 => Some(t::lists::TODAY),
                1 => Some(t::lists::YESTERDAY),
                _ => None,
            };
            agenda_day(title, -day, offset, rows.into_iter().map(|release| release.1).collect())
        }).collect())
    }
    /// When the next chapters are expected: first late ones, then coming days, then series on a break.
    pub fn expected_releases(&self, tracker: String, offset: i32) -> Result<Vec<AgendaDay>> {
        let offset = i64::from(offset);
        let today = local_day(now(), offset);
        let release_days = self.store.release_days(now() - INTERVAL_HISTORY_DAYS * DAY_SECONDS, offset)?;
        let mut days: BTreeMap<(u8, i64), Vec<AgendaRow>> = BTreeMap::new();
        for (entry, lists) in self.active_series(&tracker)? {
            if matches!(entry.item.status, Some(Publication::Completed | Publication::Cancelled)) {
                continue;
            }
            // Sources release on different days, so the interval comes from the first source that has enough releases.
            let Some((last, interval)) = lists.iter().filter_map(|l| release_days.get(l)).find_map(|days| Some((*days.first()?, release_interval(days)?))) else { continue };
            let next = last + interval;
            let (position, text) = match next - today {
                late if late < -interval.max(3) => ((3, 0), t::agenda::last_days_ago((today - last) as u64)),
                late if late < 0 => ((0, 0), t::agenda::every_days(interval as u64)),
                _ => ((1, next), t::agenda::every_days(interval as u64)),
            };
            if today - last <= MAX_INACTIVE_DAYS {
                days.entry(position).or_default().push(AgendaRow { item: entry.item, text, is_read: false });
            }
        }
        Ok(days.into_iter().map(|((group, day), mut rows)| {
            rows.sort_by(|a, b| a.item.title.cmp(&b.item.title));
            let title = match (group, day - today) {
                (0, _) => Some(t::agenda::LATE),
                (3, _) => Some(t::agenda::ON_A_BREAK),
                (_, 0) => Some(t::lists::TODAY),
                (_, 1) => Some(t::agenda::TOMORROW),
                _ => None,
            };
            agenda_day(title, day, offset, rows)
        }).collect())
    }
}

impl Vendetta {
    /// The unrestricted series that the user is reading, each with its chapter lists, the preferred source first and trackers last.
    fn active_series(&self, tracker: &str) -> Result<Vec<(LibraryEntry, Vec<ChapterListKey>)>> {
        let restricted = self.restricted_series()?;
        let mut entries = self.library(tracker.to_owned())?;
        entries.retain(|e| e.tracking.status.is_active() && !self.is_restricted(&restricted, tracker, e));
        let mut links: HashMap<(String, String), Vec<ChapterListKey>> = HashMap::new();
        for owner in if tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![tracker.to_owned()] } {
            for (series, link) in self.store.all_source_links(&owner)? {
                links.entry((owner.clone(), series)).or_default().push(ChapterListKey::from(&link));
            }
        }
        Ok(entries.into_iter().map(|e| {
            let (mut lists, mut tracker_lists) = (vec![], vec![]);
            for id in e.all_ids() {
                let resolved = self.resolve_series(tracker.to_owned(), id.clone());
                lists.extend(links.remove(&resolved).unwrap_or_default());
                let (owner, series) = resolved;
                if owner == BUILT_IN {
                    // The source of a series in the built-in library counts even without a link.
                    lists.extend(parse_series_id(&series).map(|(place, source, manga)| ChapterListKey { place: place.stored_name().into(), source: source.into(), manga: manga.into() }));
                } else {
                    tracker_lists.push(ChapterListKey::for_tracker(&owner, &series));
                }
            }
            lists.append(&mut tracker_lists);
            (e, lists)
        }).collect())
    }
    /// Saves the latest chapters that a tracker reports for its library.
    pub(crate) fn record_tracker_releases(&self, tracker: &str, entries: &[LibraryEntry]) -> Result<()> {
        let newest: Vec<_> = entries.iter().filter(|e| e.tracking.status.is_active()).filter_map(|e| {
            Some((e.item.id.clone(), parse_number(e.item.chapter.as_deref())?, e.item.updated_at.as_deref().and_then(crate::dates::parse_timestamp)))
        }).collect();
        self.store.record_tracker_releases(tracker, &newest)
    }
}

/// The local day of a time. Dates without a time are saved as midnight UTC and count as the same day in every time zone.
fn local_day(at: i64, offset: i64) -> i64 {
    if at % DAY_SECONDS == 0 { at / DAY_SECONDS } else { (at + offset).div_euclid(DAY_SECONDS) }
}
fn agenda_day(title: Option<crate::texts::Text>, day: i64, offset: i64, rows: Vec<AgendaRow>) -> AgendaDay {
    AgendaDay { title: title.map(|t| t.get().to_owned()), timestamp: day * DAY_SECONDS + DAY_SECONDS / 2 - offset, rows }
}
/// `numbers` must be sorted.
fn describe_chapters(numbers: &[f64]) -> String {
    match numbers {
        [one] => t::chapters::chapter(one),
        [first, .., last] if numbers.windows(2).all(|w| w[1] - w[0] <= 1.0) => t::agenda::chapters_to(first, last),
        _ => t::counts::chapters(numbers.len() as u64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tracking, TrackingStatus};
    use crate::sources::chapter_matching::SourceChapter;
    use crate::sources::{SourceLink, SourceBackend};
    use crate::tests::Fixture;

    fn link(source: &str, manga: &str) -> SourceLink {
        SourceLink { backend: SourceBackend::Device, source: source.into(), source_name: source.into(), manga: manga.into(), title: String::new(), cover: None, detail: None }
    }
    fn chapter(n: f64, group: &str, days_ago: i64) -> SourceChapter {
        let noon = now().div_euclid(DAY_SECONDS) * DAY_SECONDS + DAY_SECONDS / 2;
        let released_at = (noon - days_ago * DAY_SECONDS).min(now());
        SourceChapter { id: format!("{n}{group}"), name: String::new(), number: Some(n.to_string()), volume: None, group: Some(group.into()), released_at: Some(released_at), detail: None }
    }
    fn to_text(days: Vec<AgendaDay>) -> Vec<String> {
        days.into_iter().map(|d| format!("{}: {}", d.title.unwrap_or_else(|| ((d.timestamp - now().div_euclid(DAY_SECONDS) * DAY_SECONDS).div_euclid(DAY_SECONDS)).to_string()), d.rows.into_iter().map(|r| format!("{} {}{}", r.item.title, r.text, if r.is_read { " read" } else { "" })).collect::<Vec<_>>().join(", "))).collect()
    }

    #[test]
    fn agenda_lists_past_and_expected_releases() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let add = |id: &str, status, read: &str| {
            let item = SeriesItem { id: id.into(), title: id.to_uppercase(), ..Default::default() };
            core.set_tracking(t(), item, Some(Tracking { status, chapter: Some(read.into()), ..Default::default() })).unwrap();
        };
        use TrackingStatus::*;
        for (id, status, read) in [("a", Reading, "9"), ("b", Rereading, "2"), ("c", Planned, "1"), ("d", Reading, "1"), ("e", Reading, "1")] {
            add(id, status, read);
        }
        for (id, source) in [("a", "1"), ("a", "2"), ("b", "1"), ("c", "1"), ("d", "1"), ("e", "1")] {
            core.link_source(t(), id.into(), link(source, &format!("{id}{source}"))).unwrap();
        }
        let save_chapters = |id: &str, source: &str, chapters: &[SourceChapter]| core.store.cache_chapter_list(&ChapterListKey::from(&link(source, &format!("{id}{source}"))), chapters).unwrap();
        // The second source has one chapter earlier, and one more by a group that the user hides.
        save_chapters("a", "1", &[chapter(10.0, "X", 1), chapter(9.0, "X", 8), chapter(8.0, "X", 15), chapter(7.0, "X", 22), chapter(6.0, "X", 29), chapter(5.0, "X", 36)]);
        save_chapters("a", "2", &[chapter(11.0, "Bad", 0), chapter(9.0, "Y", 9)]);
        core.set_group_rule(t(), None, "Bad".into(), Some(crate::GroupChoice::Hide)).unwrap();
        save_chapters("b", "1", &[chapter(4.0, "X", 0), chapter(3.5, "X", 0), chapter(3.0, "X", 0), chapter(1.0, "X", 0)]);
        save_chapters("c", "1", &[chapter(2.0, "X", 0)]);
        // D was weekly until two months ago. E is weekly, but late.
        save_chapters("d", "1", &[chapter(4.0, "X", 60), chapter(3.0, "X", 67), chapter(2.0, "X", 74), chapter(1.0, "X", 81)]);
        save_chapters("e", "1", &[chapter(4.0, "X", 9), chapter(3.0, "X", 16), chapter(2.0, "X", 23), chapter(1.0, "X", 30)]);

        let releases = to_text(core.new_releases(t(), 0).unwrap());
        assert_eq!(releases[..4], ["Today: B 4 chapters", "Yesterday: A Chapter 10", "-9: A Chapter 9 read, E Chapter 4", "-15: A Chapter 8 read"]);
        assert!(releases.iter().all(|d| !d.contains('C') || d.contains("Chapter")));
        core.store.cache_chapter_list(&ChapterListKey::from(&link("1", "b1")), &[chapter(4.0, "X", 0), chapter(3.5, "X", 0), chapter(3.0, "X", 0)]).unwrap();
        assert_eq!(to_text(core.expected_releases(t(), 0).unwrap()), ["Late: E Every 7 days", "6: A Every 7 days", "On Break: D The last one came out 60 days ago"]);

        // Series in hidden and locked categories are left out.
        core.add_category(t(), "Secret".into()).unwrap();
        core.set_category_membership(t(), "Secret".into(), vec!["e".into()], true).unwrap();
        core.set_category_rule(t(), "Secret".into(), crate::CategoryRule::Hidden).unwrap();
        assert_eq!(core.expected_releases(t(), 0).unwrap().len(), 2);
    }

    #[test]
    fn releases_use_local_days() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        core.set_tracking(t(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, Some(Tracking { chapter: Some("9".into()), ..Default::default() })).unwrap();
        core.link_source(t(), "a".into(), link("1", "a")).unwrap();
        // Weekly releases in the last hour of the local day.
        let save_weekly_chapters = |offset: i64| {
            let today = (now() + offset).div_euclid(DAY_SECONDS) * DAY_SECONDS - offset;
            let chapters: Vec<_> = (1..=5).map(|i| SourceChapter { released_at: Some(today - i * 7 * DAY_SECONDS + DAY_SECONDS - 1800), ..chapter((10 - i) as f64, "X", 0) }).collect();
            core.store.db().execute_batch("DELETE FROM releases; DELETE FROM release_lists").unwrap();
            core.store.cache_chapter_list(&ChapterListKey::from(&link("1", "a")), &chapters).unwrap();
        };
        for hours in [-8, 0, 9] {
            save_weekly_chapters(hours * 3600);
            assert_eq!(to_text(core.expected_releases(t(), hours as i32 * 3600).unwrap()), ["Today: A Every 7 days"], "{hours}");
        }
    }

    #[test]
    fn expected_releases_use_local_days() {
        let evening = 10 * DAY_SECONDS + 23 * 3600;
        assert_eq!((local_day(evening, 0), local_day(evening, 2 * 3600), local_day(evening, -8 * 3600)), (10, 11, 10));
        assert_eq!(local_day(10 * DAY_SECONDS, -8 * 3600), 10, "only a date");
        assert_eq!(describe_chapters(&[5.0, 7.0]), "2 chapters");
        assert_eq!(describe_chapters(&[5.0, 5.5, 6.0]), "Chapters 5 to 6");
    }
}
