//! Repositories: static files on the web that offer trackers. A tracker only ever updates from where it came from.

use std::collections::HashMap;
use std::fs;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use url::Url;

use crate::error::{CoreError, Result};
use crate::net::HttpRequest;
use crate::store::{StoredRepository, now};
use crate::t;
use crate::trackers::manifest::{Auth, Manifest, PluginKind, RepositoryIndex, RepositoryPlugin, RepositoryVersion};
use crate::trackers::{existing, install};
use crate::{AvailableTracker, Tracker, Vendetta, app_version};

const DAY: i64 = 24 * 3600;
const MAX_INDEX: usize = 5 << 20;

#[derive(Debug, Clone, uniffi::Record)]
pub struct Repository {
    pub url: String,
    pub name: String,
    /// Its files carry the publisher's signature.
    pub signed: bool,
    /// It now uses another signing key than when it was added. Nothing is installed from it until that is approved.
    pub key_changed: bool,
    /// How many trackers it offers.
    pub trackers: u32,
}

#[uniffi::export]
impl Vendetta {
    /// The ones the reader added. Trackers that ship with the app don't appear here.
    pub fn repositories(&self) -> Result<Vec<Repository>> {
        self.store.repositories()?.into_iter().map(describe).collect()
    }

    /// Takes the address of an `index.json`, or of the folder it is in.
    pub async fn add_repository(&self, address: String) -> Result<Repository> {
        let url = index_url(&address)?;
        let text = self.download(&url, MAX_INDEX).await?;
        let text = String::from_utf8(text).map_err(|_| CoreError::plugin(t::plugins::THIS_ISNT_A_VENDETTA_REPOSITORY.get()))?;
        let index = RepositoryIndex::parse(&text)?;
        if let Some(key) = &index.public_key {
            parse_key(key)?;
        }
        let known = self.store.repositories()?.into_iter().any(|r| r.url == url);
        if known {
            return Err(CoreError::plugin(t::plugins::THIS_REPOSITORY_IS_ALREADY_ADDED.get()));
        }
        let new = StoredRepository { url, index: text, key: index.public_key, offered_key: None, checked_at: now() };
        self.store.save_repository(&new)?;
        describe(new)
    }

    /// Its trackers stay, but no longer update.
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

    /// Looks for new versions and installs them. Without `force`, repositories are asked once a day.
    /// Returns the names of trackers that changed.
    pub async fn update_trackers(&self, force: bool) -> Result<Vec<String>> {
        let mut failure = None;
        for repository in self.store.repositories()? {
            if !force && now() - repository.checked_at < DAY {
                continue;
            }
            if let Err(e) = self.check_repository(repository).await {
                failure = Some(e);
            }
        }
        let mut updated = vec![];
        for tracker in self.store.trackers()?.into_iter().filter(|t| !t.repository.is_empty()) {
            match self.update(&tracker.id, &tracker.version, &tracker.repository).await {
                Ok(name) => updated.extend(name),
                Err(e) => failure = Some(e),
            }
        }
        match failure {
            Some(e) if updated.is_empty() && force => Err(e),
            Some(e) => {
                self.platform.log(format!("couldn't check every repository: {e}"));
                Ok(updated)
            }
            None => Ok(updated),
        }
    }

    /// Trackers that can be added, from the app itself and from every repository.
    pub fn available_trackers(&self) -> Result<Vec<AvailableTracker>> {
        self.available(PluginKind::Tracker)
    }

    /// `repository` is missing for trackers that ship with the app. What it needs comes along.
    pub async fn install_tracker(&self, id: String, repository: Option<String>) -> Result<Tracker> {
        let manifest = self.install(&id, repository, Some(PluginKind::Tracker)).await?;
        self.describe(manifest)
    }
}

impl Vendetta {
    pub(crate) fn available(&self, kind: PluginKind) -> Result<Vec<AvailableTracker>> {
        let app = app_version();
        let installed = self.store.trackers()?;
        let describe = |p: &RepositoryPlugin| AvailableTracker {
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            icon_path: None,
            icon_url: None,
            version: p.best(&app).map(|v| v.version.to_string()),
            installed: installed.iter().any(|t| t.id == p.id),
            needs_app_version: p.held_back(&app).map(|v| v.to_string()),
            repository: None,
            repository_name: None,
        };
        let mut found = vec![];
        if let Some((dir, index)) = self.bundled_index()? {
            found.extend(index.plugins.iter().filter(|p| p.kind == kind).map(|p| AvailableTracker {
                icon_path: p.icon.as_ref().and_then(|i| existing(dir.join(i))),
                ..describe(p)
            }));
        }
        for r in self.store.repositories()?.into_iter().filter(|r| r.offered_key.is_none()) {
            // One that can't be read, such as after an update of the app, doesn't hide the others.
            let Ok(index) = RepositoryIndex::parse(&r.index) else { continue };
            found.extend(index.plugins.iter().filter(|p| p.kind == kind).map(|p| AvailableTracker {
                icon_url: p.icon.as_ref().and_then(|i| resolve(&r.url, i).ok()),
                repository: Some(r.url.clone()),
                repository_name: Some(name(&index, &r.url)),
                ..describe(p)
            }));
        }
        Ok(found)
    }

