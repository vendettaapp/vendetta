//! Repositories are static files on the web that offer trackers. A tracker only ever updates from the repository it was installed from.

use std::fs;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use url::Url;

use crate::error::{CoreError, Result};
use crate::log::LogArea;
use crate::net::HttpRequest;
use crate::store::{StoredRepository, is_within, now};
use crate::t;
use crate::trackers::manifest::{Auth, Manifest, PluginKind, RepositoryIndex, RepositoryPlugin, RepositoryVersion};
use crate::trackers::{path_if_exists, install};
use crate::{AvailableTracker, Tracker, Vendetta, app_version};

const DAY_SECONDS: i64 = 24 * 3600;
const MAX_INDEX_BYTES: usize = 5 << 20;

#[derive(Debug, Clone, uniffi::Record)]
pub struct Repository {
    pub url: String,
    pub name: String,
    /// Whether its files are signed by the publisher.
    pub is_signed: bool,
    /// The repository uses another signing key than when it was added. Nothing is installed from it until the user approves the key.
    pub has_changed_key: bool,
    /// The number of trackers that it offers.
    pub tracker_count: u32,
}

#[uniffi::export]
impl Vendetta {
    /// The repositories that the user added, without the one that is part of the app.
    pub fn repositories(&self) -> Result<Vec<Repository>> {
        self.store.repositories()?.into_iter().map(repository_info).collect()
    }

    /// Adds the repository at the address of an `index.json` or of its folder.
    pub async fn add_repository(&self, address: String) -> Result<Repository> {
        let url = index_url(&address)?;
        let text = self.download(&url, MAX_INDEX_BYTES).await?;
        let text = String::from_utf8(text).map_err(|_| CoreError::plugin(t::plugins::THIS_ISNT_A_VENDETTA_REPOSITORY.get()))?;
        let index = RepositoryIndex::parse(&text)?;
        if let Some(key) = &index.public_key {
            parse_key(key)?;
        }
        let is_known = self.store.repositories()?.into_iter().any(|r| r.url == url);
        if is_known {
            return Err(CoreError::plugin(t::plugins::THIS_REPOSITORY_IS_ALREADY_ADDED.get()));
        }
        let repository = StoredRepository { url, index: text, key: index.public_key, offered_key: None, checked_at: now() };
        self.store.save_repository(&repository)?;
        repository_info(repository)
    }

    /// Removes the repository. Its trackers stay installed but aren't updated anymore.
    pub fn remove_repository(&self, url: String) -> Result<()> {
        self.store.remove_repository(&url)
    }

    /// Accepts the signing key that a repository changed to.
    pub async fn trust_repository_key(&self, url: String) -> Result<()> {
        let mut repository = self.repository(&url)?;
        if let Some(key) = repository.offered_key.take() {
            repository.key = (!key.is_empty()).then_some(key);
            self.store.save_repository(&repository)?;
        }
        self.check_repository(repository).await
    }

    /// Installs new versions of the trackers and returns the names of those that changed. Without `force`, every repository is checked once a
    /// day at most.
    pub async fn update_trackers(&self, force: bool) -> Result<Vec<String>> {
        let mut last_error = None;
        for repository in self.store.repositories()? {
            if !force && is_within(repository.checked_at, DAY_SECONDS) {
                continue;
            }
            if let Err(e) = self.check_repository(repository).await {
                last_error = Some(e);
            }
        }
        let mut updated = vec![];
        for tracker in self.store.trackers()?.into_iter().filter(|t| !t.repository.is_empty()) {
            match self.update(&tracker.id, &tracker.version, &tracker.repository).await {
                Ok(display_name) => updated.extend(display_name),
                Err(e) => last_error = Some(e),
            }
        }
        if !updated.is_empty() {
            self.platform.log_note(LogArea::Trackers, format!("Updated the plugins {}", updated.join(", ")));
        }
        match last_error {
            Some(e) if updated.is_empty() && force => Err(e),
            Some(e) => {
                self.platform.log_warning(LogArea::Trackers, format!("Not every repository could be checked: {}", e.log_text()));
                Ok(updated)
            }
            None => Ok(updated),
        }
    }

    /// The trackers that can be installed, from the app itself and from all repositories.
    pub fn fetch_available_trackers(&self) -> Result<Vec<AvailableTracker>> {
        self.available(PluginKind::Tracker)
    }

    /// `repository` is empty for trackers that are part of the app. Required plugins are installed too.
    pub async fn install_tracker(&self, id: String, repository: Option<String>) -> Result<Tracker> {
        let manifest = self.install(&id, repository, Some(PluginKind::Tracker)).await?;
        self.tracker_info(manifest)
    }
}

