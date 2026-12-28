//! The installed trackers and calls to their plugins.

pub(crate) mod links;
pub(crate) mod auth;
pub(crate) mod differences;
pub(crate) mod install;
pub(crate) mod manifest;
pub(crate) mod linked_trackers;
pub(crate) mod plugin;
pub(crate) mod repositories;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_lock::OnceCell;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::browse::{followed_authors, page_layout, search_history, section_code, viewed};
use crate::library::order::manual_order_key;
use crate::library::shelf_list::last_shelf_key;
use crate::library::tidying::distinct_key;
use crate::net::PluginHttpClient;
use crate::settings::{day_or_night_theme_key, theme_key};
use crate::texts::{self, t};
use crate::{CoreError, Result, Vendetta};
use self::auth::Session;
use self::manifest::*;
use self::plugin::{Environment, Plugin, PluginSettings};

/// The plugins that are running, including the code of custom sections. Callers that need a plugin which is still starting wait for it,
/// without blocking others.
#[derive(Default)]
pub(crate) struct RunningPlugins(Mutex<Vec<(String, PluginCell)>>);
type PluginCell = Arc<OnceCell<Arc<Plugin>>>;
impl RunningPlugins {
    /// How many sections with custom code stay loaded. Each has a thread, and every change to the code starts another.
    const MAX_SECTION_PLUGINS: usize = 8;

    pub(crate) async fn get(&self, key: &str, start: impl Future<Output = Result<Plugin>>) -> Result<Arc<Plugin>> {
        self.take_or_create(key, None).get_or_try_init(|| async { start.await.map(Arc::new) }).await.cloned()
    }
    pub(crate) fn put(&self, key: &str, plugin: Arc<Plugin>) {
        self.take_or_create(key, Some(Arc::new(plugin.into())));
    }
    /// Returns the plugin and moves it to the end of the list, so that the least recently used one is first.
    fn take_or_create(&self, key: &str, replacement: Option<PluginCell>) -> PluginCell {
        let mut plugins = self.0.lock().unwrap();
        let existing = plugins.iter().position(|(k, _)| k == key).map(|index| plugins.remove(index).1).filter(|p| !p.get().is_some_and(|p| p.has_ended()));
        let plugin = replacement.or(existing).unwrap_or_default();
        plugins.push((key.to_owned(), plugin.clone()));
        // A caller that still uses a removed plugin keeps it until it is done. Trackers are never removed, because only one session of each
        // may refresh the login.
        let section_plugins: Vec<_> = (0..plugins.len()).filter(|&index| section_code::is_code(&plugins[index].0)).collect();
        if section_plugins.len() > Self::MAX_SECTION_PLUGINS {
            plugins.remove(section_plugins[0]);
        }
        plugin
    }
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    /// Stops a tracker's plugin and the code of its sections. The next call starts them again.
    pub(crate) fn stop(&self, key: &str) {
        let section_prefix = section_code::plugin_key(key);
        self.0.lock().unwrap().retain(|(k, _)| k != key && !k.starts_with(&section_prefix));
    }
}

pub(crate) fn path_if_exists(path: PathBuf) -> Option<String> {
    path.exists().then(|| path.to_string_lossy().into_owned())
}

fn tracker_settings_key(tracker: &str) -> String {
    format!("own:{tracker}")
}
/// The keys of all settings of one tracker, without its login.
pub(crate) fn setting_keys(tracker: &str) -> [String; 9] {
    [theme_key(tracker), day_or_night_theme_key(tracker, false), day_or_night_theme_key(tracker, true), search_history::key(tracker), page_layout::key(tracker), followed_authors::key(tracker), tracker_settings_key(tracker), manual_order_key(tracker), distinct_key(tracker)]
}

#[uniffi::export]
impl Vendetta {
    pub fn trackers(&self) -> Result<Vec<Tracker>> {
        let mut trackers = vec![];
        for (_, manifest) in self.installed_plugins(PluginKind::Tracker)? {
            trackers.push(self.tracker_info(manifest)?);
        }
        trackers.push(self.built_in_tracker()?);
        Ok(trackers)
    }