    /// Refuses anything but a `kind`, if one is given.
    pub(crate) async fn install(&self, id: &str, repository: Option<String>, kind: Option<PluginKind>) -> Result<Manifest> {
        let from = repository.clone().unwrap_or_default();
        let index = match &repository {
            Some(url) => Some(RepositoryIndex::parse(&self.repository(url)?.index)?),
            None => self.bundled_index()?.map(|(_, index)| index),
        };
        if let Some(kind) = kind && index.is_some_and(|i| i.plugins.iter().any(|p| p.id == id && p.kind != kind)) {
            let why = if kind == PluginKind::Comments { t::comments::THIS_IS_NO_PLACE_FOR_COMMENTS } else { t::plugins::THE_PLUGIN_ISNT_THE_ONE_THAT };
            return Err(CoreError::plugin(why.get()));
        }
        // Otherwise one repository could take over a tracker, and its login, from another.
        if self.store.trackers()?.iter().any(|t| t.id == id && t.repository != from) {
            return Err(CoreError::plugin(t::plugins::REMOVE_THE_TRACKER_FIRST_TO_INSTALL.get()));
        }
        let manifest = match &repository {
            Some(url) => self.install_from(id, &self.repository(url)?).await?,
            None => self.install_bundled(id)?,
        };
        self.running.stop(id);
        self.add_required(&manifest, &[], repository.as_deref()).await?;
        Ok(manifest)
    }
    /// The plugin works without them, so none of them stops it. Those in `known` were there or not on purpose.
    async fn add_required(&self, manifest: &Manifest, known: &[String], repository: Option<&str>) -> Result<()> {
        for id in manifest.requires.iter().filter(|id| !known.contains(id)) {
            if self.store.trackers()?.iter().any(|t| t.id == *id) {
                continue;
            }
            let theirs = match repository.map(|url| self.repository(url)).transpose()? {
                Some(r) if RepositoryIndex::parse(&r.index)?.plugins.iter().any(|p| p.id == *id) => Some(self.install_from(id, &r).await),
                _ => None,
            };
            if let Err(e) = theirs.unwrap_or_else(|| self.install_bundled(id)) {
                self.platform.log(format!("{} goes without {id}: {e}", manifest.id));
            }
        }
        Ok(())
    }
    fn repository(&self, url: &str) -> Result<StoredRepository> {
        let found = self.store.repositories()?.into_iter().find(|r| r.url == url);
        found.ok_or_else(|| CoreError::plugin(t::plugins::THIS_REPOSITORY_WAS_REMOVED.get()))
    }

    async fn check_repository(&self, mut repository: StoredRepository) -> Result<()> {
        let text = String::from_utf8(self.download(&repository.url, MAX_INDEX).await?).map_err(CoreError::plugin)?;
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
        // It may have been removed.
        let Ok(repository) = self.repository(repository) else { return Ok(None) };
        if repository.offered_key.is_some() {
            return Ok(None);
        }
        let index = RepositoryIndex::parse(&repository.index)?;
        let best = index.plugins.iter().find(|p| p.id == id).and_then(|p| p.best(&app_version()));
        if !best.is_some_and(|b| current.parse().is_ok_and(|c| b.version > c)) {
            return Ok(None);
        }
        let known = self.manifest(id).map(|m| m.requires).unwrap_or_default();
        let manifest = self.install_from(id, &repository).await?;
        self.running.stop(id);
        self.add_required(&manifest, &known, Some(&repository.url)).await?;
        Ok(Some(manifest.name))
    }

    async fn install_from(&self, id: &str, repository: &StoredRepository) -> Result<Manifest> {
        if repository.offered_key.is_some() {
            return Err(CoreError::plugin(t::plugins::THIS_REPOSITORYS_SIGNING_KEY_CHANGED_APPROVE.get()));
        }
        let index = RepositoryIndex::parse(&repository.index)?;
        let version = self.pick(&index, id)?;
        if let Some(key) = &repository.key {
            verify(key, id, version)?;
        }
        let package = self.download(&resolve(&repository.url, &version.url)?, install::MAX_UNPACKED as usize).await?;
        self.unpack(id, &package, version, &repository.url)
    }