impl Vendetta {
    pub(crate) fn available(&self, kind: PluginKind) -> Result<Vec<AvailableTracker>> {
        let app_version = app_version();
        let installed = self.store.trackers()?;
        let tracker_info = |p: &RepositoryPlugin| AvailableTracker {
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            icon_path: None,
            icon_url: None,
            version: p.latest_compatible(&app_version).map(|v| v.version.to_string()),
            is_installed: installed.iter().any(|t| t.id == p.id),
            needs_app_version: p.required_app_version(&app_version).map(|v| v.to_string()),
            repository: None,
            repository_name: None,
        };
        let mut trackers = vec![];
        if let Some((dir, index)) = self.bundled_repository()? {
            trackers.extend(index.plugins.iter().filter(|p| p.kind == kind).map(|p| AvailableTracker {
                icon_path: p.icon.as_ref().and_then(|i| path_if_exists(dir.join(i))),
                ..tracker_info(p)
            }));
        }
        for r in self.store.repositories()?.into_iter().filter(|r| r.offered_key.is_none()) {
            // A repository that can't be read, for example after an app update, doesn't hide the others.
            let Ok(index) = RepositoryIndex::parse(&r.index) else { continue };
            trackers.extend(index.plugins.iter().filter(|p| p.kind == kind).map(|p| AvailableTracker {
                icon_url: p.icon.as_ref().and_then(|i| resolve_url(&r.url, i).ok()),
                repository: Some(r.url.clone()),
                repository_name: Some(display_name(&index, &r.url)),
                ..tracker_info(p)
            }));
        }
        Ok(trackers)
    }

    /// Installs a plugin, but only if it is of this `kind`, if one is given.
    pub(crate) async fn install(&self, id: &str, repository: Option<String>, kind: Option<PluginKind>) -> Result<Manifest> {
        let source = repository.clone().unwrap_or_default();
        let index = match &repository {
            Some(url) => Some(RepositoryIndex::parse(&self.repository(url)?.index)?),
            None => self.bundled_repository()?.map(|(_, index)| index),
        };
        if let Some(kind) = kind && index.is_some_and(|i| i.plugins.iter().any(|p| p.id == id && p.kind != kind)) {
            let message = if kind == PluginKind::Comments { t::comments::THIS_IS_NO_PLACE_FOR_COMMENTS } else { t::plugins::THE_PLUGIN_ISNT_THE_ONE_THAT };
            return Err(CoreError::plugin(message.get()));
        }
        // Another repository must not replace an installed tracker and get its login.
        if self.store.trackers()?.iter().any(|t| t.id == id && t.repository != source) {
            return Err(CoreError::plugin(t::plugins::REMOVE_THE_TRACKER_FIRST_TO_INSTALL.get()));
        }
        let manifest = match &repository {
            Some(url) => self.install_from_repository(id, &self.repository(url)?).await?,
            None => self.install_bundled(id)?,
        };
        self.running.stop(id);
        self.platform.log_note(LogArea::Trackers, format!("Installed the plugin {id} {}", manifest.version));
        self.install_requirements(&manifest, &[], repository.as_deref()).await?;
        Ok(manifest)
    }
    /// Installs required plugins. Errors are only logged, because the plugin works without them. Those in `previous_requirements` were there
    /// before the update, so a missing one was removed by the user.
    async fn install_requirements(&self, manifest: &Manifest, previous_requirements: &[String], repository: Option<&str>) -> Result<()> {
        for id in manifest.requires.iter().filter(|id| !previous_requirements.contains(id)) {
            if self.store.trackers()?.iter().any(|t| t.id == *id) {
                continue;
            }
            let result = match repository.map(|url| self.repository(url)).transpose()? {
                Some(r) if RepositoryIndex::parse(&r.index)?.plugins.iter().any(|p| p.id == *id) => Some(self.install_from_repository(id, &r).await),
                _ => None,
            };
            if let Err(e) = result.unwrap_or_else(|| self.install_bundled(id)) {
                self.platform.log_warning(LogArea::Trackers, format!("{} goes without {id}: {}", manifest.id, e.log_text()));
            }
        }
        Ok(())
    }
    fn repository(&self, url: &str) -> Result<StoredRepository> {
        let found = self.store.repositories()?.into_iter().find(|r| r.url == url);
        found.ok_or_else(|| CoreError::plugin(t::plugins::THIS_REPOSITORY_WAS_REMOVED.get()))
    }

