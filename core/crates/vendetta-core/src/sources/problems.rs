//! Records which sources fail, so that the app can list them in one place.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::SourceFault;
use crate::log::LogArea;
use crate::sources::catalog::{FilterChange, SourceListing, SourceFilter, SourceDetails};
use crate::failures::{ErrorDetails, describe_error, fault_for_status};
use crate::net::Platform;
use crate::store::{Store, now};
use super::*;

const PROBLEMS_KEY: &str = "source-problems";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct StoredProblem {
    error: CoreError,
    since: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceProblem {
    pub backend: SourceBackend,
    /// The source's id.
    pub source: String,
    pub name: String,
    pub error: ErrorDetails,
    /// Seconds since 1970. `None` for a source that is no longer installed.
    pub failing_since: Option<i64>,
    pub is_missing: bool,
    /// The number of series that are linked to the source.
    pub series_count: u32,
}

fn problem_key(backend: SourceBackend, source: &str) -> String {
    format!("{} {source}", backend.stored_name())
}

impl Store {
    fn stored_problems(&self) -> Result<BTreeMap<String, StoredProblem>> {
        Ok(self.setting(PROBLEMS_KEY)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    /// Saves the error of a source, or removes it if `error` is `None`.
    fn record_problem(&self, backend: SourceBackend, source: &str, error: Option<CoreError>) -> Result<()> {
        let (mut problems, key) = (self.stored_problems()?, problem_key(backend, source));
        let previous = problems.get(&key);
        match error {
            None if previous.is_none() => return Ok(()),
            None => drop(problems.remove(&key)),
            Some(error) if previous.is_some_and(|k| k.error == error) => return Ok(()),
            Some(error) => {
                let since = previous.map_or_else(now, |k| k.since);
                problems.insert(key, StoredProblem { error, since });
            }
        }
        self.set_setting(PROBLEMS_KEY, Some(&serde_json::to_string(&problems).map_err(CoreError::internal)?))
    }
}

/// Whether an error is caused by the source, and not by the connection or the user.
fn is_source_failure(backend: SourceBackend, error: &CoreError) -> bool {
    use SourceFault::*;
    match error {
        _ if backend == SourceBackend::LocalFiles => false,
        CoreError::Source { fault, .. } => match fault {
            Unreachable | Forbidden | LoginRequired | Outdated | NoPages | Other => true,
            // A removed series doesn't affect the others, and an unreachable server affects all of its sources.
            NotFound | Blocked | TooLarge | NotInstalled | ServerUnreachable | LocalNetworkDenied | ServerLoginFailed | NoServerConfigured => false,
        },
        CoreError::Http { .. } | CoreError::Challenge { .. } | CoreError::Plugin { .. } | CoreError::Internal { .. } => true,
        _ => false,
    }
}

/// Adds the backend to an error.
pub(crate) fn with_backend(backend: SourceBackend, e: CoreError) -> CoreError {
    let is_server = matches!(backend, SourceBackend::Server | SourceBackend::MediaServer);
    let (fault, reason) = match e {
        CoreError::Network { reason, is_offline: false } => (if is_server { SourceFault::ServerUnreachable } else { SourceFault::Unreachable }, reason),
        CoreError::Http { status } => (if is_server && status >= 500 { SourceFault::ServerUnreachable } else { fault_for_status(status) }, format!("status {status}")),
        CoreError::Source { fault, failed_source: None, reason } => {
            return CoreError::Source { fault, failed_source: Some(FailedSource { backend, id: String::new(), name: String::new(), site: None }), reason };
        }
        other => return other,
    };
    CoreError::Source { fault, failed_source: Some(FailedSource { backend, id: String::new(), name: String::new(), site: None }), reason: Some(reason) }
}
/// Adds the backend, the source and, if the user can do something there, its website to an error. `name` is used if the source is no longer
/// installed.
pub(crate) async fn with_failed_source(provider: &dyn SourceProvider, backend: SourceBackend, source: &str, name: Option<&str>, e: CoreError) -> CoreError {
    let (fault, failed_source, reason) = match with_backend(backend, e) {
        CoreError::Source { fault, failed_source: Some(failed_source), reason } if failed_source.id.is_empty() => (fault, failed_source, reason),
        other => return other,
    };
    let is_about_server = matches!(fault, SourceFault::ServerUnreachable | SourceFault::LocalNetworkDenied | SourceFault::ServerLoginFailed | SourceFault::NoServerConfigured);
    let installed = if is_about_server { None } else { provider.sources().await.ok().and_then(|all| all.into_iter().find(|s| s.id == source)) };
    let site = match fault {
        SourceFault::LoginRequired | SourceFault::Forbidden => provider.website_url(source).await.ok().flatten().filter(|s| s.starts_with("http")),
        _ => None,
    };
    let name = installed.map(|s| s.name).or(name.map(str::to_owned)).unwrap_or_default();
    CoreError::Source { fault, failed_source: Some(FailedSource { id: source.to_owned(), name, site, ..failed_source }), reason }
}

/// Forwards all calls to another provider, and records which sources fail.
pub(crate) struct MonitoredProvider {
    pub provider: Arc<dyn SourceProvider>,
    pub backend: SourceBackend,
    pub store: Arc<Store>,
    pub platform: Arc<dyn Platform>,
}
impl MonitoredProvider {
    /// Adds the source to an error and logs it, without recording a problem.
    async fn with_context<T>(&self, source: &str, name: Option<&str>, result: Result<T>) -> Result<T> {
        let Err(e) = result else { return result };
        let e = with_failed_source(self.provider.as_ref(), self.backend, source, name, e).await;
        if e != CoreError::Cancelled {
            self.platform.log_warning(LogArea::Sources, format!("A source failed: {}", e.log_text()));
        }
        Err(e)
    }
    /// Like `with_context`, and also records whether the source works.
    async fn record_outcome<T>(&self, source: &str, name: Option<&str>, result: Result<T>) -> Result<T> {
        let result = self.with_context(source, name, result).await;
        match &result {
            Ok(_) => self.store.record_problem(self.backend, source, None)?,
            Err(e) if is_source_failure(self.backend, e) => self.store.record_problem(self.backend, source, Some(e.clone()))?,
            Err(_) => {}
        }
        result
    }
    /// Lists of series always exist, so a missing one means that the source has an outdated url.
    fn map_missing_listing<T>(result: Result<T>) -> Result<T> {
        result.map_err(|e| match e {
            CoreError::Source { fault: SourceFault::NotFound, failed_source: at, reason } => CoreError::Source { fault: SourceFault::Outdated, failed_source: at, reason },
            other => other,
        })
    }
}

#[async_trait::async_trait]
impl SourceProvider for MonitoredProvider {
    async fn check_connection(&self) -> Result<()> {
        self.provider.check_connection().await.map_err(|e| with_backend(self.backend, e))
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        self.provider.sources().await.map_err(|e| with_backend(self.backend, e))
    }
    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        self.provider.extensions(refresh).await.map_err(|e| with_backend(self.backend, e))
    }
    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()> {
        self.provider.change_extension(id, change).await.map_err(|e| with_backend(self.backend, e))
    }
    fn extension_providing(&self, source: &str) -> Result<Option<String>> {
        self.provider.extension_providing(source)
    }
    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        self.provider.repositories().await.map_err(|e| with_backend(self.backend, e))
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        self.provider.add_repository(url).await.map_err(|e| with_backend(self.backend, e))
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        self.provider.remove_repository(url).await.map_err(|e| with_backend(self.backend, e))
    }
    async fn fetch_settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        self.with_context(source, None, self.provider.fetch_settings(source).await).await
    }
    async fn change_setting(&self, source: &str, position: u32, value: SourceSettingValue) -> Result<Vec<SourceSetting>> {
        self.with_context(source, None, self.provider.change_setting(source, position, value).await).await
    }
    async fn search_with_filters(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        self.record_outcome(source, None, Self::map_missing_listing(self.provider.search_with_filters(source, query, filters, page).await)).await
    }
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        self.record_outcome(source, None, Self::map_missing_listing(self.provider.fetch_listing(source, listing, page).await)).await
    }
    async fn fetch_filters(&self, source: &str) -> Result<Vec<SourceFilter>> {
        self.with_context(source, None, self.provider.fetch_filters(source).await).await
    }
    async fn website_url(&self, source: &str) -> Result<Option<String>> {
        self.provider.website_url(source).await
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        self.with_context(&link.source, Some(&link.source_name), self.provider.fetch_details(link).await).await
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        self.record_outcome(&link.source, Some(&link.source_name), self.provider.fetch_chapters(link).await).await
    }
    async fn fetch_pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        self.record_outcome(source, None, self.provider.fetch_pages(source, chapter).await).await
    }
    async fn chapter_url(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        self.provider.chapter_url(link, chapter).await
    }
    async fn fetch_progress(&self, link: &SourceLink) -> Result<HashMap<String, RemoteProgress>> {
        self.provider.fetch_progress(link).await
    }
    async fn save_progress(&self, link: &SourceLink, chapter: &SourceChapter, progress: &RemoteProgress) -> Result<()> {
        self.provider.save_progress(link, chapter, progress).await
    }
}

