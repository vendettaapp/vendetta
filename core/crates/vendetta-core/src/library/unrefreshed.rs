//! Series whose sources didn't answer when they were last asked for new chapters.

use std::collections::HashMap;

use crate::failures::{RecoveryAction, describe_error};
use crate::jobs::lock;
use crate::model::SeriesItem;
use crate::sources::SourceLink;
use crate::{CoreError, Result, Vendetta};

/// By tracker and series, the name of the source and what went wrong.
pub(crate) type FailedChecks = HashMap<(String, String), (String, CoreError)>;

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
    /// The largest one first. Leaves out series in hidden and locked categories. Only knows about checks since the app started.
    pub fn refresh_problems(&self, tracker: String) -> Result<Vec<RefreshProblem>> {
        let failed = lock(&self.failed_checks).clone();
        if failed.is_empty() {
            return Ok(vec![]);
        }
        let mut problems: Vec<RefreshProblem> = vec![];
        for entry in self.unrestricted_library(&tracker)? {
            let ids = std::iter::once(&entry.item.id).chain(&entry.other_ids).map(|id| self.resolve_series(tracker.clone(), id.clone()));
            let Some((source_name, error)) = ids.into_iter().find_map(|id| failed.get(&id)) else { continue };
            let details = describe_error(error.clone());
            match problems.iter_mut().find(|p| p.source_name == *source_name && p.reason == details.summary) {
                Some(problem) => problem.series.push(entry.item),
                None => problems.push(RefreshProblem {
                    source_name: source_name.clone(),
                    reason: details.summary,
                    suggested_action: details.suggested_action,
                    series: vec![entry.item],
                }),
            }
        }
        problems.sort_by_key(|p| std::cmp::Reverse(p.series.len()));
        Ok(problems)
    }
}

impl Vendetta {
    /// Without a connection nothing can be refreshed, which the app says already.
    pub(crate) fn note_failed_check(&self, tracker: &str, series: &str, links: &[SourceLink], error: &CoreError) {
        let Some(link) = links.first().filter(|_| !matches!(error, CoreError::Network { is_offline: true, .. })) else { return };
        let name = if link.source_name.is_empty() { link.source.clone() } else { link.source_name.clone() };
        lock(&self.failed_checks).insert((tracker.to_owned(), series.to_owned()), (name, error.clone()));
    }
    pub(crate) fn note_answered_check(&self, tracker: &str, series: &str) {
        lock(&self.failed_checks).remove(&(tracker.to_owned(), series.to_owned()));
    }
}