    async fn check_repository(&self, mut repository: StoredRepository) -> Result<()> {
        let text = String::from_utf8(self.download(&repository.url, MAX_INDEX_BYTES).await?).map_err(CoreError::plugin)?;
        let index = RepositoryIndex::parse(&text)?;
        repository.checked_at = now();
        if index.public_key == repository.key {
            repository.index = text;
            repository.offered_key = None;
        } else {
            repository.offered_key = Some(index.public_key.unwrap_or_default());
        }
        self.store.save_repository(&repository)
    }

    async fn update(&self, id: &str, current: &str, repository: &str) -> Result<Option<String>> {
        // The repository may have been removed.
        let Ok(repository) = self.repository(repository) else { return Ok(None) };
        if repository.offered_key.is_some() {
            return Ok(None);
        }
        let index = RepositoryIndex::parse(&repository.index)?;
        let latest = index.plugins.iter().find(|p| p.id == id).and_then(|p| p.latest_compatible(&app_version()));
        // A tracker with damaged files is installed again.
        let is_newer_or_damaged = |new: &Version, old: Version| *new > old || *new == old && self.manifest(id).is_err();
        if !latest.is_some_and(|b| current.parse().is_ok_and(|c| is_newer_or_damaged(&b.version, c))) {
            return Ok(None);
        }
        let previous_requirements = self.manifest(id).map(|m| m.requires).unwrap_or_default();
        let manifest = self.install_from_repository(id, &repository).await?;
        self.running.stop(id);
        self.install_requirements(&manifest, &previous_requirements, Some(&repository.url)).await?;
        Ok(Some(manifest.name))
    }

    async fn install_from_repository(&self, id: &str, repository: &StoredRepository) -> Result<Manifest> {
        if repository.offered_key.is_some() {
            return Err(CoreError::plugin(t::plugins::THIS_REPOSITORYS_SIGNING_KEY_CHANGED_APPROVE.get()));
        }
        let index = RepositoryIndex::parse(&repository.index)?;
        let version = self.pick(&index, id)?;
        if let Some(key) = &repository.key {
            verify(key, id, version)?;
        }
        let package = self.download(&resolve_url(&repository.url, &version.url)?, install::MAX_UNPACKED_BYTES as usize).await?;
        self.unpack(id, &package, version, &repository.url)
    }

    pub(crate) fn pick<'a>(&self, index: &'a RepositoryIndex, id: &str) -> Result<&'a RepositoryVersion> {
        let plugin = index.plugins.iter().find(|p| p.id == id);
        let plugin = plugin.ok_or_else(|| CoreError::plugin(format!("There is no tracker called {id}")))?;
        plugin.latest_compatible(&app_version()).ok_or_else(|| CoreError::Incompatible {
            required: plugin.versions.iter().map(|v| &v.min_app_version).min().map_or(String::new(), |v| v.to_string()),
        })
    }

    pub(crate) fn unpack(&self, id: &str, package: &[u8], version: &RepositoryVersion, repository: &str) -> Result<Manifest> {
        let previous = self.manifest(id).ok();
        // The lock keeps others from reading the files while they change.
        let mut manifests = self.manifests.lock().unwrap();
        let manifest = install::unpack(package, &version.sha256, id, &version.version, &self.trackers_dir)?;
        if previous.is_none_or(|b| login_urls(&b) != login_urls(&manifest)) {
            // The user signed in for other addresses, or it is unknown for which.
            self.platform.set_secret(format!("login:{id}"), None)?;
            self.forget_login(id)?;
            self.store.remove_account(id)?;
        }
        let files = install::checksum(&install::read_plugin_files(&self.trackers_dir.join(id))?);
        self.store.save_tracker(id, &version.version.to_string(), &version.sha256, &files, repository)?;
        manifests.insert(id.to_owned(), manifest.clone());
        drop(manifests);
        self.store.clear_cache(Some(id))?;
        Ok(manifest)
    }

    async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
        let request = HttpRequest { allowed_hosts: vec![host], max_bytes: limit as u64, ..HttpRequest::get(url) };
        let body = self.platform.http(request).await?.check(url)?.body;
        if body.len() > limit { Err(CoreError::plugin(t::plugins::THE_FILE_IS_TOO_LARGE.get())) } else { Ok(body) }
    }

    pub(crate) fn bundled_repository(&self) -> Result<Option<(&std::path::Path, RepositoryIndex)>> {
        let Some(dir) = self.bundled.as_deref() else { return Ok(None) };
        Ok(Some((dir, RepositoryIndex::parse(&fs::read_to_string(dir.join("index.json"))?)?)))
    }
}

