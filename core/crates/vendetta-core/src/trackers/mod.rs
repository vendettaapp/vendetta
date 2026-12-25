//! Which trackers there are, and calling their plugins.

pub(crate) mod addresses;
pub(crate) mod auth;
pub(crate) mod install;
pub(crate) mod manifest;
pub(crate) mod other_trackers;
pub(crate) mod plugin;
pub(crate) mod repositories;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_lock::OnceCell;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::browse::{arranging, searches, section_code};
use crate::net::Net;
use crate::settings::theme_key;
use crate::texts::{self, t};
use crate::{CoreError, Result, Vendetta};
use self::auth::Session;
use self::manifest::*;
use self::plugin::{Environment, Plugin, PluginSettings};

/// Plugins that were started, and the code of sections. Whoever asks for one that is just starting waits for that, and holds up no other.
#[derive(Default)]
pub(crate) struct Running(Mutex<HashMap<String, Arc<OnceCell<Arc<Plugin>>>>>);
impl Running {
    pub(crate) async fn get(&self, key: &str, start: impl Future<Output = Result<Plugin>>) -> Result<Arc<Plugin>> {
        let cell = self.0.lock().unwrap().entry(key.to_owned()).or_default().clone();
        cell.get_or_try_init(|| async { start.await.map(Arc::new) }).await.cloned()
    }
    pub(crate) fn put(&self, key: String, plugin: Arc<Plugin>) {
        self.0.lock().unwrap().insert(key, Arc::new(plugin.into()));
    }
    /// The next one to ask starts it anew, and the code of its sections.
    pub(crate) fn stop(&self, key: &str) {
        let code = section_code::running_key(key);
        self.0.lock().unwrap().retain(|k, _| k != key && !k.starts_with(&code));
    }
}

pub(crate) fn existing(path: PathBuf) -> Option<String> {
    path.exists().then(|| path.to_string_lossy().into_owned())
}

fn own_key(tracker: &str) -> String {
    format!("own:{tracker}")
}
/// Where everything stands that was set for one tracker. Not its login.
pub(crate) fn setting_keys(tracker: &str) -> [String; 4] {
    [theme_key(tracker), searches::key(tracker), arranging::key(tracker), own_key(tracker)]
}

#[uniffi::export]
impl Vendetta {
    pub fn trackers(&self) -> Result<Vec<Tracker>> {
        let mut found = vec![];
        for (_, manifest) in self.installed(PluginKind::Tracker)? {
            found.push(self.describe(manifest)?);
        }
        found.push(self.built_in()?);
        Ok(found)
    }

    /// Signs out and forgets the tracker's library too.
    pub async fn remove_tracker(&self, id: String) -> Result<()> {
        if id == BUILT_IN {
            return Err(CoreError::plugin(t::plugins::THIS_ONE_IS_PART_OF_THE.get()));
        }
        if let Err(e) = self.logout(id.clone()).await {
            self.platform.log(format!("couldn't sign out of {id}: {e}"));
        }
        let manifest = self.manifest(&id);
        self.running.stop(&id);
        self.store.remove_tracker(&id, &setting_keys(&id))?;
        if let Ok(m) = manifest {
            fs::remove_dir_all(self.trackers_dir.join(m.id))?;
        }
        Ok(())
    }
}

impl Vendetta {
    pub(crate) fn manifest(&self, id: &str) -> Result<Manifest> {
        Manifest::parse(&fs::read_to_string(self.trackers_dir.join(id).join("manifest.json"))?)
    }

    pub(crate) fn describe(&self, mut m: Manifest) -> Result<Tracker> {
        m.theme.variants.extend(self.own_themes()?);
        let theme_override = self
            .store
            .setting(&theme_key(&m.id))?
            .filter(|id| m.theme.variants.iter().any(|v| &v.id == id));
        let account = self.store.account(&m.id)?;
        let can_login = m.can_login();
        Ok(Tracker {
            sign_in: m.sign_in(),
            icon_path: existing(self.trackers_dir.join(&m.id).join("icon.png")),
            id: m.id,
            name: m.name,
            description: m.description,
            version: m.version.to_string(),
            tabs: m.tabs,
            search_placeholder: m.search_placeholder,
            theme: m.theme,
            // A library that can't be signed in to would only be in the way.
            tracking: m.tracking.filter(|_| can_login || m.auth.is_none()),
            can_login,
            account,
            theme_override,
            is_built_in: false,
            leading_filter: None,
        })
    }