    /// Signs out and removes the tracker with its library.
    pub async fn remove_tracker(&self, id: String) -> Result<()> {
        if id == BUILT_IN {
            return Err(CoreError::plugin(t::plugins::THIS_ONE_IS_PART_OF_THE.get()));
        }
        if let Err(e) = self.logout(id.clone()).await {
            self.platform.log_warning(crate::log::LogArea::Trackers, format!("Couldn't sign out of {id}: {}", e.log_text()));
        }
        let is_installed = self.store.trackers()?.iter().any(|t| t.id == id);
        // Viewed series aren't part of a backup, so their key isn't in `setting_keys`. Neither is the shelf that was open.
        self.store.remove_tracker(&id, &[&setting_keys(&id)[..], &[viewed::key(&id), last_shelf_key(&id)]].concat())?;
        self.manifests.lock().unwrap().remove(&id);
        // Without a manifest, no other call can start the plugin again.
        self.running.stop(&id);
        let folder = self.trackers_dir.join(&id);
        if is_installed && folder.exists() {
            fs::remove_dir_all(folder)?;
        }
        self.platform.log_note(crate::log::LogArea::Trackers, format!("Removed the plugin {id}"));
        Ok(())
    }
}

impl Vendetta {
    pub(crate) fn manifest(&self, id: &str) -> Result<Manifest> {
        let mut manifests = self.manifests.lock().unwrap();
        if let Some(manifest) = manifests.get(id) {
            return Ok(manifest.clone());
        }
        let manifest = Manifest::parse(&self.installed_files(id)?[0])?;
        manifests.insert(id.to_owned(), manifest.clone());
        Ok(manifest)
    }
    /// The manifest and the code, if they are unchanged since the installation.
    fn installed_files(&self, id: &str) -> Result<[String; 2]> {
        let files = install::read_plugin_files(&self.trackers_dir.join(id))?;
        let current = install::checksum(&files);
        if self.store.files_checksum_or_set(id, &current)?.is_none_or(|installed| installed != current) {
            return Err(CoreError::plugin(format!("the files of {id} aren't those that were installed")));
        }
        Ok(files)
    }

    pub(crate) fn tracker_info(&self, mut m: Manifest) -> Result<Tracker> {
        m.theme.variants.extend(self.custom_themes()?);
        let theme_override = self.apply_selected_themes(&m.id, &mut m.theme)?;
        let account = self.store.account(&m.id)?;
        let can_login = m.can_login();
        Ok(Tracker {
            sign_in: m.sign_in(),
            icon_path: path_if_exists(self.trackers_dir.join(&m.id).join("icon.png")),
            id: m.id,
            name: m.name,
            description: m.description,
            version: m.version.to_string(),
            tabs: m.tabs,
            search_placeholder: m.search_placeholder,
            theme: m.theme,
            // A tracker without a way to sign in shouldn't offer a library.
            tracking: m.tracking.filter(|_| can_login || m.auth.is_none()),
            can_login,
            account,
            theme_override,
            is_built_in: false,
            leading_filter: None,
        })
    }

    pub(crate) fn install_bundled(&self, id: &str) -> Result<Manifest> {
        let bundled = self.bundled_repository()?;
        let (dir, index) = bundled.ok_or_else(|| CoreError::plugin(format!("There is no tracker called {id}")))?;
        let version = self.pick(&index, id)?;
        self.unpack(id, &fs::read(dir.join(&version.url))?, version, "")
    }

