//! How well each source works, from everything that the app requests of it, and a test that asks for one page of each.

use std::time::Duration;

use crate::error::{Result, SourceFault};
use crate::failures::{ErrorDetails, describe_error};
use crate::store::SourceRecord;
use crate::t;
use crate::{CoreError, Vendetta};
use super::{ReadingSource, SourceBackend};

/// A source that usually takes longer to answer is called slow.
const SLOW_RESPONSE: Duration = Duration::from_secs(6);
/// Fewer requests say nothing about how often a source fails.
const MIN_COUNTED_REQUESTS: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum SourceState {
    /// Nothing was requested of it yet.
    Unknown,
    Working,
    Slow,
    /// Its website wants to check that the user is human.
    NeedsCheck,
    Failing,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceHealth {
    pub source: ReadingSource,
    pub state: SourceState,
    /// The state in a few words.
    pub label: String,
    /// More about it, such as "Usually answers within 2 seconds".
    pub details: Vec<String>,
    /// Why the last request failed.
    pub error: Option<ErrorDetails>,
}

fn describe_health(source: ReadingSource, record: Option<&SourceRecord>, problem: Option<CoreError>) -> SourceHealth {
    let state = match (&problem, record) {
        (Some(CoreError::Challenge { .. }), _) => SourceState::NeedsCheck,
        (Some(_), _) => SourceState::Failing,
        (None, Some(r)) if r.response_time.is_some_and(|time| time >= SLOW_RESPONSE) => SourceState::Slow,
        // Without an answer, only failures that were dismissed are known.
        (None, Some(r)) if r.response_time.is_some() => SourceState::Working,
        (None, _) => SourceState::Unknown,
    };
    let label = match state {
        SourceState::Unknown => t::health::UNKNOWN,
        SourceState::Working => t::health::WORKING,
        SourceState::Slow => t::health::SLOW,
        SourceState::NeedsCheck => t::health::NEEDS_CHECK,
        SourceState::Failing => t::health::FAILING,
    };
    let mut details = vec![];
    if let Some(record) = record {
        details.extend(record.response_time.map(|time| t::health::answers_within((time.as_millis() as u64).div_ceil(1000).max(1))));
        if record.failed_count > 0 && record.request_count >= MIN_COUNTED_REQUESTS {
            details.push(t::health::failed_requests(record.request_count.into(), record.failed_count));
        }
    }
    SourceHealth { source, state, label: label.get().to_owned(), details, error: problem.map(describe_error) }
}

#[uniffi::export]
impl Vendetta {
    /// The sources that the user has turned on, in the order of the settings, with how well they work.
    pub async fn source_health(&self, place: SourceBackend) -> Result<Vec<SourceHealth>> {
        let mut sources = self.reading_sources(place).await?;
        let reason_to_hide = self.source_visibility()?;
        sources.retain(|s| reason_to_hide(s).is_none());
        let pinned = self.app_options()?.pinned_sources;
        sources.sort_by_key(|s| !pinned.contains(&s.id));
        let (records, mut problems) = (self.store.source_records(place)?, self.store.source_errors(place)?);
        Ok(sources.into_iter().map(|s| {
            let (record, problem) = (records.get(&s.id), problems.remove(&s.id));
            describe_health(s, record, problem)
        }).collect())
    }
    /// Requests one page of the source and returns how well it works now. Only fails if that says nothing about the source, for instance because
    /// the device is offline. The apps test one source after the other.
    pub async fn test_source(&self, source: ReadingSource) -> Result<SourceHealth> {
        let problem = self.check_source(source.backend, source.id.clone()).await.err();
        match problem {
            Some(e) if !is_about_source(&e) => Err(e),
            problem => Ok(describe_health(source.clone(), self.store.source_records(source.backend)?.get(&source.id), problem)),
        }
    }
}

/// Whether testing the next source can still give another result.
fn is_about_source(error: &CoreError) -> bool {
    use SourceFault::*;
    match error {
        CoreError::Cancelled => false,
        CoreError::Source { fault, .. } => !matches!(fault, ServerUnreachable | ServerUntrusted | LocalNetworkDenied | ServerLoginFailed | NoServerConfigured),
        e => !e.is_offline(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn health_counts_everyday_use() {
        let core = Fixture::new().open();
        let source = ReadingSource { backend: SourceBackend::Device, id: "1".into(), name: "Some Source".into(), language: "en".into(), icon: None, has_settings: false, is_mature: false, has_latest: true };
        let health = |problem: Option<CoreError>| describe_health(source.clone(), core.store.source_records(SourceBackend::Device).unwrap().get("1"), problem);
        let request = |seconds: f64, has_failed: bool| core.store.record_request(SourceBackend::Device, "1", Duration::from_secs_f64(seconds), has_failed).unwrap();
        assert_eq!(health(None).state, SourceState::Unknown);
        request(30.0, true);
        assert_eq!(health(None).state, SourceState::Unknown, "how long a failure takes says nothing");
        for _ in 0..8 {
            request(0.4, false);
        }
        let working = health(None);
        assert_eq!((working.state, working.details.as_slice()), (SourceState::Working, ["Usually answers within 1 second".to_owned(), "1 of the last 9 requests failed".to_owned()].as_slice()));
        request(9.0, false);
        assert_eq!(health(None).state, SourceState::Working, "one slow answer is no rule");
        for _ in 0..8 {
            request(9.0, false);
        }
        assert_eq!(health(None).state, SourceState::Slow);
        for _ in 0..40 {
            request(1.0, false);
        }
        assert_eq!(health(None).details.len(), 1, "old failures are forgotten");
        assert_eq!(health(Some(CoreError::Challenge { url: "https://site.example".into() })).state, SourceState::NeedsCheck);
        assert_eq!(health(Some(CoreError::Http { status: 500 })).state, SourceState::Failing);
    }

    #[test]
    fn a_test_goes_on_after_a_broken_source() {
        assert!(!is_about_source(&CoreError::Network { reason: String::new(), is_offline: true }) && !is_about_source(&CoreError::source_fault(SourceFault::ServerUnreachable)));
        assert!(is_about_source(&CoreError::RateLimited { retry_after: 60 }) && is_about_source(&CoreError::source_fault(SourceFault::Unreachable)));
    }
}
