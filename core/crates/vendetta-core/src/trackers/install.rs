//! Unpacks `.vtracker` files into the trackers folder.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use semver::Version;
use sha2::{Digest, Sha256};

use crate::error::{CoreError, Result};
use crate::t;
use crate::trackers::manifest::Manifest;

pub const MAX_UNPACKED: u64 = 20 << 20;

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks and unpacks a package. The old version stays in place until the new one is complete.
pub fn unpack(package: &[u8], expected_sha256: &str, id: &str, version: &Version, trackers: &Path) -> Result<Manifest> {
    if sha256(package) != expected_sha256.to_lowercase() {
        return Err(CoreError::plugin(t::plugins::THE_PLUGIN_FILE_IS_DAMAGED_ITS.get()));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).map_err(CoreError::plugin)?;
    let mut files: Vec<(PathBuf, Vec<u8>)> = vec![];
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(CoreError::plugin)?;
        if entry.is_dir() {
            continue;
        }
        let path = entry.enclosed_name().ok_or_else(|| CoreError::plugin(t::plugins::THE_PLUGIN_CONTAINS_AN_UNSAFE_PATH.get()))?;
        let mut data = vec![];
        entry.take(left + 1).read_to_end(&mut data)?;
        left = left.checked_sub(data.len() as u64).ok_or_else(|| CoreError::plugin(t::plugins::THE_PLUGIN_IS_TOO_LARGE.get()))?;
        files.push((path, data));
    }
    let file = |name: &str| files.iter().find(|(p, _)| p == Path::new(name)).map(|(_, d)| d);
    let manifest = file("manifest.json").ok_or_else(|| CoreError::plugin(t::plugins::THE_PLUGIN_HAS_NO_MANIFEST_JSON.get()))?;
    let manifest = Manifest::parse(&String::from_utf8_lossy(manifest))?;
    if manifest.id != id || manifest.version != *version {
        return Err(CoreError::plugin(t::plugins::THE_PLUGIN_ISNT_THE_ONE_THAT.get()));
    }
    if file("plugin.js").is_none() {
        return Err(CoreError::plugin(t::plugins::THE_PLUGIN_HAS_NO_PLUGIN_JS.get()));
    }

    let staging = trackers.join(format!(".installing-{}", manifest.id));
    let _ = fs::remove_dir_all(&staging);
    for (path, data) in &files {
        let to = staging.join(path);
        fs::create_dir_all(to.parent().unwrap_or(&staging))?;
        fs::write(to, data)?;
    }
    let target = trackers.join(&manifest.id);
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(&staging, &target)?;
    Ok(manifest)
}