    pub(crate) fn install_bundled(&self, id: &str) -> Result<Manifest> {
        let bundled = self.bundled_index()?;
        let (dir, index) = bundled.ok_or_else(|| CoreError::plugin(format!("There is no tracker called {id}")))?;
        let version = self.pick(&index, id)?;
        self.unpack(id, &fs::read(dir.join(&version.url))?, version, "")
    }

    /// An app update can bring newer copies of trackers that were added from the bundled repository.
    pub(crate) fn update_bundled(&self) -> Result<()> {
        let Some((_, index)) = self.bundled_index()? else { return Ok(()) };
        let app = app_version();
        for installed in self.store.trackers()?.into_iter().filter(|t| t.repository.is_empty()) {
            let Some(best) = index.plugins.iter().find(|p| p.id == installed.id).and_then(|p| p.best(&app)) else {
                continue;
            };
            let current = installed.version.parse().ok();
            let changed = current.as_ref() == Some(&best.version) && installed.sha256 != best.sha256;
            if changed || current.is_none_or(|v| best.version > v) {
                let known = self.manifest(&installed.id).map(|m| m.requires).unwrap_or_default();
                let manifest = self.install_bundled(&installed.id)?;
                for id in manifest.requires.iter().filter(|id| !known.contains(id)) {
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
            let source = fs::read_to_string(self.trackers_dir.join(id).join("plugin.js"))?;
            let auth = manifest.auth.clone().filter(|_| manifest.can_login() && !self.demo);
            let turn = self.turns.lock().unwrap().entry(id.to_owned()).or_default().clone();
            let session = auth.map(|auth| Arc::new(Session::new(self.platform.clone(), id, auth, turn)));
            let net = Net::new(self.platform.clone(), self.store.clone(), manifest, session);
            Plugin::load(id, source, Arc::new(net), None).await
        }).await
    }

    /// The tracker's own settings, with what is usual where nothing was chosen.
    pub(crate) fn own_settings(&self, manifest: &Manifest) -> Result<BTreeMap<String, serde_json::Value>> {
        let chosen = self.chosen_settings(&manifest.id)?;
        let fits = |row: &manifest::TrackerSetting, value: &serde_json::Value| if row.options.is_empty() { value.is_boolean() } else { row.options.iter().any(|o| *value == *o.id) };
        let rows = manifest.settings.iter().flat_map(|g| &g.rows);
        Ok(rows.map(|r| (r.id.clone(), chosen.get(&r.id).filter(|v| fits(r, v)).unwrap_or(&r.usual).clone())).collect())
    }
    pub(crate) fn chosen_settings(&self, tracker: &str) -> Result<BTreeMap<String, serde_json::Value>> {
        Ok(self.store.setting(&own_key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(crate) fn choose_setting(&self, tracker: &str, id: &str, value: serde_json::Value) -> Result<()> {
        let mut chosen = self.chosen_settings(tracker)?;
        chosen.insert(id.to_owned(), value);
        self.store.set_setting(&own_key(tracker), Some(&serde_json::to_string(&chosen).map_err(CoreError::internal)?))
    }

    pub(crate) fn environment(&self, tracker: &str) -> Result<Environment> {
        Ok(Environment {
            app_version: app_version().to_string(),
            locale: texts::spoken_language(),
            settings: PluginSettings { mature_content: self.mature_content()?, hides_groups: self.demo, own: if tracker == BUILT_IN { BTreeMap::new() } else { self.own_settings(&self.manifest(tracker)?)? } },
        })
    }

    pub(crate) async fn call<T: DeserializeOwned>(&self, tracker: &str, path: &'static str, args: impl Serialize) -> Result<T> {
        if tracker == BUILT_IN {
            let answer = self.answer(path, serde_json::to_value(args).map_err(CoreError::internal)?).await?;
            return serde_json::from_value(answer).map_err(CoreError::internal);
        }
        self.plugin(tracker).await?.call(path, args, &self.environment(tracker)?).await
    }

    pub(crate) fn site_name(&self, tracker: &str) -> String {
        self.manifest(tracker).map(|m| m.name.clone()).unwrap_or_default()
    }
}
