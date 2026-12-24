//! Backups that make themselves, in the app's own folder.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Vendetta;
use crate::error::Result;
use crate::settings::options::BackupEvery;
use crate::store::now;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct KeptBackup {
    /// Seconds since 1970, which also names it.
    pub made_at: i64,
    pub size: u64,
}

fn all(folder: &Path) -> Vec<KeptBackup> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let mut found: Vec<_> = files
        .flatten()
        .filter_map(|f| Some(KeptBackup { made_at: f.file_name().to_str()?.strip_suffix(".gz")?.parse().ok()?, size: f.metadata().ok()?.len() }))
        .collect();
    found.sort_by_key(|b| -b.made_at);
    found
}

#[uniffi::export]
impl Vendetta {
    /// Newest first.
    pub fn kept_backups(&self) -> Vec<KeptBackup> {
        all(&self.backups_dir)
    }
    pub fn read_kept_backup(&self, made_at: i64) -> Result<Vec<u8>> {
        Ok(fs::read(self.kept(made_at))?)
    }
    pub fn remove_kept_backup(&self, made_at: i64) -> Result<()> {
        Ok(fs::remove_file(self.kept(made_at))?)
    }
    /// Makes one now, whatever the settings say, and lets go of the oldest.
    pub fn keep_backup(&self) -> Result<KeptBackup> {
        self.keep(now())
    }
    /// To ask whenever the app opens. Returns the new one, if it was time.
    pub fn keep_backup_if_due(&self) -> Result<Option<KeptBackup>> {
        self.keep_if_due(now())
    }
}
impl Vendetta {
    fn kept(&self, made_at: i64) -> PathBuf {
        self.backups_dir.join(format!("{made_at}.gz"))
    }
    fn keep(&self, at: i64) -> Result<KeptBackup> {
        let data = self.make_backup()?;
        fs::create_dir_all(&self.backups_dir)?;
        // A half-written one must not count as a backup.
        let draft = self.backups_dir.join("draft");
        fs::write(&draft, &data)?;
        fs::rename(&draft, self.kept(at))?;
        let limit = self.app_options()?.backups_kept.max(1) as usize;
        for old in all(&self.backups_dir).into_iter().skip(limit) {
            self.remove_kept_backup(old.made_at)?;
        }
        Ok(KeptBackup { made_at: at, size: data.len() as u64 })
    }
    fn keep_if_due(&self, at: i64) -> Result<Option<KeptBackup>> {
        let seconds = match self.app_options()?.backup_every {
            BackupEvery::Never => return Ok(None),
            BackupEvery::Day => 86_400,
            BackupEvery::Week => 7 * 86_400,
        };
        // An hour early is fine, so that the time of day doesn't creep forward.
        let last = all(&self.backups_dir).first().map(|b| b.made_at);
        if last.is_some_and(|last| last <= at && at - last < seconds - 3600) {
            return Ok(None);
        }
        // Nothing to lose yet. An empty one could push out one that matters.
        let tables = self.store.tables()?;
        if tables.library.is_empty() && tables.history.is_empty() && tables.links.is_empty() {
            return Ok(None);
        }
        self.keep(at).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppOptions;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn backups_make_themselves() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let day = |n: i64| 1_000_000 + n * 86_400;
        assert_eq!(core.keep_if_due(day(0)).unwrap(), None, "there is nothing in it");
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        assert!(core.keep_if_due(day(0)).unwrap().is_some());
        assert_eq!(core.keep_if_due(day(6)).unwrap(), None);
        core.set_app_options(AppOptions { backup_every: BackupEvery::Day, backups_kept: 3, ..core.app_options().unwrap() }).unwrap();
        for n in 1..6 {
            assert!(core.keep_if_due(day(n) - 60).unwrap().is_some());
        }
        let kept = core.kept_backups();
        assert_eq!(kept.iter().map(|b| b.made_at).collect::<Vec<_>>(), [day(5) - 60, day(4) - 60, day(3) - 60]);
        assert_eq!(core.describe_backup(core.read_kept_backup(kept[0].made_at).unwrap()).unwrap().series, 1);
        core.remove_kept_backup(kept[0].made_at).unwrap();
        assert_eq!(core.kept_backups().len(), 2);
    }
}