    /// Installs newer versions of the bundled trackers after an app update.
    pub(crate) fn update_bundled(&self) -> Result<()> {
        let Some((_, index)) = self.bundled_repository()? else { return Ok(()) };
        let app = app_version();
        for installed in self.store.trackers()?.into_iter().filter(|t| t.repository.is_empty()) {
            let Some(best) = index.plugins.iter().find(|p| p.id == installed.id).and_then(|p| p.latest_compatible(&app)) else {
                continue;
            };
            let current = installed.version.parse().ok();
            let has_changed = current.as_ref() == Some(&best.version) && installed.sha256 != best.sha256;
            let is_broken = || current.as_ref().is_some_and(|v| best.version == *v) && self.manifest(&installed.id).is_err();
            if has_changed || current.as_ref().is_none_or(|v| best.version > *v) || is_broken() {
                let previous_requirements = self.manifest(&installed.id).map(|m| m.requires).unwrap_or_default();
                let manifest = self.install_bundled(&installed.id)?;
                for id in manifest.requires.iter().filter(|id| !previous_requirements.contains(id)) {
                    if !self.store.trackers()?.iter().any(|t| t.id == *id) {
                        self.install_bundled(id)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) async fn plugin(&self, id: &str) -> Result<Arc<Plugin>> {
        self.running.get(id, async {
            let manifest = self.manifest(id)?;
            let [_, source] = self.installed_files(id)?;
            let auth = manifest.auth.clone().filter(|_| manifest.can_login() && !self.demo);
            let refresh_lock = self.refresh_locks.lock().unwrap().entry(id.to_owned()).or_default().clone();
            let session = auth.map(|auth| Arc::new(Session::new(self.platform.clone(), id, auth, refresh_lock)));
            let net = PluginHttpClient::new(self.platform.clone(), self.store.clone(), manifest, session);
            Plugin::load(id, source, Arc::new(net), None).await
        }).await
    }

    /// The values of the settings in the tracker's manifest, with the defaults where the user chose nothing.
    pub(crate) fn tracker_setting_values(&self, manifest: &Manifest) -> Result<BTreeMap<String, serde_json::Value>> {
        let saved = self.saved_tracker_settings(&manifest.id)?;
        let is_valid = |row: &manifest::TrackerSetting, value: &serde_json::Value| if row.options.is_empty() { value.is_boolean() } else { row.options.iter().any(|o| *value == *o.id) };
        let rows = manifest.settings.iter().flat_map(|g| &g.rows);
        Ok(rows.map(|r| (r.id.clone(), saved.get(&r.id).filter(|v| is_valid(r, v)).unwrap_or(&r.usual).clone())).collect())
    }
    pub(crate) fn saved_tracker_settings(&self, tracker: &str) -> Result<BTreeMap<String, serde_json::Value>> {
        Ok(self.store.setting(&tracker_settings_key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(crate) fn save_tracker_setting(&self, tracker: &str, id: &str, value: serde_json::Value) -> Result<()> {
        let mut saved = self.saved_tracker_settings(tracker)?;
        saved.insert(id.to_owned(), value);
        self.store.set_setting(&tracker_settings_key(tracker), Some(&serde_json::to_string(&saved).map_err(CoreError::internal)?))
    }

    pub(crate) fn environment(&self, tracker: &str) -> Result<Environment> {
        Ok(Environment {
            app_version: app_version().to_string(),
            locale: texts::current_language(),
            settings: PluginSettings { mature_content: self.allows_mature_content()?, hides_groups: self.demo, own: if tracker == BUILT_IN { BTreeMap::new() } else { self.tracker_setting_values(&self.manifest(tracker)?)? } },
        })
    }

    pub(crate) async fn call<T: DeserializeOwned>(&self, tracker: &str, path: &'static str, args: impl Serialize) -> Result<T> {
        if tracker == BUILT_IN {
            let answer = self.handle_call(path, serde_json::to_value(args).map_err(CoreError::internal)?).await?;
            return serde_json::from_value(answer).map_err(CoreError::internal);
        }
        self.plugin(tracker).await?.call(path, args, &self.environment(tracker)?).await
    }

    pub(crate) fn site_name(&self, tracker: &str) -> String {
        self.manifest(tracker).map(|m| m.name.clone()).unwrap_or_default()
    }
}
