//! Checks for updates of the installed sources in the background.

use crate::log::LogArea;
use crate::sources::{Extension, ExtensionChange, SourceBackend};
use crate::store::{is_within, now};
use crate::{Result, Vendetta};

const CHECKED_KEY: &str = "extensionsChecked";
const CHECK_INTERVAL_SECONDS: i64 = 24 * 3600;

#[uniffi::export]
impl Vendetta {
    /// The backend for new sources: this device if it can run extensions, otherwise a server.
    pub fn default_source_backend(&self) -> SourceBackend {
        if self.can_run_extensions() { SourceBackend::Device } else { SourceBackend::Server }
    }
    /// Returns the number of sources with an update. Fetches the repositories at most once a day, and installs the updates if the user has
    /// enabled that.
    pub async fn check_source_updates(&self) -> Result<u32> {
        let options = self.app_options()?;
        let backend = self.default_source_backend();
        if !options.checks_extension_updates || backend == SourceBackend::Server && !self.has_server(backend)? {
            return Ok(0);
        }
        let last_check = self.store.setting(CHECKED_KEY)?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        let is_due = !is_within(last_check, CHECK_INTERVAL_SECONDS);
        let extensions = self.extensions(backend, is_due).await?;
        if is_due {
            self.store.set_setting(CHECKED_KEY, Some(&now().to_string()))?;
        }
        let has_update = |e: &&Extension| e.is_installed && e.has_update;
        if !options.updates_extensions_automatically || !extensions.iter().any(|e| has_update(&e)) {
            return Ok(extensions.iter().filter(has_update).count() as u32);
        }
        for extension in extensions.iter().filter(has_update) {
            if let Err(e) = self.change_extension(backend, extension.id.clone(), ExtensionChange::Update).await {
                self.platform.log_problem(LogArea::Sources, format!("{} couldn't be updated: {}", extension.name, e.log_text()));
            }
        }
        Ok(self.extensions(backend, false).await?.iter().filter(has_update).count() as u32)
    }
}
