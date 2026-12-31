//! Explains to the user why no notification came for a series.

use crate::all_sources::BUILT_IN;
use crate::failures::describe_error;
use crate::library::new_chapters::is_due;
use crate::library::volumes::VolumeProgress;
use crate::t;
use crate::{Result, Vendetta};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotificationStatus {
    /// A sentence such as "You turned off notifications for this series."
    pub text: String,
    /// When its source or tracker last answered, in seconds since 1970.
    pub checked_at: Option<i64>,
}

#[uniffi::export]
impl Vendetta {
    /// Why the user got no notification for the series. The reasons are in the order in which `fetch_new_chapters` would stop at them.
    pub fn notification_status(&self, tracker: String, series: String) -> Result<NotificationStatus> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let checked_at = self.last_check_time(&tracker, &series)?;
        Ok(NotificationStatus { text: self.explain_silence(&tracker, &series)?, checked_at })
    }
}

impl Vendetta {
    fn last_check_time(&self, tracker: &str, series: &str) -> Result<Option<i64>> {
        if tracker == BUILT_IN {
            return Ok(self.store.chapter_check_times()?.remove(series));
        }
        // Only series without a chapter from the tracker have a check of their own.
        Ok(self.store.source_check_times(tracker)?.remove(series).filter(|at| *at > 0).or(self.last_sync_time(tracker)?))
    }
    fn explain_silence(&self, tracker: &str, series: &str) -> Result<String> {
        let options = self.app_options()?;
        if !options.notifies_new_chapters {
            return Ok(t::activity::WHY_OFF.get().to_owned());
        }
        // The list also has the latest chapters of linked sources, unlike the stored entry.
        let entries = if tracker == BUILT_IN { self.with_display_details(tracker, self.store.library(tracker)?)? } else { self.library(tracker.to_owned())? };
        let Some(entry) = entries.into_iter().find(|e| e.item.id == series).filter(|e| e.tracking.status.is_active()) else {
            return Ok(t::activity::WHY_NOT_READING.get().to_owned());
        };
        if self.series_without_chapter_notifications(tracker)?.contains(series) || self.unchecked_series(tracker)?.contains(series) {
            let is_muted = self.store.series_options(tracker, series)?.is_muted;
            return Ok(if is_muted { t::activity::WHY_MUTED } else { t::activity::WHY_CATEGORY }.get().to_owned());
        }
        if let Some(check) = self.store.failed_check(tracker, series)? {
            return Ok(t::activity::why_failed(describe_error(check.error).summary));
        }
        let in_volume = entry.volumes.as_ref().and_then(VolumeProgress::latest);
        let label = in_volume.map(|at| at.chapter.to_string()).or(entry.item.chapter.clone());
        let Some((label, latest)) = label.zip(entry.latest_position()) else {
            return Ok(t::activity::WHY_UNKNOWN.get().to_owned());
        };
        let last_read = entry.last_read_number().unwrap_or(0.0);
        let notified = self.notified_chapters(tracker)?.get(series).map_or(latest, |known| entry.position(*known));
        if options.notifies_only_caught_up && last_read < notified {
            return Ok(t::activity::WHY_BEHIND.get().to_owned());
        }
        let count = self.store.series_options(tracker, series)?.notify_after_count;
        Ok(match count {
            1.. if latest > last_read && !is_due(count, last_read, notified, latest) => t::activity::why_waits(count.into()),
            _ if latest > notified && latest > last_read => in_volume.map_or_else(|| t::activity::why_pending(&label), |at| t::activity::why_pending_in_volume(at.chapter, at.volume)),
            _ => in_volume.map_or_else(|| t::activity::why_nothing_new(&label), |at| t::activity::why_nothing_new_in_volume(at.chapter, at.volume)),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::Fixture;
    use crate::{AppOptions, CoreError, SeriesItem, SeriesOptions, Tracking, TrackingStatus};

    #[test]
    fn each_reason_for_silence_is_named() {
        let core = Fixture::with("export default { page: () => ({ sections: [] }) }").open();
        let text = || core.notification_status("test".into(), "a".into()).unwrap().text;
        let options = |change: &dyn Fn(&mut AppOptions)| {
            let mut o = AppOptions { notifies_new_chapters: true, ..Default::default() };
            change(&mut o);
            core.set_app_options(o).unwrap();
        };
        let save = |status, newest: Option<&str>, read: &str| {
            let item = SeriesItem { id: "a".into(), title: "A".into(), chapter: newest.map(Into::into), ..Default::default() };
            core.store.save_edit("test", item.clone(), Some(Tracking { chapter: Some(read.into()), status, ..Default::default() })).unwrap();
            core.store.update_item("test", item).unwrap();
        };
        options(&|o| o.notifies_new_chapters = false);
        assert_eq!(text(), "Notifications for new chapters are turned off in the settings.");
        options(&|_| {});
        assert_eq!(text(), "You only get notifications for series that you're reading.");
        save(TrackingStatus::Planned, None, "3");
        assert_eq!(text(), "You only get notifications for series that you're reading.");
        save(TrackingStatus::Reading, None, "3");
        assert_eq!(text(), "The newest chapter isn't known. Linking a source helps.");
        save(TrackingStatus::Reading, Some("9"), "9");
        core.mark_library_notified("test").unwrap();
        assert!(text().starts_with("Nothing newer than chapter 9 was found."));
        save(TrackingStatus::Reading, Some("10"), "9");
        assert!(text().starts_with("Chapter 10 is new."));
        core.set_series_options("test".into(), "a".into(), SeriesOptions { notify_after_count: 3, ..Default::default() }).unwrap();
        assert!(text().starts_with("You only want a notification after 3 new chapters"));
        save(TrackingStatus::Reading, Some("10"), "2");
        options(&|o| o.notifies_only_caught_up = true);
        assert!(text().starts_with("You aren't caught up"));
        core.store.save_failed_checks("test", &[("a", "Some Source")], &CoreError::Http { status: 500 }).unwrap();
        assert!(text().starts_with("The last check didn't work"));
        core.set_series_options("test".into(), "a".into(), SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
        assert_eq!(text(), "You turned off notifications for this series.");
    }
}
