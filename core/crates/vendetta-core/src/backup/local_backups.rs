//! Automatic backups in the app's private folder.
//!
//! All libraries on the device have their backups there. Each file is named after its time and the id of its library, because a library may only
//! count, copy and delete its own.

use std::fs::{self, DirEntry};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::log::LogArea;
use crate::backup::set_aside::move_library_aside;
use crate::Vendetta;
use crate::device_state::read_device_state;
use crate::error::{CoreError, Result};
use crate::settings::options::BackupInterval;
use crate::store::{LIBRARY_KEY, list_copies, random_id, restore_copy, now};
use crate::t;
use crate::texts::Text;

/// Kept in addition to the regular backups, so that they never replace one of those.
const MAX_WAYS_BACK: usize = 3;

/// What the app does after it created a backup as a way back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WayBack {
    Restoring,
    Joining,
    Importing,
}
impl WayBack {
    const ALL: [Self; 3] = [Self::Restoring, Self::Joining, Self::Importing];

    /// The end of the file name, before ".gz". Versions before 0.2 don't list these files.
    fn suffix(self) -> &'static str {
        match self {
            Self::Restoring => ".before-restore",
            Self::Joining => ".before-join",
            Self::Importing => ".before-import",
        }
    }
    fn label(self) -> Text {
        match self {
            Self::Restoring => t::backup::BEFORE_RESTORING,
            Self::Joining => t::backup::BEFORE_JOINING,
            Self::Importing => t::backup::BEFORE_IMPORTING,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LocalBackup {
    /// Seconds since 1970, different for each backup. The file is named after it.
    pub created_at: i64,
    pub size: u64,
    /// What the app was about to do when it created this one as a way back, such as "Before Restoring", and whether it is of another library.
    pub label: Option<String>,
}
struct BackupFile {
    created_at: i64,
    size: u64,
    way_back: Option<WayBack>,
    /// The id of the library. Versions before 0.1.3 didn't write it.
    library: Option<String>,
    path: PathBuf,
}
impl BackupFile {
    fn from_file(file: &DirEntry) -> Option<Self> {
        let name = file.file_name();
        let name = name.to_str()?.strip_suffix(".gz")?;
        let marked = WayBack::ALL.into_iter().find_map(|w| Some((name.strip_suffix(w.suffix())?, w)));
        let (name, way_back) = marked.map_or((name, None), |(name, w)| (name, Some(w)));
        let (time, library) = name.split_once('-').map_or((name, None), |(time, library)| (time, Some(library.to_owned())));
        Some(Self { created_at: time.parse().ok()?, size: file.metadata().ok()?.len(), way_back, library, path: file.path() })
    }
    fn is_of(&self, library: &str) -> bool {
        self.library.as_deref().is_none_or(|l| l == library)
    }
    fn describe(self, library: Option<&str>) -> LocalBackup {
        let is_other = library.is_some_and(|library| !self.is_of(library));
        let labels: Vec<_> = self.way_back.map(|w| w.label().get()).into_iter().chain(is_other.then(|| t::backup::OF_ANOTHER_LIBRARY.get())).collect();
        LocalBackup { created_at: self.created_at, size: self.size, label: Some(labels.join(" · ")).filter(|l| !l.is_empty()) }
    }
}
fn file_name(created_at: i64, library: &str, way_back: Option<WayBack>) -> String {
    format!("{created_at}-{library}{}.gz", way_back.map_or("", WayBack::suffix))
}

/// Waits until the device has really saved it. Otherwise, an empty file could have the name of the backup after the battery ran out.
fn write_to_disk(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// Newest first.
fn list_backups(folder: &Path) -> Vec<BackupFile> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let mut backups: Vec<_> = files.flatten().filter_map(|f| BackupFile::from_file(&f)).collect();
    backups.sort_by_key(|b| -b.created_at);
    backups
}

/// Whether there is anything to go back to if the library can't be opened.
pub(crate) fn has_copies(data_dir: &Path) -> bool {
    !list_backups(&data_dir.join("backups")).is_empty() || !list_copies(data_dir).is_empty()
}

/// The newest backup of the library that was open last, for when it can't be opened, or of another one if it has none.
#[uniffi::export]
pub fn latest_backup_in(data_dir: String) -> Option<LocalBackup> {
    let folder = Path::new(&data_dir);
    let library = read_device_state(folder).library;
    let mut backups = list_backups(&folder.join("backups"));
    let index = backups.iter().position(|b| library.as_ref().is_none_or(|l| b.is_of(l))).unwrap_or(0);
    (index < backups.len()).then(|| backups.swap_remove(index).describe(library.as_deref()))
}

/// The time of the library copy that the app made before its last migration, in seconds since 1970, or `None` without a copy.
#[uniffi::export]
pub fn pre_update_library_date(data_dir: String) -> Option<i64> {
    list_copies(Path::new(&data_dir)).first().map(|(copied_at, _)| *copied_at)
}

/// Replaces the library with the copy from before the last migration, if the library can't be opened after an update. The current library is moved aside.
#[uniffi::export]
pub fn restore_pre_update_library(data_dir: String) -> Result<()> {
    restore_copy(Path::new(&data_dir), || move_library_aside(data_dir.clone()))
}

#[uniffi::export]
impl Vendetta {
    /// Newest first, also those of other libraries on this device.
    pub fn local_backups(&self) -> Vec<LocalBackup> {
        let library = self.library_id().inspect_err(|e| self.platform.log_problem(LogArea::Backups, e.log_text())).ok();
        list_backups(&self.backups_dir).into_iter().map(|b| b.describe(library.as_deref())).collect()
    }
    /// The one of this library to copy to the user's folder or server. A way back doesn't have what the app did after it.
    pub fn latest_regular_backup(&self) -> Option<LocalBackup> {
        self.latest_regular_backup_at(now()).map(|b| b.describe(None))
    }
    pub fn read_local_backup(&self, made_at: i64) -> Result<Vec<u8>> {
        Ok(fs::read(self.backup_path(made_at))?)
    }
    pub fn remove_local_backup(&self, made_at: i64) -> Result<()> {
        Ok(fs::remove_file(self.backup_path(made_at))?)
    }
    /// Creates a backup now, whatever interval is set, and deletes the oldest ones above the limit.
    pub fn create_local_backup(&self) -> Result<LocalBackup> {
        self.write_backup(now(), None)
    }
    /// Creates a backup if one is due. The apps call this on every start.
    pub fn create_local_backup_if_due(&self) -> Result<Option<LocalBackup>> {
        self.forget_abandoned_imports()?;
        self.claim_backups()?;
        self.write_backup_if_due(now())
    }
    /// Creates a backup before the user updates the app, unless automatic backups are turned off or the last one is recent.
    pub fn create_local_backup_before_update(&self) -> Result<Option<LocalBackup>> {
        if self.app_options()?.backup_interval == BackupInterval::Never {
            return Ok(None);
        }
        self.write_backup_if_older_than(now(), 3600)
    }
}
impl Vendetta {
    /// Made up for each library.
    pub(crate) fn library_id(&self) -> Result<String> {
        if let Some(id) = self.store.setting(LIBRARY_KEY)? {
            return Ok(id);
        }
        let id = random_id()?;
        self.store.set_setting(LIBRARY_KEY, Some(&id))?;
        Ok(id)
    }
    /// Gives this library the backups from before their names had an id. Otherwise the next library could count them as its own and delete them.
    fn claim_backups(&self) -> Result<()> {
        let _lock = self.backup_lock.lock().unwrap_or_else(|e| e.into_inner());
        let library = self.library_id()?;
        for backup in list_backups(&self.backups_dir).into_iter().filter(|b| b.library.is_none()) {
            // It stays everybody's then, which is no reason to go without a new backup.
            if let Err(e) = fs::rename(&backup.path, self.backups_dir.join(file_name(backup.created_at, &library, backup.way_back))).map_err(CoreError::from) {
                self.platform.log_warning(LogArea::Backups, format!("A backup couldn't be given to its library: {}", e.log_text()));
            }
        }
        Ok(())
    }
    /// Creates a backup as a way back. An empty library doesn't need one, unless settings are about to be replaced.
    pub(crate) fn create_way_back(&self, before: WayBack) -> Result<()> {
        if !self.store.is_empty()? || before == WayBack::Restoring && self.has_changed_settings()? {
            self.write_backup(now(), Some(before))?;
        }
        Ok(())
    }
    /// A backup with a later time than `at` is from when the clock was wrong. It only counts if there is no other.
    fn latest_regular_backup_at(&self, at: i64) -> Option<BackupFile> {
        let library = self.library_id().ok()?;
        let mut backups: Vec<_> = list_backups(&self.backups_dir).into_iter().filter(|b| b.way_back.is_none() && b.is_of(&library)).collect();
        let latest = backups.iter().position(|b| b.created_at <= at).unwrap_or(0);
        (latest < backups.len()).then(|| backups.swap_remove(latest))
    }
    fn backup_path(&self, made_at: i64) -> PathBuf {
        list_backups(&self.backups_dir).into_iter().find(|b| b.created_at == made_at).map_or_else(|| self.backups_dir.join(format!("{made_at}.gz")), |b| b.path)
    }
    pub(super) fn write_backup(&self, at: i64, way_back: Option<WayBack>) -> Result<LocalBackup> {
        let result = self.write_backup_file(at, way_back);
        match &result {
            Ok(backup) => self.platform.log_note(LogArea::Backups, format!("Made a backup with {} KB{}", backup.size / 1000, if way_back.is_some() { " to be able to go back" } else { "" })),
            Err(e) => self.platform.log_problem(LogArea::Backups, format!("No backup could be made: {}", e.log_text())),
        }
        result
    }
    fn write_backup_file(&self, at: i64, way_back: Option<WayBack>) -> Result<LocalBackup> {
        let _lock = self.backup_lock.lock().unwrap_or_else(|e| e.into_inner());
        let (data, library) = (self.create_backup()?, self.library_id()?);
        fs::create_dir_all(&self.backups_dir)?;
        let created_at = (at..).find(|at| !self.backup_path(*at).exists()).unwrap_or(at);
        // The backup is written to a temporary file first, so that a partial file never looks like a backup.
        let temp_file = self.backups_dir.join("draft");
        let file = self.backups_dir.join(file_name(created_at, &library, way_back));
        // If the disk is full, the unfinished file would use up what is left.
        write_to_disk(&temp_file, &data).and_then(|()| fs::rename(&temp_file, file)).inspect_err(|_| drop(fs::remove_file(&temp_file)))?;
        let limit = self.app_options()?.max_backup_count.max(1) as usize;
        let mut backups = list_backups(&self.backups_dir);
        backups.retain(|b| b.is_of(&library));
        // Those from when the clock was wrong go first. Otherwise they would stay forever, and new ones would be deleted instead.
        backups.sort_by_key(|b| b.created_at > created_at);
        let (regular, ways_back): (Vec<_>, Vec<_>) = backups.into_iter().partition(|b| b.way_back.is_none());
        for backup in regular.iter().skip(limit).chain(ways_back.iter().skip(MAX_WAYS_BACK)) {
            // The new backup is there anyway.
            if let Err(e) = fs::remove_file(&backup.path).map_err(CoreError::from) {
                self.platform.log_warning(LogArea::Backups, format!("An old backup couldn't be deleted: {}", e.log_text()));
            }
        }
        if way_back.is_none() {
            self.record_automatic_backup(None, at);
        }
        Ok(LocalBackup { created_at, size: data.len() as u64, label: way_back.map(|w| w.label().get().to_owned()) })
    }
    pub(super) fn write_backup_if_due(&self, at: i64) -> Result<Option<LocalBackup>> {
        let seconds = match self.app_options()?.backup_interval {
            BackupInterval::Never => return Ok(None),
            BackupInterval::Day => 86_400,
            BackupInterval::Week => 7 * 86_400,
        };
        // One hour of tolerance keeps the time of day from moving later with every backup.
        self.write_backup_if_older_than(at, seconds - 3600).inspect_err(|e| self.record_automatic_backup(Some(e), at))
    }
    fn write_backup_if_older_than(&self, at: i64, seconds: i64) -> Result<Option<LocalBackup>> {
        let last = self.latest_regular_backup_at(at).map(|b| b.created_at);
        if last.is_some_and(|last| last <= at && at - last < seconds) {
            return Ok(None);
        }
        // An empty library doesn't need a backup, and an empty backup could replace a useful one.
        if self.store.is_empty()? {
            return Ok(None);
        }
        self.write_backup(at, None).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppOptions;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn backups_do_not_block_other_calls() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let shared_connection = core.store.db();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| sender.send(core.store.export_tables().unwrap()));
            let tables = receiver.recv_timeout(std::time::Duration::from_secs(20));
            drop(shared_connection);
            assert!(tables.is_ok(), "the backup waited for the shared connection");
        });
    }

    #[test]
    fn automatic_backups_follow_the_interval() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let day = |n: i64| 1_000_000 + n * 86_400;
        assert_eq!(core.write_backup_if_due(day(0)).unwrap(), None, "the library is empty");
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        assert!(core.write_backup_if_due(day(0)).unwrap().is_some());
        assert_eq!(core.write_backup_if_due(day(6)).unwrap(), None);
        core.set_app_options(AppOptions { backup_interval: BackupInterval::Day, max_backup_count: 3, ..core.app_options().unwrap() }).unwrap();
        for n in 1..6 {
            assert!(core.write_backup_if_due(day(n) - 60).unwrap().is_some());
        }
        let backups = core.local_backups();
        assert_eq!(backups.iter().map(|b| b.created_at).collect::<Vec<_>>(), [day(5) - 60, day(4) - 60, day(3) - 60]);
        assert_eq!(core.describe_backup(core.read_local_backup(backups[0].created_at).unwrap()).unwrap().parts[0].detail, "1 series");
        core.remove_local_backup(backups[0].created_at).unwrap();
        assert_eq!(core.local_backups().len(), 2);
        assert!(core.create_local_backup_before_update().unwrap().is_some());
        assert!(core.create_local_backup_before_update().unwrap().is_none(), "the last backup is new");
    }

    #[test]
    fn backups_from_the_future_do_not_replace_new_ones() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        core.set_app_options(AppOptions { max_backup_count: 2, ..core.app_options().unwrap() }).unwrap();
        // The clock was a year ahead.
        let (today, future) = (now(), now() + 365 * 86_400);
        core.write_backup(future, None).unwrap();
        core.write_backup(future + 1, None).unwrap();
        assert_eq!(core.latest_regular_backup().unwrap().created_at, future + 1, "it is all there is");
        let times = || core.local_backups().iter().map(|b| b.created_at).collect::<Vec<_>>();
        assert!(core.write_backup_if_due(today).unwrap().is_some());
        assert_eq!(times(), [future + 1, today]);
        assert_eq!(core.latest_regular_backup().unwrap().created_at, today);
        assert_eq!(core.write_backup_if_due(today + 60).unwrap(), None, "the last backup is new");
        assert!(core.write_backup_if_due(today + 7 * 86_400).unwrap().is_some());
        assert_eq!(times(), [today + 7 * 86_400, today]);
    }

    #[test]
    fn restoring_creates_a_marked_backup_first() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        let backup = core.create_local_backup().unwrap();
        futures::executor::block_on(core.restore_backup(core.read_local_backup(backup.created_at).unwrap(), None)).unwrap();
        let backups = core.local_backups();
        assert_eq!(backups.iter().map(|b| b.label.as_deref()).collect::<Vec<_>>(), [Some("Before Restoring"), None]);
        assert_ne!(backups[0].created_at, backups[1].created_at, "both have the same second");
        for b in &backups {
            assert_eq!(core.read_local_backup(b.created_at).unwrap().len() as u64, b.size);
            core.remove_local_backup(b.created_at).unwrap();
        }
        assert!(core.local_backups().is_empty());
        core.write_backup(now() - 8 * 86_400, None).unwrap();
        for way_back in WayBack::ALL {
            core.create_way_back(way_back).unwrap();
        }
        assert!(core.latest_regular_backup().unwrap().created_at < now() - 7 * 86_400, "the folder doesn't get a way back");
        assert!(core.write_backup_if_due(now()).unwrap().is_some(), "it doesn't replace the weekly backup");
    }

    #[test]
    fn ways_back_do_not_replace_regular_backups() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.set_app_options(AppOptions { max_backup_count: 5, ..core.app_options().unwrap() }).unwrap();
        for at in 1..=6 {
            core.write_backup(at, None).unwrap();
        }
        for (at, way_back) in (11..=16).zip(WayBack::ALL.into_iter().cycle()) {
            core.write_backup(at, Some(way_back)).unwrap();
        }
        let times = || core.local_backups().iter().map(|b| b.created_at).collect::<Vec<_>>();
        assert_eq!(times(), [16, 15, 14, 6, 5, 4, 3, 2]);
        core.write_backup(20, None).unwrap();
        assert_eq!(times(), [20, 16, 15, 14, 6, 5, 4, 3], "a regular one doesn't replace a way back either");
    }

    #[test]
    fn backups_can_be_created_at_the_same_time() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.set_app_options(AppOptions { max_backup_count: 20, ..core.app_options().unwrap() }).unwrap();
        std::thread::scope(|s| {
            for way_back in [None, None, None, Some(WayBack::Restoring)] {
                let core = &core;
                s.spawn(move || (0..5).for_each(|_| drop(core.write_backup(1000, way_back).unwrap())));
            }
        });
        let backups = core.local_backups();
        assert_eq!(backups.len(), 15 + MAX_WAYS_BACK);
        assert_eq!(backups.iter().map(|b| b.created_at).collect::<std::collections::HashSet<_>>().len(), backups.len(), "each has its own time");
        for backup in backups {
            assert_eq!(crate::backup::backup_error(&core.read_local_backup(backup.created_at).unwrap()), None);
        }
    }
}