#[uniffi::export]
impl Vendetta {
    /// The sources whose last request failed, and those that series are linked to but that are no longer installed. Those with the most linked
    /// series come first.
    pub async fn source_problems(&self, place: SourceBackend) -> Result<Vec<SourceProblem>> {
        let sources = self.reading_sources(place).await?;
        let mut linked: HashMap<String, (String, u32)> = HashMap::new();
        for tracker in self.library_tracker_ids()? {
            for (_, link) in self.store.all_source_links(&tracker)?.into_iter().filter(|(_, l)| l.backend == place) {
                let count = linked.entry(link.source).or_default();
                *count = (if count.0.is_empty() { link.source_name } else { std::mem::take(&mut count.0) }, count.1 + 1);
            }
        }
        let stored = self.store.stored_problems()?;
        let hidden = self.app_options()?.hidden_sources;
        let mut problems: Vec<_> = sources.iter().filter(|s| !hidden.contains(&s.id)).filter_map(|s| {
            let problem = stored.get(&problem_key(place, &s.id))?;
            Some(SourceProblem {
                backend: place, source: s.id.clone(), name: s.name.clone(), error: describe_error(problem.error.clone()), failing_since: Some(problem.since), is_missing: false,
                series_count: linked.get(&s.id).map_or(0, |l| l.1),
            })
        }).collect();
        problems.extend(linked.into_iter().filter(|(id, _)| !sources.iter().any(|s| s.id == *id)).map(|(source, (name, series))| {
            let failed_source = FailedSource { backend: place, id: source.clone(), name: name.clone(), site: None };
            let error = describe_error(CoreError::Source { fault: SourceFault::NotInstalled, failed_source: Some(failed_source), reason: None });
            SourceProblem { backend: place, name: if name.is_empty() { source.clone() } else { name }, source, error, failing_since: None, is_missing: true, series_count: series }
        }));
        problems.sort_by(|a, b| b.series_count.cmp(&a.series_count).then_with(|| a.name.cmp(&b.name)));
        Ok(problems)
    }
    /// The website of a source, where the user can sign in.
    pub async fn source_website(&self, place: SourceBackend, source: String) -> Result<Option<String>> {
        self.provider(place)?.website_url(&source).await
    }
    /// Sends a small request to the source to see whether it works, and records the result.
    pub async fn check_source(&self, place: SourceBackend, source: String) -> Result<()> {
        self.provider(place)?.search(&source, "", 1).await.map(drop)
    }
    /// Removes a problem from the list until the source fails again.
    pub fn dismiss_source_problem(&self, place: SourceBackend, source: String) -> Result<()> {
        self.store.record_problem(place, &source, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn problems_are_cleared_by_success() {
        let core = Fixture::new().open();
        let record = |fault: Option<SourceFault>| core.store.record_problem(SourceBackend::Device, "1", fault.map(CoreError::source_fault)).unwrap();
        record(Some(SourceFault::Unreachable));
        record(Some(SourceFault::Unreachable));
        core.store.record_problem(SourceBackend::Server, "1", Some(CoreError::source_fault(SourceFault::Other))).unwrap();
        assert_eq!(core.store.stored_problems().unwrap().keys().collect::<Vec<_>>(), ["device 1", "server 1"]);
        record(None);
        assert_eq!(core.store.stored_problems().unwrap().keys().collect::<Vec<_>>(), ["server 1"]);
    }

    #[test]
    fn only_source_failures_are_recorded() {
        let network = |offline| CoreError::Network { reason: String::new(), is_offline: offline };
        let is_recorded = |place, e| is_source_failure(place, &with_backend(place, e));
        assert!(!is_recorded(SourceBackend::Device, network(true)) && is_recorded(SourceBackend::Device, network(false)));
        assert!(!is_recorded(SourceBackend::Server, network(false)) && !is_recorded(SourceBackend::MediaServer, CoreError::Http { status: 502 }));
        assert!(!is_recorded(SourceBackend::Device, CoreError::Cancelled) && !is_recorded(SourceBackend::Device, CoreError::Http { status: 404 }));
        assert!(is_recorded(SourceBackend::Device, CoreError::Http { status: 403 }));
        assert_eq!(MonitoredProvider::map_missing_listing::<()>(Err(CoreError::source_fault(SourceFault::NotFound))), Err(CoreError::source_fault(SourceFault::Outdated)));
    }
}
