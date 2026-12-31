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
        if self.has_device_sources() { SourceBackend::Device } else { SourceBackend::Server }
    }
    /// Returns the number of sources with an update. Fetches the repositories at most once a day, and installs the updates if the user has
    /// enabled that.
    pub async fn check_source_updates(&self) -> Result<u32> {
        let options = self.app_options()?;
        let backend = self.default_source_backend();
        if !options.checks_extension_updates || backend == SourceBackend::Server && !self.has_server(backend)? {
            return Ok(0);
        }
        // This device refreshes each repository that is older than a day by itself, and one that fails doesn't stop the others.
        let last_check = self.store.setting(CHECKED_KEY)?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        let is_server_due = backend == SourceBackend::Server && !is_within(last_check, CHECK_INTERVAL_SECONDS);
        let extensions = self.extensions(backend, is_server_due).await?;
        if is_server_due {
            self.store.set_setting(CHECKED_KEY, Some(&now().to_string()))?;
        }
        let has_update = |e: &&Extension| e.is_installed && e.has_update;
        if !options.updates_extensions_automatically {
            return Ok(extensions.iter().filter(has_update).count() as u32);
        }
        let mut left_count = 0;
        for extension in extensions.iter().filter(has_update) {
            if let Err(e) = self.change_extension(backend, extension.id.clone(), ExtensionChange::Update).await {
                self.platform.log_problem(LogArea::Sources, format!("{} couldn't be updated: {}", extension.name, e.log_text()));
                left_count += 1;
            }
        }
        Ok(left_count)
    }
}
