//! Recent and expected chapter releases of the series that the user is reading, by day.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::all_sources::{BUILT_IN, parse_series_id, to_uploads};
use crate::library::text_search::{NameKey, parse_number};
use crate::library::LibraryEntry;
use crate::library::days::DAY_SECONDS;
use crate::library::volumes::KnownChapter;
use crate::model::{Publication, SeriesItem};
use crate::series::chapter_numbers::{is_implausible_after, listed_chapter_ids};
use crate::series::expected_release::release_interval;
use crate::series::chapters::NamedChapter;
use crate::series::options::SeriesOptions;
use crate::store::{ChapterListKey, now};
use crate::t;
use crate::{CategoryRule, CoreError, GroupRule, Result, SourceFault, Vendetta};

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
    /// The chapters that the row stands for, for what can be done with all of them at once. Empty for expected ones.
    pub chapters: Vec<NamedChapter>,
    pub is_bookmarked: bool,
    /// Whether they can be downloaded.
    pub has_source: bool,
}

#[uniffi::export]
impl Vendetta {
    /// The categories by which the releases can be filtered. Series of hidden and locked ones are never among them.
    pub fn release_categories(&self, tracker: String) -> Result<Vec<String>> {
        Ok(self.categories(tracker)?.into_iter().filter(|c| c.rule == CategoryRule::Shown && !c.series.is_empty()).map(|c| c.name).collect())
    }
    /// The chapters released in the last weeks, newest first. `offset` is the local offset from UTC in seconds. `category` limits the series.
    pub fn new_releases(&self, tracker: String, category: Option<String>, offset: i32) -> Result<Vec<AgendaDay>> {
        let offset = i64::from(offset);
        let today = local_day(now(), offset);
        let since = now() - (RECENT_DAYS + 1) * DAY_SECONDS;
        let (mut list_ids, recent) = (self.store.chapter_list_ids()?, self.store.release_times(since)?);
        let default_options = SeriesOptions::default();
        let mut days: BTreeMap<i64, Vec<(i64, AgendaRow)>> = BTreeMap::new();
        // The rules for groups and the options of the series on each tracker.
        let mut settings: HashMap<String, (HashMap<String, Vec<GroupRule>>, HashMap<String, SeriesOptions>)> = HashMap::new();
        let bookmarks: HashSet<_> = self.store.bookmarks(&self.trackers_in(tracker.clone())?, None)?.into_iter().map(|(owner, b)| (owner, b.item.id, b.chapter)).collect();
        for (entry, lists) in self.active_series(&tracker, category.as_deref())? {
            let has_source = lists.iter().any(|list| !list.is_of_tracker());
            // The lists are removed, so that entries with the same source don't show its chapters twice.
            let lists: Vec<_> = lists.iter().filter_map(|l| Some((l, list_ids.remove(l)?))).filter(|(_, id)| recent.contains_key(id)).collect();
            if lists.is_empty() {
                continue;
            }
            // Several sources can have the same chapter. The earliest release counts.
            let mut chapters: HashMap<String, (KnownChapter, i64, String)> = HashMap::new();
            let volumes = entry.volumes.as_ref();
            // Where the numbers start again, only the whole list says which chapter it is.
            let mut ids_in_list = HashMap::new();
            for (list, _) in lists.iter().filter(|_| volumes.is_some()) {
                ids_in_list.extend(self.store.cached_chapter_list(list)?.map(|list| listed_chapter_ids(&list.chapters)).unwrap_or_default());
            }
            let (owner, series) = self.resolve_series(tracker.clone(), entry.item.id.clone());
            if !settings.contains_key(&owner) {
                settings.insert(owner.clone(), (self.store.all_group_rules(&owner)?, self.store.all_series_options(&owner)?));
            }
            let (rules, options) = &settings[&owner];
            let (rules, options) = (rules.get(&series).unwrap_or(&rules[""]), options.get(&series).unwrap_or(&default_options));
            for release in lists.into_iter().map(|(_, list)| self.store.releases_since(list, since)).collect::<Result<Vec<_>>>()?.into_iter().flatten() {
                let latest = parse_number(entry.item.chapter.as_deref());
                let id = match volumes {
                    Some(_) => ids_in_list.get(&release.chapter.id).cloned(),
                    None => listed_chapter_ids(std::slice::from_ref(&release.chapter)).remove(&release.chapter.id),
                };
                let id = id.unwrap_or_default();
                let label = options.correct_label(&id, release.chapter.number.as_deref(), |n| latest.is_some_and(|latest| is_implausible_after(latest, n)));
                let Some(number) = parse_number(label.as_deref()) else { continue };
                if to_uploads(std::slice::from_ref(&release.chapter)).uploads.iter().all(|u| u.is_hidden(rules)) {
                    continue;
                }
                let (key, chapter) = match volumes {
                    Some(volumes) => {
                        let Some(at) = volumes.find_by_id(&id) else { continue };
                        (id.clone(), KnownChapter::InVolume(at.volume, number))
                    }
                    None => (crate::series::chapters::normalize_number(&number.to_string()), KnownChapter::Number(number)),
                };
                let first = chapters.entry(key).or_insert((chapter, release.out_at, id));
                first.1 = first.1.min(release.out_at);
            }
            let mut by_day: BTreeMap<i64, (i64, Vec<(KnownChapter, String)>)> = BTreeMap::new();
            for (chapter, out_at, id) in chapters.into_values() {
                let (latest, of_day) = by_day.entry(local_day(out_at, offset).min(today)).or_default();
                *latest = out_at.max(*latest);
                of_day.push((chapter, id));
            }
            let (history, unread) = self.store.chapter_marks(&owner, &series)?;
            let finished: HashSet<_> = history.into_iter().filter(|r| r.is_finished).map(|r| r.chapter).collect();
            let progress = entry.last_read_number();
            for (day, (latest, mut of_day)) in by_day.into_iter().filter(|(day, _)| today - day < RECENT_DAYS) {
                of_day.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
                // As in the list of the series: what was marked on this device, and otherwise the progress on the tracker.
                let is_read = of_day.iter().all(|(chapter, id)| finished.contains(id) || Some(entry.position(*chapter)) <= progress && !unread.contains(id));
                days.entry(-day).or_default().push((-latest, AgendaRow {
                    item: entry.item.clone(),
                    text: describe_chapters(&of_day.iter().map(|(chapter, _)| *chapter).collect::<Vec<_>>()),
                    is_read,
                    is_bookmarked: of_day.iter().all(|(_, id)| bookmarks.contains(&(owner.clone(), series.clone(), id.clone()))),
                    has_source,
                    chapters: of_day.into_iter().map(|(chapter, id)| NamedChapter { id, name: chapter.name() }).collect(),
                }));
            }
        }
        Ok(days.into_iter().map(|(day, mut rows)| {
            rows.sort_by_cached_key(|(latest, row)| (*latest, NameKey::of_title(&row.item.title)));
            let title = match today + day {
                0 => Some(t::lists::TODAY),
                1 => Some(t::lists::YESTERDAY),
                _ => None,
            };
            agenda_day(title, -day, offset, rows.into_iter().map(|release| release.1).collect())
        }).collect())
    }
    /// Downloads chapters of which only the ids are known. The list of the series is loaded if it is too old to have them.
    pub async fn download_released_chapters(&self, tracker: String, item: SeriesItem, chapters: Vec<String>) -> Result<()> {
        let found = self.continue_reading(tracker.clone(), item.id.clone(), chapters.first().cloned(), false).await?;
        let picked: Vec<_> = found.into_iter().flat_map(|found| found.chapters).filter(|c| chapters.contains(&c.id)).collect();
        if picked.is_empty() {
            return Err(CoreError::Source { fault: SourceFault::NotFound, failed_source: None, reason: None });
        }
        self.download_chapters(tracker, item, picked.into_iter().rev().collect())
    }
    /// When the next chapters are expected: first late ones, then coming days, then series on a break.
    pub fn expected_releases(&self, tracker: String, category: Option<String>, offset: i32) -> Result<Vec<AgendaDay>> {
        let offset = i64::from(offset);
        let today = local_day(now(), offset);
        let (list_ids, release_times) = (self.store.chapter_list_ids()?, self.store.release_times(now() - INTERVAL_HISTORY_DAYS * DAY_SECONDS)?);
        // Newest first, each day once.
        let release_days = |list: &ChapterListKey| {
            let mut days: Vec<_> = release_times.get(list_ids.get(list)?)?.iter().map(|at| local_day(*at, offset)).collect();
            days.sort_unstable_by_key(|day| std::cmp::Reverse(*day));
            days.dedup();
            Some(days)
        };
        let mut days: BTreeMap<(u8, i64), Vec<AgendaRow>> = BTreeMap::new();
        for (entry, lists) in self.active_series(&tracker, category.as_deref())? {
            if matches!(entry.item.status, Some(Publication::Completed | Publication::Cancelled)) {
                continue;
            }
            // Sources release on different days, so the interval comes from the first source that has enough releases.
            let Some((last, interval)) = lists.iter().filter_map(release_days).find_map(|days| Some((*days.first()?, release_interval(&days)?))) else { continue };
            let next = last + interval;
            let (position, text) = match next - today {
                late if late < -interval.max(3) => ((3, 0), t::agenda::last_days_ago((today - last) as u64)),
                late if late < 0 => ((0, 0), t::agenda::every_days(interval as u64)),
                _ => ((1, next), t::agenda::every_days(interval as u64)),
            };
            if today - last <= MAX_INACTIVE_DAYS {
                days.entry(position).or_default().push(AgendaRow { item: entry.item, text, is_read: false, chapters: vec![], is_bookmarked: false, has_source: false });
            }
        }
        Ok(days.into_iter().map(|((group, day), mut rows)| {
            rows.sort_by_cached_key(|row| NameKey::of_title(&row.item.title));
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
    fn active_series(&self, tracker: &str, category: Option<&str>) -> Result<Vec<(LibraryEntry, Vec<ChapterListKey>)>> {
        let restricted = self.restricted_series()?;
        // A category that was removed in the meantime filters nothing.
        let category = self.categories(tracker.to_owned())?.into_iter().find(|c| Some(c.name.as_str()) == category);
        let mut entries = self.library(tracker.to_owned())?;
        entries.retain(|e| e.tracking.status.is_active() && !self.is_restricted(&restricted, tracker, e) && category.as_ref().is_none_or(|c| e.all_ids().any(|id| c.series.contains(id))));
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
/// `chapters` must be sorted.
fn describe_chapters(chapters: &[KnownChapter]) -> String {
    let is_next = |w: &[KnownChapter]| matches!(w, [KnownChapter::Number(a), KnownChapter::Number(b)] if b - a <= 1.0);
    match chapters {
        [one] => one.name(),
        [KnownChapter::Number(first), .., KnownChapter::Number(last)] if chapters.windows(2).all(is_next) => t::agenda::chapters_to(first, last),
        _ => t::counts::chapters(chapters.len() as u64),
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

        let releases = to_text(core.new_releases(t(), None, 0).unwrap());
        assert_eq!(releases[..4], ["Today: B 4 chapters", "Yesterday: A Chapter 10", "-9: A Chapter 9 read, E Chapter 4", "-15: A Chapter 8 read"]);
        assert!(releases.iter().all(|d| !d.contains('C') || d.contains("Chapter")));
        core.store.cache_chapter_list(&ChapterListKey::from(&link("1", "b1")), &[chapter(4.0, "X", 0), chapter(3.5, "X", 0), chapter(3.0, "X", 0)]).unwrap();
        assert_eq!(to_text(core.expected_releases(t(), None, 0).unwrap()), ["Late: E Every 7 days", "6: A Every 7 days", "On Break: D The last one came out 60 days ago"]);

        // What was marked on this device counts as it does in the list of the series.
        let row = |title: &str, day: usize| core.new_releases(t(), None, 0).unwrap().into_iter().filter(|d| d.rows.iter().any(|r| r.item.title == title)).nth(day).unwrap().rows.into_iter().find(|r| r.item.title == title).unwrap();
        let of_b = row("B", 0);
        assert_eq!(of_b.chapters.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Chapter 1", "Chapter 3", "Chapter 3.5", "Chapter 4"]);
        assert!(of_b.has_source && !of_b.is_bookmarked && !of_b.is_read);
        core.mark_chapters_read(t(), of_b.item.clone(), of_b.chapters.clone()).unwrap();
        core.set_bookmarks(t(), of_b.item, of_b.chapters, true).unwrap();
        assert!(row("B", 0).is_read && row("B", 0).is_bookmarked);
        let read_by_progress = row("A", 1);
        assert!(read_by_progress.is_read);
        core.mark_chapters_unread(t(), "a".into(), vec![read_by_progress.chapters[0].id.clone()]).unwrap();
        assert!(!row("A", 1).is_read);

        // Series in hidden and locked categories are left out.
        core.add_category(t(), "Secret".into()).unwrap();
        core.set_category_membership(t(), "Secret".into(), vec!["e".into()], true).unwrap();
        core.set_category_rule(t(), "Secret".into(), crate::CategoryRule::Hidden).unwrap();
        assert_eq!(core.expected_releases(t(), None, 0).unwrap().len(), 2);

        core.add_category(t(), "Weekly".into()).unwrap();
        core.add_category(t(), "Empty".into()).unwrap();
        core.set_category_membership(t(), "Weekly".into(), vec!["a".into(), "c".into()], true).unwrap();
        assert_eq!(core.release_categories(t()).unwrap(), ["Weekly"]);
        let weekly = || Some("Weekly".to_owned());
        assert_eq!(to_text(core.expected_releases(t(), weekly(), 0).unwrap()), ["6: A Every 7 days"]);
        assert!(core.new_releases(t(), weekly(), 0).unwrap().iter().flat_map(|day| &day.rows).all(|row| row.item.id == "a"));
        assert_eq!(core.expected_releases(t(), Some("Removed".into()), 0).unwrap().len(), 2);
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
            assert_eq!(to_text(core.expected_releases(t(), None, hours as i32 * 3600).unwrap()), ["Today: A Every 7 days"], "{hours}");
        }
    }

    #[test]
    fn expected_releases_use_local_days() {
        let evening = 10 * DAY_SECONDS + 23 * 3600;
        assert_eq!((local_day(evening, 0), local_day(evening, 2 * 3600), local_day(evening, -8 * 3600)), (10, 11, 10));
        assert_eq!(local_day(10 * DAY_SECONDS, -8 * 3600), 10, "only a date");
        let describe = |numbers: &[f64]| describe_chapters(&numbers.iter().map(|n| KnownChapter::Number(*n)).collect::<Vec<_>>());
        assert_eq!(describe(&[5.0, 7.0]), "2 chapters");
        assert_eq!(describe(&[5.0, 5.5, 6.0]), "Chapters 5 to 6");
    }
}