    pub(crate) fn pick<'a>(&self, index: &'a RepositoryIndex, id: &str) -> Result<&'a RepositoryVersion> {
        let plugin = index.plugins.iter().find(|p| p.id == id);
        let plugin = plugin.ok_or_else(|| CoreError::plugin(format!("There is no tracker called {id}")))?;
        plugin.best(&app_version()).ok_or_else(|| CoreError::Incompatible {
            required: plugin.versions.iter().map(|v| &v.min_app_version).min().map_or(String::new(), |v| v.to_string()),
        })
    }

    pub(crate) fn unpack(&self, id: &str, package: &[u8], version: &RepositoryVersion, repository: &str) -> Result<Manifest> {
        let before = self.manifest(id).ok();
        let manifest = install::unpack(package, &version.sha256, id, &version.version, &self.trackers_dir)?;
        if before.is_some_and(|b| destinations(&b) != destinations(&manifest)) {
            // The login was given for other addresses.
            self.platform.set_secret(format!("login:{id}"), None)?;
            self.store.forget_account(id)?;
        }
        self.store.save_tracker(id, &version.version.to_string(), &version.sha256, repository)?;
        self.store.clear_cache(Some(id))?;
        Ok(manifest)
    }

    async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
        let request = HttpRequest {
            url: url.to_owned(),
            method: "GET".into(),
            headers: HashMap::new(),
            body: None,
            allowed_hosts: vec![host],
            cookies: false,
            timeout_seconds: 0,
        };
        let body = self.platform.http(request).await?.check(url)?.body;
        if body.len() > limit { Err(CoreError::plugin(t::plugins::THE_FILE_IS_TOO_LARGE.get())) } else { Ok(body) }
    }

    pub(crate) fn bundled_index(&self) -> Result<Option<(&std::path::Path, RepositoryIndex)>> {
        let Some(dir) = self.bundled.as_deref() else { return Ok(None) };
        Ok(Some((dir, RepositoryIndex::parse(&fs::read_to_string(dir.join("index.json"))?)?)))
    }
}

/// Where a tracker's login goes.
fn destinations(m: &Manifest) -> Option<(&str, Option<&str>, &[String])> {
    m.auth.as_ref().map(Auth::oauth).map(|o| (o.token_url.as_str(), o.revoke_url.as_deref(), o.attach_to.as_slice()))
}

fn describe(r: StoredRepository) -> Result<Repository> {
    // One that can't be read anymore still has to be there, to remove it.
    let index = RepositoryIndex::parse(&r.index).ok();
    let plugins = index.iter().flat_map(|i| &i.plugins);
    Ok(Repository {
        name: index.as_ref().map_or_else(|| r.url.clone(), |i| name(i, &r.url)),
        signed: r.key.is_some(),
        key_changed: r.offered_key.is_some(),
        trackers: plugins.filter(|p| p.kind == PluginKind::Tracker).count() as u32,
        url: r.url,
    })
}

fn name(index: &RepositoryIndex, url: &str) -> String {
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

fn resolve(index: &str, path: &str) -> Result<String> {
    let url = Url::parse(index).and_then(|base| base.join(path)).map_err(CoreError::plugin)?;
    if url.scheme() == "https" { Ok(url.into()) } else { Err(CoreError::plugin(t::plugins::REPOSITORIES_NEED_HTTPS_ADDRESSES.get())) }
}

fn parse_key(key: &str) -> Result<VerifyingKey> {
    let bytes = key.strip_prefix("ed25519:").and_then(|k| BASE64_STANDARD.decode(k).ok());
    let key = bytes.and_then(|b| VerifyingKey::from_bytes(b.as_slice().try_into().ok()?).ok());
    key.ok_or_else(|| CoreError::plugin(t::plugins::THE_REPOSITORYS_SIGNING_KEY_IS_DAMAGED.get()))
}

/// The signature covers the id and version too, so that a file can't be passed off as something else.
fn verify(key: &str, id: &str, version: &RepositoryVersion) -> Result<()> {
    let bad = || CoreError::plugin(t::plugins::THE_PLUGIN_ISNT_SIGNED_BY_THIS.get());
    let signature = version.signature.as_deref().and_then(|s| BASE64_STANDARD.decode(s).ok()).ok_or_else(bad)?;
    let signature = Signature::from_slice(&signature).map_err(|_| bad())?;
    let message = format!("vendetta-plugin\n{id}\n{}\n{}", version.version, version.sha256.to_lowercase());
    parse_key(key)?.verify_strict(message.as_bytes(), &signature).map_err(|_| bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by plugins/build.ts.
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
