//! Finds new chapters for notifications.

use std::collections::HashMap;
use std::time::Instant;

use crate::all_sources::BUILT_IN;
use crate::library::days::{DAY_SECONDS, UtcOffsetChange, local_seconds};
use crate::library::due_checks::SeriesToCheck;
use crate::library::privacy::{Disclosure, Surface};
use crate::library::text_search::{NameKey, parse_number};
use crate::library::volumes::{KnownChapter, VolumeProgress};
use crate::log::LogArea;
use crate::store::{begin_action, is_within, now};
use crate::t;
use crate::{AppOptions, LibraryEntry, NotificationTime, Result, SeriesItem, Tracking, TrackingStatus, Vendetta};

/// How often the source of a series is checked.
const SOURCE_CHECK_INTERVAL_SECONDS: i64 = 3600;
/// The number of lines in a digest that can be read at a glance.
const DIGEST_LINES: usize = 6;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NewChapters {
    pub item: SeriesItem,
    /// The title of the series, unless it must not appear in notifications.
    pub title: String,
    /// A text such as "Chapters 54 to 56 are out".
    pub text: String,
    /// `None` if the title is left out or the user wants the cover blurred.
    pub cover: Option<String>,
    /// The chapter for the button that marks the new chapters as read, see `mark_notified_chapters_read`. `None` if older chapters are unread, because they
    /// would be marked as well.
    pub latest_chapter: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterNews {
    pub chapters: Vec<NewChapters>,
    /// All chapters in one notification, if the user wants a single one per day.
    pub digest: Option<NewsDigest>,
    /// The time to show the notifications, in seconds since 1970. `None` is right away.
    pub due_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NewsDigest {
    /// A text such as "News From 5 Series".
    pub title: String,
    /// A line for each series.
    pub text: String,
}

#[uniffi::export]
impl Vendetta {
    /// Fetches the library in the background and returns the chapters released since the library was last fetched or shown in the app.
    /// They are returned again until `mark_new_chapters_notified` is called, so that none is lost if the system ends the app in between.
    /// A tracker without an account has no library, but the user can follow authors there and save searches.
    pub async fn fetch_new_chapters(&self, tracker: String, offsets: Vec<UtcOffsetChange>) -> Result<ChapterNews> {
        let (started_at, start_time) = (Instant::now(), now());
        let result = self.find_new_chapters(tracker.clone(), offsets).await;
        let outcome = match &result {
            Ok(news) => format!("{} series with new ones", news.chapters.len()),
            Err(e) => e.log_text(),
        };
        let message = format!("Looked for new chapters on {tracker} for {} ms: {outcome}", started_at.elapsed().as_millis());
        if result.is_ok() { self.platform.log_note(LogArea::Notifications, message) } else { self.platform.log_warning(LogArea::Notifications, message) }
        self.save_check(&tracker, start_time, &result)?;
        result
    }
    /// Call this after the notifications were shown.
    pub fn mark_new_chapters_notified(&self, tracker: String) -> Result<()> {
        self.mark_notified_at(&tracker, now())
    }
    /// For systems that show scheduled notifications by themselves. Until `at`, checks return the same chapters again, along with newer ones.
    pub fn plan_notifications(&self, tracker: String, at: i64) -> Result<()> {
        self.store.set_setting(&format!("planned:{tracker}"), Some(&at.to_string()))
    }
    /// Call this after the scheduled notifications were canceled, because the user opened the app.
    pub fn forget_planned_notifications(&self) -> Result<()> {
        self.library_tracker_ids()?.iter().try_for_each(|t| self.store.set_setting(&format!("planned:{t}"), None))
    }
    /// Marks the chapters of a notification as read. The notification can be outdated, so progress is never lowered.
    pub async fn mark_notified_chapters_read(&self, tracker: String, series: String, up_to: String) -> Result<()> {
        let (owner, id) = self.resolve_series(tracker.clone(), series);
        let Some(entry) = self.store.entry(&owner, &id)? else { return Ok(()) };
        // Such as "v2 c5" where the numbers start again in every volume.
        let in_volume = entry.volumes.as_ref().and_then(|volumes| volumes.find_by_id(&up_to));
        let chapter = up_to.rsplit_once(" c").map_or(up_to.as_str(), |(_, number)| number).to_owned();
        let position = in_volume.map(|at| KnownChapter::InVolume(at.volume, at.chapter)).or(parse_number(Some(&chapter)).map(KnownChapter::Number));
        if entry.last_read_number() >= position.map(|at| entry.position(at)) {
            return Ok(());
        }
        let volume = in_volume.map(|at| at.volume.to_string()).or(entry.tracking.volume.clone());
        {
            let _action = begin_action()?;
            self.store.clear_unread_marks(&owner, &id, entry.previous_tracking.is_none())?;
            let progress = Tracking { chapter: Some(chapter), volume, ..entry.tracking };
            self.mark_unsupported_progress(&owner, &entry.item, &progress)?;
            self.save_tracking(owner.clone(), entry.item, Some(progress), false, |_| true)?;
        }
        self.sync(owner, false).await
    }
    /// The number of series with unread chapters for the badge on the app's icon, or 0 if the user turned it off.
    pub fn unread_series_count(&self, tracker: String) -> Result<u32> {
        if self.app_options()?.shows_badge { Ok(self.series_with_unread(&tracker)?.len() as u32) } else { Ok(0) }
    }
}

impl Vendetta {
    async fn find_new_chapters(&self, tracker: String, offsets: Vec<UtcOffsetChange>) -> Result<ChapterNews> {
        if let Some(at) = self.saved_time("planned", &tracker)?.filter(|at| *at <= now()) {
            self.mark_notified_at(&tracker, at)?;
        }
        // The apps call this for every tracker, so the built-in one only updates its own series.
        let is_built_in = tracker == BUILT_IN;
        // The error of an edit that can't be sent doesn't matter here.
        if is_built_in {
            self.update_chapters_of_series(false).await?;
        } else if self.store.account(&tracker)?.is_some() {
            self.sync_tracker(&tracker, true, false).await?;
        }
        // This is loaded after the fetch, because the user may have opened the library in the meantime.
        let notified = self.notified_chapters(&tracker)?;
        let only_caught_up = self.app_options()?.notifies_only_caught_up;
        let muted = self.series_without_chapter_notifications(&tracker)?;
        let chapter_counts = self.notification_chapter_counts(&tracker)?;
        let (mut new_chapters, rules, tracker_id) = (vec![], self.privacy_rules()?, tracker.clone());
        for entry in if is_built_in { self.with_display_details(&tracker, self.store.library(&tracker)?)? } else { self.library(tracker)? } {
            let Some((previous, latest)) = notified.get(&entry.item.id).map(|known| entry.position(*known)).zip(entry.latest_position()) else { continue };
            let last_read = entry.last_read_number().unwrap_or(0.0);
            if muted.contains(&entry.item.id) || !entry.tracking.status.is_active() || latest <= previous || latest <= last_read || only_caught_up && last_read < previous {
                continue;
            }
            let count = chapter_counts.get(&entry.item.id).copied();
            if count.is_some_and(|count| !is_due(count, last_read, previous, latest)) {
                continue;
            }
            new_chapters.push(match self.disclosure(&rules, Surface::Notification, &tracker_id, &entry.item) {
                Disclosure::Named { cover } => NewChapters {
                    title: entry.item.title.clone(),
                    text: news_text(&entry, if count.is_some() { last_read } else { previous.max(last_read) }, latest),
                    cover,
                    latest_chapter: match entry.volumes.as_ref().and_then(VolumeProgress::latest) {
                        Some(at) => Some(format!("v{} c{}", at.volume, at.chapter)),
                        None => entry.item.chapter.clone(),
                    }.filter(|_| last_read >= previous || count.is_some()),
                    item: entry.item,
                },
                Disclosure::Hidden | Disclosure::Unnamed => {
                    NewChapters { title: t::news::NEW_CHAPTER.get().to_owned(), text: t::news::IN_A_SERIES_THAT_YOURE_READING.get().to_owned(), cover: None, latest_chapter: None, item: entry.item }
                }
            });
        }
        new_chapters.sort_by_cached_key(|new| NameKey::of_title(&new.item.title));
        self.check_followed_authors(&tracker_id).await?;
        new_chapters.extend(self.unnotified_works(&tracker_id)?);
        let options = self.app_options()?;
        if options.notifies_new_chapters {
            self.check_saved_searches(&tracker_id).await?;
            if options.notifies_sequels {
                self.check_sequels(&tracker_id).await?;
            }
            new_chapters.extend(self.unnotified_series(&tracker_id)?);
        }
        let due_at = notification_time(&options, now(), &offsets, self.saved_time("told", &tracker_id)?);
        Ok(ChapterNews { digest: (options.notification_time == NotificationTime::Daily).then(|| digest(&new_chapters)).flatten(), due_at, chapters: new_chapters })
    }
    fn saved_time(&self, name: &str, tracker: &str) -> Result<Option<i64>> {
        Ok(self.store.setting(&format!("{name}:{tracker}"))?.and_then(|at| at.parse().ok()))
    }
    fn mark_notified_at(&self, tracker: &str, at: i64) -> Result<()> {
        self.mark_works_notified(tracker)?;
        self.mark_new_series_notified(tracker)?;
        self.mark_library_notified(tracker)?;
        self.store.set_setting(&format!("told:{tracker}"), Some(&at.to_string()))?;
        self.store.set_setting(&format!("planned:{tracker}"), None)
    }

    /// Checks linked sources for the latest chapter of series whose tracker doesn't have it.
    pub(crate) async fn check_linked_sources(&self, tracker: &str, is_seen: bool) -> Result<()> {
        let _guard = self.updating.lock().await;
        let (check_times, unchecked) = (self.store.source_check_times(tracker)?, self.unchecked_series(tracker)?);
        let mut due = vec![];
        for e in &self.store.cached_library(tracker)?.entries {
            let checked_at = check_times.get(&e.item.id).copied();
            let is_read = matches!(e.tracking.status, TrackingStatus::Reading | TrackingStatus::Rereading);
            if is_read && !unchecked.contains(&e.item.id) && (e.item.chapter.is_none() || checked_at.is_some()) && !is_within(checked_at.unwrap_or(0), SOURCE_CHECK_INTERVAL_SECONDS) {
                let links = self.store.source_links(tracker, &e.item.id)?;
                if !links.is_empty() {
                    due.push(SeriesToCheck { series: e.item.id.clone(), links, checked_at: checked_at.unwrap_or(0) });
                }
            }
        }
        if !is_seen {
            self.retain_due_series(&mut due)?;
        }
        if due.is_empty() {
            return Ok(());
        }
        due.sort_by_key(|s| s.checked_at);
        self.fetch_chapters_of_many(tracker, due.into_iter().map(|s| (s.links, s.series)).collect(), |series, lists| self.save_latest_source_chapter(tracker, series, lists)).await?;
        if is_seen { self.mark_library_notified(tracker) } else { Ok(()) }
    }

    /// The latest chapter of each series that the user saw or was notified about.
    pub(crate) fn notified_chapters(&self, tracker: &str) -> Result<HashMap<String, KnownChapter>> {
        let stored = self.store.setting(&format!("latest:{tracker}"))?;
        Ok(stored.and_then(|k| serde_json::from_str(&k).ok()).unwrap_or_default())
    }
    /// Saves the latest chapters of the library, so that no notification is shown for them.
    pub(crate) fn mark_library_notified(&self, tracker: &str) -> Result<()> {
        let (known, checks) = (self.notified_chapters(tracker)?, self.latest_checks(tracker)?);
        let latest: HashMap<_, _> = self.store.cached_library(tracker)?.entries.iter()
            .filter_map(|e| Some((e.item.id.clone(), seen_chapter(e, &known, &checks)?)))
            .collect();
        self.save_notified_chapters(tracker, &latest)
    }
    /// Like `mark_library_notified`, for a single series that the user opened.
    pub(crate) fn mark_series_notified(&self, tracker: &str, series: &str) -> Result<()> {
        let mut latest = self.notified_chapters(tracker)?;
        let checks = self.latest_checks(tracker)?;
        if let Some(newest) = self.store.entry(tracker, series)?.and_then(|e| seen_chapter(&e, &latest, &checks)) {
            latest.insert(series.to_owned(), newest);
            self.save_notified_chapters(tracker, &latest)?;
        }
        Ok(())
    }
    /// When the sources of each series were last asked for chapters.
    pub(crate) fn latest_checks(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        if tracker == BUILT_IN { self.store.chapter_check_times() } else { self.store.source_check_times(tracker) }
    }
    pub(crate) fn save_notified_chapters(&self, tracker: &str, latest: &HashMap<String, KnownChapter>) -> Result<()> {
        let text = serde_json::to_string(latest).map_err(crate::CoreError::internal)?;
        self.store.set_setting(&format!("latest:{tracker}"), Some(&text))
    }
}

/// The latest chapter to remember, so that only later ones are news. A series whose chapters are all locked has none, but its sources were asked.
fn seen_chapter(entry: &LibraryEntry, known: &HashMap<String, KnownChapter>, checks: &HashMap<String, i64>) -> Option<KnownChapter> {
    let id = &entry.item.id;
    let has_none = entry.item.chapter.is_none() && checks.get(id).is_some_and(|at| *at > 0);
    entry.latest_known().or_else(|| known.get(id).copied()).or(has_none.then_some(KnownChapter::Number(0.0)))
}

/// The time to notify about chapters that are found now, or `None` for right away.
fn notification_time(o: &AppOptions, now: i64, clock: &[UtcOffsetChange], notified_at: Option<i64>) -> Option<i64> {
    let time = local_seconds(clock, now).rem_euclid(DAY_SECONDS);
    let until = |hour: u32| (i64::from(hour) * 3600 - time).rem_euclid(DAY_SECONDS);
    let (from, end) = (until(o.quiet_from_hour), until(o.quiet_until_hour));
    match o.notification_time {
        _ if !o.notifies_new_chapters => None,
        NotificationTime::Always => None,
        // During the quiet hours, their end comes before their next start.
        NotificationTime::Quiet => (from != end && end != 0 && (end < from || from == 0)).then_some(now + end),
        NotificationTime::Daily => {
            let next = now + until(o.digest_hour);
            // This is the hour itself.
            let last = if next == now { now } else { next - DAY_SECONDS };
            notified_at.is_some_and(|notified_at| notified_at >= last).then_some(if next == now { now + DAY_SECONDS } else { next })
        }
    }
}

/// Series that must not be named are only counted.
fn digest(news: &[NewChapters]) -> Option<NewsDigest> {
    if news.len() < 2 {
        return None;
    }
    let mut lines: Vec<_> = news.iter().filter(|n| n.title == n.item.title).map(|n| format!("{} · {}", n.title, n.text)).collect();
    if lines.is_empty() {
        lines.push(t::news::IN_SERIES_THAT_YOURE_READING.get().to_owned());
    } else if news.len() > DIGEST_LINES {
        lines.truncate(DIGEST_LINES - 1);
        lines.push(t::news::others((news.len() - lines.len()) as u64));
    } else if lines.len() < news.len() {
        lines.push(t::news::others((news.len() - lines.len()) as u64));
    }
    Some(NewsDigest { title: t::news::from_series(news.len() as u64), text: lines.join("\n") })
}

/// Whether another `count` unread chapters were released since `previous`.
pub(crate) fn is_due(count: u32, last_read: f64, previous: f64, latest: f64) -> bool {
    let full = |newest: f64| ((newest - last_read).max(0.0) / f64::from(count.max(1))).floor();
    full(latest) > full(previous)
}

/// `previous` and `latest` are positions in the series.
fn news_text(entry: &LibraryEntry, previous: f64, latest: f64) -> String {
    let Some(newest) = entry.volumes.as_ref().and_then(VolumeProgress::latest) else { return new_chapters_text(previous, latest) };
    match (latest - previous) as u64 {
        ..=1 => t::news::in_volume_out(newest.chapter, newest.volume),
        count => t::news::up_to_volume(count, newest.chapter, newest.volume),
    }
}

/// The range of new chapters is only named for whole numbers, because it isn't known which chapters come before a fraction such as 54.5.
fn new_chapters_text(previous: f64, latest: f64) -> String {
    let first = previous.floor() + 1.0;
    if latest.fract() != 0.0 || first >= latest {
        return t::news::chapter_out(latest);
    }
    if first + 1.0 == latest { t::news::two_out(first, latest) } else { t::news::many_out(first, latest) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_wait_for_their_hour() {
        // The clock is two hours ahead.
        let clock = [UtcOffsetChange { starts_at: 0, offset_seconds: 7200 }];
        let at = |hour: i64| 100 * DAY_SECONDS + (hour - 2) * 3600;
        let o = |time| AppOptions { notifies_new_chapters: true, notification_time: time, ..AppOptions::default() };
        let quiet = o(NotificationTime::Quiet);
        assert_eq!(notification_time(&o(NotificationTime::Always), at(3), &clock, None), None);
        for (hour, end) in [(21, None), (22, Some(at(32))), (23, Some(at(32))), (24, Some(at(32))), (31, Some(at(32))), (32, None), (40, None)] {
            assert_eq!(notification_time(&quiet, at(hour), &clock, None), end, "{hour}");
        }
        // By day, for those who work at night. And no hours at all.
        let by_day = AppOptions { quiet_from_hour: 9, quiet_until_hour: 17, ..quiet.clone() };
        assert_eq!([8, 9, 16, 17].map(|h| notification_time(&by_day, at(h), &clock, None).is_some()), [false, true, true, false]);
        assert_eq!(notification_time(&AppOptions { quiet_from_hour: 8, ..quiet.clone() }, at(8), &clock, None), None);
        assert_eq!(notification_time(&AppOptions { notifies_new_chapters: false, ..quiet }, at(23), &clock, None), None);

        let daily = o(NotificationTime::Daily);
        assert_eq!(notification_time(&daily, at(12), &clock, Some(at(-6))), Some(at(18)), "told at 18:00 yesterday");
        assert_eq!(notification_time(&daily, at(12), &clock, Some(at(-7))), None, "yesterday's is still missing");
        assert_eq!(notification_time(&daily, at(18), &clock, Some(at(-6))), None);
        assert_eq!(notification_time(&daily, at(20), &clock, Some(at(18))), Some(at(42)));
    }

    #[test]
    fn a_digest_names_what_may_be_named() {
        let new = |id: usize, is_named: bool| {
            let item = SeriesItem { id: id.to_string(), title: format!("Series {id}"), ..SeriesItem::default() };
            NewChapters { title: if is_named { item.title.clone() } else { "New Chapter".into() }, text: "Chapter 2 is out".into(), cover: None, latest_chapter: None, item }
        };
        let of = |named: usize, all: usize| digest(&(0..all).map(|i| new(i, i < named)).collect::<Vec<_>>());
        assert_eq!(of(1, 1), None, "one says more by itself");
        assert_eq!(of(2, 2).unwrap(), NewsDigest { title: "News From 2 Series".into(), text: "Series 0 · Chapter 2 is out\nSeries 1 · Chapter 2 is out".into() });
        assert_eq!(of(1, 2).unwrap().text, "Series 0 · Chapter 2 is out\n1 more");
        assert_eq!(of(0, 3).unwrap().text, "In series that you're reading");
        let many = of(9, 9).unwrap().text;
        assert_eq!((many.lines().count(), many.lines().last()), (DIGEST_LINES, Some("4 more")));
        assert_eq!(of(6, 6).unwrap().text.lines().count(), 6);
    }

    #[test]
    fn some_series_wait_for_several_chapters() {
        assert_eq!([54.0, 57.0, 58.0].map(|now| is_due(5, 53.0, 53.0, now)), [false, false, true]);
        assert!(!is_due(5, 53.0, 58.0, 60.0) && is_due(5, 53.0, 60.0, 63.0), "and for as many again");
        assert!(!is_due(5, 57.0, 57.0, 58.0), "what was read doesn't count");
        assert!(is_due(5, 53.0, 20.0, 58.0));
    }

    #[test]
    fn new_chapter_text_names_the_range() {
        assert_eq!(new_chapters_text(53.0, 54.0), "Chapter 54 is out");
        assert_eq!(new_chapters_text(53.0, 56.0), "Chapters 54 to 56 are out");
        assert_eq!(new_chapters_text(53.0, 55.0), "Chapters 54 and 55 are out");
        assert_eq!(new_chapters_text(53.5, 54.0), "Chapter 54 is out");
        assert_eq!(new_chapters_text(53.0, 54.5), "Chapter 54.5 is out");
    }
}
