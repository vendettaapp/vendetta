//! Newer versions of what is installed, looked for without being asked.

use crate::sources::{Extension, ExtensionChange, SourcePlace};
use crate::store::now;
use crate::{Result, Vendetta};

const CHECKED: &str = "extensionsChecked";
const DAY: i64 = 24 * 3600;

#[uniffi::export]
impl Vendetta {
    /// Where sources run unless the reader says otherwise: here if the app can, or else on a server.
    pub fn default_source_place(&self) -> SourcePlace {
        if self.runs_extensions() { SourcePlace::Device } else { SourcePlace::Server }
    }
    /// How many have a newer version. Asks the repositories at most once a day, and installs them if the reader wants that.
    pub async fn check_source_updates(&self) -> Result<u32> {
        let options = self.app_options()?;
        let place = self.default_source_place();
        if !options.checks_extensions || place == SourcePlace::Server && self.source_server(place)?.is_none() {
            return Ok(0);
        }
        let checked = self.store.setting(CHECKED)?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        let is_due = now() - checked >= DAY;
        let known = self.extensions(place, is_due).await?;
        if is_due {
            self.store.set_setting(CHECKED, Some(&now().to_string()))?;
        }
        let has_update = |e: &&Extension| e.installed && e.has_update;
        if !options.updates_extensions || !known.iter().any(|e| has_update(&e)) {
            return Ok(known.iter().filter(has_update).count() as u32);
        }
        for one in known.iter().filter(has_update) {
            if let Err(e) = self.change_extension(place, one.id.clone(), ExtensionChange::Update).await {
                self.platform.log(format!("couldn't update {}: {e}", one.name));
            }
        }
        Ok(self.extensions(place, false).await?.iter().filter(has_update).count() as u32)
    }
}