/// The addresses that a tracker's login is sent to.
fn login_urls(m: &Manifest) -> Option<(&str, Option<&str>, &[String])> {
    m.auth.as_ref().map(Auth::oauth).map(|o| (o.token_url.as_str(), o.revoke_url.as_deref(), o.attach_to.as_slice()))
}

fn repository_info(r: StoredRepository) -> Result<Repository> {
    // A repository that can't be read is still listed, so that it can be removed.
    let index = RepositoryIndex::parse(&r.index).ok();
    let plugins = index.iter().flat_map(|i| &i.plugins);
    Ok(Repository {
        name: index.as_ref().map_or_else(|| r.url.clone(), |i| display_name(i, &r.url)),
        is_signed: r.key.is_some(),
        has_changed_key: r.offered_key.is_some(),
        tracker_count: plugins.filter(|p| p.kind == PluginKind::Tracker).count() as u32,
        url: r.url,
    })
}

fn display_name(index: &RepositoryIndex, url: &str) -> String {
    let host = || Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned));
    Some(index.name.trim().to_owned()).filter(|n| !n.is_empty()).or_else(host).unwrap_or_default()
}

fn index_url(address: &str) -> Result<String> {
    let address = address.trim();
    let address = if address.contains("://") { address.to_owned() } else { format!("https://{address}") };
    let mut url = Url::parse(&address).map_err(|_| CoreError::plugin(t::plugins::THIS_ISNT_A_WEB_ADDRESS.get()))?;
    if url.scheme() != "https" {
        return Err(CoreError::plugin(t::plugins::REPOSITORIES_NEED_AN_HTTPS_ADDRESS.get()));
    }
    if !url.path().ends_with(".json") {
        url.set_path(&format!("{}/index.json", url.path().trim_end_matches('/')));
    }
    url.set_fragment(None);
    Ok(url.into())
}

fn resolve_url(index: &str, path: &str) -> Result<String> {
    let url = Url::parse(index).and_then(|base| base.join(path)).map_err(CoreError::plugin)?;
    if url.scheme() == "https" { Ok(url.into()) } else { Err(CoreError::plugin(t::plugins::REPOSITORIES_NEED_HTTPS_ADDRESSES.get())) }
}

fn parse_key(key: &str) -> Result<VerifyingKey> {
    let bytes = key.strip_prefix("ed25519:").and_then(|k| BASE64_STANDARD.decode(k).ok());
    let key = bytes.and_then(|b| VerifyingKey::from_bytes(b.as_slice().try_into().ok()?).ok());
    key.ok_or_else(|| CoreError::plugin(t::plugins::THE_REPOSITORYS_SIGNING_KEY_IS_DAMAGED.get()))
}

/// The signature also covers the id and the version, so that a file can't be used for another plugin.
fn verify(key: &str, id: &str, version: &RepositoryVersion) -> Result<()> {
    let invalid = || CoreError::plugin(t::plugins::THE_PLUGIN_ISNT_SIGNED_BY_THIS.get());
    let signature = version.signature.as_deref().and_then(|s| BASE64_STANDARD.decode(s).ok()).ok_or_else(invalid)?;
    let signature = Signature::from_slice(&signature).map_err(|_| invalid())?;
    let message = format!("vendetta-plugin\n{id}\n{}\n{}", version.version, version.sha256.to_lowercase());
    parse_key(key)?.verify_strict(message.as_bytes(), &signature).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key and the signature were made with plugins/build.ts.
    #[test]
    fn signatures_from_the_build_script_are_accepted() {
        let key = "ed25519:lyNFUMLDYizYwj8xJW6RYllSzraydCFEngQClVnu640=";
        let mut version: RepositoryVersion = serde_json::from_value(serde_json::json!({
            "version": "0.4.0", "minAppVersion": "0.1.0", "url": "x",
            "sha256": "5e53a5d4297630abf4b9f6df73d45dfce30a8ceda13ad006e86e256fa4e552ad",
            "signature": "YeRRongLnqKI7KIXvbDej/QURUpCqSeK4J+EoM9Uobw8gu5JGCbCWZYtdv66LK/DYdfi93tVwHIEnUIIQduhBQ==",
        }))
        .unwrap();
        verify(key, "dev.comick", &version).unwrap();
        assert!(verify(key, "dev.other", &version).is_err());
        version.version = "0.5.0".parse().unwrap();
        assert!(verify(key, "dev.comick", &version).is_err());
    }
}
