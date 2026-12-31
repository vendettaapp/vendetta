//! Series whose sources didn't answer when they were last asked for new chapters.

use crate::all_sources::BUILT_IN;
use crate::failures::{RecoveryAction, describe_error};
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::sources::SourceLink;
use crate::sources::moved_pages::is_page_gone;
use crate::{CoreError, Result, TrackingStatus, Vendetta};

/// One reason why series couldn't be refreshed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RefreshProblem {
    pub source_name: String,
    pub reason: String,
    pub suggested_action: Option<RecoveryAction>,
    pub series: Vec<SeriesItem>,
}

#[uniffi::export]
impl Vendetta {
    /// The largest one first. Leaves out series in hidden and locked categories.
    pub fn refresh_problems(&self, tracker: String) -> Result<Vec<RefreshProblem>> {
        let failed = self.store.failed_checks()?;
        if failed.is_empty() {
            return Ok(vec![]);
        }
        let mut problems: Vec<RefreshProblem> = vec![];
        for entry in self.unrestricted_library(&tracker)? {
            // The sources aren't asked for the others anymore, so an old error would stay forever.
            let is_checked = |tracker: &str| entry.tracking.status.is_active() || tracker == BUILT_IN && matches!(entry.tracking.status, TrackingStatus::Planned | TrackingStatus::OnHold);
            let ids = std::iter::once(&entry.item.id).chain(&entry.other_ids).map(|id| self.resolve_series(tracker.clone(), id.clone()));
            let Some(check) = ids.into_iter().find_map(|id| failed.get(&id).filter(|_| is_checked(&id.0))) else { continue };
            let details = describe_error(check.error.clone());
            match problems.iter_mut().find(|p| p.source_name == check.source_name && p.reason == details.summary) {
                Some(problem) => problem.series.push(entry.item),
                None => problems.push(RefreshProblem {
                    source_name: check.source_name.clone(),
                    reason: details.summary,
                    suggested_action: details.suggested_action,
                    series: vec![entry.item],
                }),
            }
        }
        problems.sort_by_key(|p| std::cmp::Reverse(p.series.len()));
        Ok(problems)
    }
    /// The name of the preferred source of a series if it doesn't have the series anymore and no page there is certainly the new one, so that
    /// the user has to look for it.
    pub fn source_without_series(&self, tracker: String, series: String) -> Result<Option<String>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        Ok(self.store.failed_check(&tracker, &series)?.filter(|check| is_page_gone(&check.error)).map(|check| check.source_name))
    }
}

impl Vendetta {
    /// Without a connection nothing can be refreshed, which the app says already.
    pub(crate) fn note_failed_checks(&self, tracker: &str, failed: &[(&[SourceLink], &str)], error: &CoreError) {
        if error.is_offline() || *error == CoreError::Cancelled {
            return;
        }
        let name = |link: &SourceLink| if link.source_name.is_empty() { link.source.clone() } else { link.source_name.clone() };
        let named: Vec<_> = failed.iter().filter_map(|(links, series)| Some((*series, name(links.first()?)))).collect();
        let named: Vec<_> = named.iter().map(|(series, name)| (*series, name.as_str())).collect();
        self.log_unsaved_check(self.store.save_failed_checks(tracker, &named, error));
    }
    pub(crate) fn note_answered_check(&self, tracker: &str, series: &str) {
        self.log_unsaved_check(self.store.forget_failed_check(tracker, series));
    }
    /// The chapters are there, so this is no reason to fail.
    fn log_unsaved_check(&self, result: Result<()>) {
        if let Err(e) = result {
            self.platform.log_warning(LogArea::Sources, format!("The outcome of a check wasn't saved: {}", e.log_text()));
        }
    }
}
