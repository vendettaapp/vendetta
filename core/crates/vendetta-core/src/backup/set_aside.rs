//! Libraries that were set aside, because the app started with an empty one or opened another one in their place.
//!
//! Each one is a file `aside-TIME.db` next to the open library. Downloads, custom covers, plugins and extensions are in folders that all
//! libraries share, and logins in the secure storage are as well.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::Vendetta;
use crate::backup::parts::describe_library;
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogLevel, write_log};
use crate::store::{RESTORED_COPY, Store, count_series, fold_log, list_copies, now};
use crate::t;

/// Where a library is copied to be exported. Deleted afterwards.
const EXPORT_FOLDER: &str = "export";
/// How long opening another library waits for calls that still use the current one.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SetAsideLibrary {
    /// Seconds since 1970, different for each. The file is named after it.
    pub set_aside_at: i64,
    /// In bytes.
    pub size: u64,
    /// Such as "12 series", or that the library can't be opened.
    pub detail: String,
    /// Whether this version of the app can read it. If not, its file can still be exported, for somebody who can repair it.
    pub is_readable: bool,
}

fn aside_path(folder: &Path, at: i64) -> PathBuf {
    folder.join(format!("aside-{at}.db"))
}
/// While it is being opened, see `finish_replacing`.
fn next_path(folder: &Path, at: i64) -> PathBuf {
    folder.join(format!("next-{at}.db"))
}
/// The times of the files with this prefix, newest first.
fn times_of(folder: &Path, prefix: &str) -> Vec<i64> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let mut times: Vec<_> = files.flatten().filter_map(|f| f.file_name().to_str()?.strip_prefix(prefix)?.strip_suffix(".db")?.parse().ok()).collect();
    times.sort_by_key(|at| std::cmp::Reverse(*at));
    times
}
/// Copies a library with its write-ahead log to a folder of its own, because opening it can create files next to it.
fn copy_library(library: &Path, folder: &Path) -> Result<PathBuf> {
    let _ = fs::remove_dir_all(folder);
    fs::create_dir_all(folder)?;
    let copy = folder.join("vendetta.db");
    fs::copy(library, &copy)?;
    let log = |path: &Path| format!("{}-wal", path.display());
    if Path::new(&log(library)).exists() {
        fs::copy(log(library), log(&copy))?;
    }
    Ok(copy)
}
/// Renames a library with its write-ahead log, which can have the latest changes.
fn rename_library(from: &Path, to: &Path) -> Result<()> {
    // Usually this leaves a single file, so that it can't be separated from its log. A damaged library is only renamed.
    let _ = fold_log(from, Duration::from_millis(500));
    for suffix in ["", "-wal", "-shm"] {
        let path = |path: &Path| PathBuf::from(format!("{}{suffix}", path.display()));
        match fs::rename(path(from), path(to)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Renames the files of a library that can't be opened, so that the app can start with a new one. They aren't deleted, because the data may be recoverable.
#[uniffi::export]
pub fn move_library_aside(data_dir: String) -> Result<()> {
    let folder = Path::new(&data_dir);
    write_log(LogLevel::Warning, LogArea::Library, "The library is moved aside, to begin with another one".into());
    // A second one in the same second must not replace the first.
    let moved_at = (now()..).find(|at| !aside_path(folder, *at).exists()).unwrap_or_default();
    rename_library(&folder.join("vendetta.db"), &aside_path(folder, moved_at))
}

/// Finishes replacing the library if the app was closed in the middle of it, or takes it back if it had only begun. Otherwise the app would
/// start with an empty library.
pub(crate) fn finish_replacing(folder: &Path) {
    let _ = fs::remove_dir_all(folder.join(EXPORT_FOLDER));
    let library = folder.join("vendetta.db");
    let mut unfinished = times_of(folder, "next-");
    let mut result = Ok(());
    if !library.exists() {
        // The current library is only moved aside once the other file is complete.
        let next = Some(folder.join(RESTORED_COPY)).filter(|copy| copy.exists()).or_else(|| (!unfinished.is_empty()).then(|| next_path(folder, unfinished.remove(0))));
        result = next.map_or(Ok(()), |next| fs::rename(next, library));
    }
    for at in unfinished {
        result = result.and(fs::rename(next_path(folder, at), aside_path(folder, at)));
    }
    if let Err(e) = result {
        write_log(LogLevel::Problem, LogArea::Library, format!("Another library couldn't be opened to the end: {e}"));
    }
}

#[uniffi::export]
impl Vendetta {
    /// Newest first.
    pub fn set_aside_libraries(&self) -> Vec<SetAsideLibrary> {
        let folder = self.data_dir();
        times_of(folder, "aside-").into_iter().filter_map(|at| {
            let path = aside_path(folder, at);
            let series_count = count_series(&path);
            Some(SetAsideLibrary {
                set_aside_at: at,
                size: fs::metadata(&path).ok()?.len(),
                is_readable: series_count.is_ok(),
                detail: series_count.map_or_else(|_| t::backup::CANT_BE_OPENED.get().to_owned(), |(series, libraries)| describe_library(series, libraries)),
            })
        }).collect()
    }

    /// Closes this library, sets it aside and puts the other one in its place. The app has to open the library again afterwards, whether this
    /// worked or not. If the other library can't be opened, the current one stays.
    pub fn open_set_aside_library(&self, set_aside_at: i64) -> Result<()> {
        let result = self.replace_with_set_aside(set_aside_at);
        match &result {
            Ok(()) => self.platform.log_note(LogArea::Library, "A library that was set aside is opened instead of the current one"),
            Err(e) => self.platform.log_problem(LogArea::Library, format!("A library that was set aside couldn't be opened: {}", e.log_text())),
        }
        result
    }

    /// The library as a backup file, sealed if the user set a password. If it can't be read, this is the file itself.
    pub fn export_set_aside_library(&self, set_aside_at: i64) -> Result<Vec<u8>> {
        let path = aside_path(self.data_dir(), set_aside_at);
        if count_series(&path).is_err() {
            return Ok(fs::read(path)?);
        }
        // A library of an older version is converted when it is opened, which must not happen to the only file of it.
        let folder = self.data_dir().join(EXPORT_FOLDER);
        let result = copy_library(&path, &folder).and_then(|copy| self.with_other_store(Store::open(&copy)?).create_backup());
        let _ = fs::remove_dir_all(folder);
        self.seal_backup(result?)
    }

    /// Deletes a library that was set aside, with the downloads and files that only this one has.
    pub fn remove_set_aside_library(&self, set_aside_at: i64) -> Result<()> {
        let path = aside_path(self.data_dir(), set_aside_at);
        // Without them if anything fails, because a full device is the most likely reason to delete it.
        let shared_files = self.shared_files(Some(set_aside_at)).unwrap_or_default();
        fs::remove_file(&path)?;
        for suffix in ["-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", path.display()));
        }
        self.platform.log_note(LogArea::Library, "Deleted a library that was set aside");
        if shared_files.is_empty() {
            return Ok(());
        }
        let mut used_files = self.shared_files(None)?;
        for at in times_of(self.data_dir(), "aside-") {
            // Without knowing what another library uses, everything stays.
            let Ok(files) = self.shared_files(Some(at)) else { return Ok(()) };
            used_files.extend(files);
        }
        for file in shared_files.difference(&used_files) {
            let _ = if file.is_dir() { fs::remove_dir_all(file) } else { fs::remove_file(file) };
        }
        self.delete_unused_images()
    }
}

impl Vendetta {
    pub(crate) fn data_dir(&self) -> &Path {
        self.trackers_dir.parent().unwrap_or(&self.trackers_dir)
    }
    pub(crate) fn has_set_aside_library(&self) -> bool {
        !times_of(self.data_dir(), "aside-").is_empty()
    }
    fn with_other_store(&self, store: Store) -> Self {
        Self::with_store(self.platform.clone(), self.data_dir(), store, self.locale.clone(), None)
    }

    fn replace_with_set_aside(&self, at: i64) -> Result<()> {
        let folder = self.data_dir();
        let (path, next) = (aside_path(folder, at), next_path(folder, at));
        let copies_of_current = list_copies(folder);
        // Opening it here also converts a library of an older version, so everything that can fail does so while the current library is still open.
        count_series(&path)?;
        let other = self.with_other_store(Store::open(&path)?);
        other.store.adopt_installed(&self.store, |id| self.trackers_dir.join(id).exists(), |file| self.extensions_dir.join(file).exists())?;
        self.prepare_device_state_for(&other)?;
        drop(other);
        fold_log(&path, CLOSE_TIMEOUT)?;

        let library = folder.join("vendetta.db");
        self.store.close()?;
        fold_log(&library, CLOSE_TIMEOUT)?;
        fs::rename(&path, &next)?;
        let result = move_library_aside(folder.to_string_lossy().into_owned()).and_then(|()| Ok(fs::rename(&next, &library)?));
        result.inspect_err(|_| finish_replacing(folder))?;
        // The library of before an update would come back in place of another one. This one could be opened, so it doesn't need the copy.
        for (_, copy) in copies_of_current {
            let _ = fs::remove_file(copy);
        }
        Ok(())
    }

    /// The folders of downloads and the files of the user that a library has, or the open one with `None`.
    fn shared_files(&self, set_aside_at: Option<i64>) -> Result<HashSet<PathBuf>> {
        let other = set_aside_at.map(|at| Ok::<_, CoreError>(self.with_other_store(Store::open_current(&aside_path(self.data_dir(), at))?))).transpose()?;
        let core = other.as_ref().unwrap_or(self);
        let mut files: HashSet<_> = core.store.local_chapters()?.into_iter().map(|c| self.files_dir.join(c.file)).collect();
        files.extend(core.all_download_folders()?);
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::local_backups::latest_backup_in;
    use crate::tests::Fixture;
    use crate::{Account, AppOptions, SeriesItem, Tracking};
    use futures::executor::block_on;
    use serde_json::json;

    fn t() -> String {
        "test".into()
    }
    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: format!("Series {id}"), ..Default::default() }
    }
    fn add(core: &Vendetta, ids: &[&str]) {
        ids.iter().for_each(|id| core.set_tracking(t(), item(id), Some(Tracking::default())).unwrap());
    }
    fn titles(core: &Vendetta) -> Vec<String> {
        core.library(t()).unwrap().into_iter().map(|e| e.item.title).collect()
    }
    /// The app starts with an empty library, after it was closed.
    fn start_empty(f: &Fixture) -> std::sync::Arc<Vendetta> {
        move_library_aside(f.data()).unwrap();
        f.open()
    }

    #[test]
    fn unreadable_library_can_be_moved_aside() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        core.create_local_backup().unwrap();
        drop(core);
        let folder = fixture.data();
        let file = Path::new(&folder).join("vendetta.db");
        // The checkpoint thread closes the library last. That copies the log into the file and deletes it.
        while file.with_extension("db-wal").exists() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        fs::write(&file, "not a database".repeat(1200)).unwrap();
        let problem = || fixture.try_open().err().map(|e| e.to_string());
        assert_eq!(problem().as_deref(), Some(t::errors::THE_LIBRARY_IS_DAMAGED.get()));
        // SQLite would begin a new library in it.
        fs::write(&file, "").unwrap();
        assert_eq!(problem().as_deref(), Some(t::errors::THE_LIBRARY_IS_DAMAGED.get()));

        let copy = latest_backup_in(folder.clone()).unwrap();
        move_library_aside(folder.clone()).unwrap();
        let core = fixture.open();
        assert!(core.library("test".into()).unwrap().is_empty());
        futures::executor::block_on(core.restore_backup(core.read_local_backup(copy.created_at).unwrap(), None)).unwrap();
        assert_eq!(core.library("test".into()).unwrap().len(), 1);
        let aside: Vec<_> = fs::read_dir(folder).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("aside-")).collect();
        assert_eq!(aside.len(), 1, "the damaged file isn't deleted");
    }

    #[test]
    fn interrupted_first_start_is_no_damage() {
        let f = Fixture::new();
        fs::create_dir_all(f.data()).unwrap();
        fs::write(Path::new(&f.data()).join("vendetta.db"), "").unwrap();
        assert!(titles(&f.open()).is_empty());
    }

    #[test]
    fn libraries_can_be_exchanged_and_back() {
        let f = Fixture::new();
        let first = f.open();
        assert!(first.set_aside_libraries().is_empty());
        add(&first, &["a", "b"]);
        drop(first);
        let second = start_empty(&f);
        add(&second, &["c"]);
        let listed = second.set_aside_libraries();
        assert_eq!(listed.iter().map(|l| (l.detail.as_str(), l.is_readable, l.size > 0)).collect::<Vec<_>>(), [("2 series", true, true)]);

        // The app still has references to the old core, which can't change the new library.
        second.open_set_aside_library(listed[0].set_aside_at).unwrap();
        let third = f.open();
        assert_eq!(titles(&third), ["Series a", "Series b"]);
        assert!(second.create_backup().is_err() && second.set_tracking(t(), item("d"), Some(Tracking::default())).is_err());
        drop(second);
        add(&third, &["e"]);
        assert_eq!(titles(&third).len(), 3);
        let listed = third.set_aside_libraries();
        assert_eq!(listed.iter().map(|l| l.detail.as_str()).collect::<Vec<_>>(), ["1 series"], "the present one was set aside in turn");
        third.open_set_aside_library(listed[0].set_aside_at).unwrap();
        let fourth = f.open();
        assert_eq!((titles(&fourth), fourth.set_aside_libraries()[0].detail.as_str()), (vec!["Series c".to_owned()], "3 series"));
    }

    #[test]
    fn library_that_is_in_use_stays() {
        let f = Fixture::new();
        add(&f.open(), &["a"]);
        let core = start_empty(&f);
        add(&core, &["b"]);
        let path = Path::new(&f.data()).join("vendetta.db");
        let other_connection = rusqlite::Connection::open(&path).unwrap();
        other_connection.query_row("SELECT count(*) FROM library", [], |r| r.get::<_, i64>(0)).unwrap();
        assert!(fold_log(&path, Duration::from_millis(100)).is_err());
        drop(other_connection);
        core.store.close().unwrap();
        fold_log(&path, Duration::from_secs(20)).unwrap();
        assert!(!path.with_extension("db-wal").exists());
    }

    #[test]
    fn interrupted_exchange_is_finished_or_taken_back() {
        let f = Fixture::new();
        add(&f.open(), &["a"]);
        add(&start_empty(&f), &["b"]);
        let folder = PathBuf::from(f.data());
        let at = times_of(&folder, "aside-")[0];
        // Closed before the present library was moved.
        fs::rename(aside_path(&folder, at), next_path(&folder, at)).unwrap();
        let core = f.open();
        assert_eq!((titles(&core), core.set_aside_libraries().len()), (vec!["Series b".to_owned()], 1));
        drop(core);
        // Closed afterwards.
        fs::rename(aside_path(&folder, at), next_path(&folder, at)).unwrap();
        move_library_aside(f.data()).unwrap();
        let core = f.open();
        assert_eq!((titles(&core), core.set_aside_libraries().len()), (vec!["Series a".to_owned()], 1));
        drop(core);
        // The same while the library from before an update is restored.
        fs::rename(folder.join("vendetta.db"), folder.join(RESTORED_COPY)).unwrap();
        assert_eq!(titles(&f.open()), ["Series a"]);
    }

    #[test]
    fn two_libraries_can_be_set_aside_in_one_second() {
        let f = Fixture::new();
        for id in ["a", "b", "c"] {
            add(&f.open(), &[id]);
            move_library_aside(f.data()).unwrap();
        }
        assert_eq!(f.open().set_aside_libraries().len(), 3);
    }

    #[test]
    fn damaged_library_can_only_be_exported_and_deleted() {
        let f = Fixture::new();
        let core = f.open();
        add(&core, &["a"]);
        let path = aside_path(core.data_dir(), 5);
        fs::write(&path, "not a database".repeat(1200)).unwrap();
        let listed = core.set_aside_libraries();
        assert_eq!((listed[0].is_readable, listed[0].detail.as_str()), (false, t::backup::CANT_BE_OPENED.get()));
        assert_eq!(core.export_set_aside_library(5).unwrap(), fs::read(&path).unwrap());
        assert!(core.open_set_aside_library(5).is_err() && core.open_set_aside_library(6).is_err());
        assert_eq!(titles(&core), ["Series a"], "nothing was closed");
        core.remove_set_aside_library(5).unwrap();
        assert!(core.set_aside_libraries().is_empty());
        assert_eq!(titles(&f.open()), ["Series a"]);
    }

    #[test]
    fn exported_library_is_a_backup() {
        let f = Fixture::new();
        let core = f.open();
        add(&core, &["a", "b"]);
        core.set_app_options(AppOptions { columns: 4, ..core.app_options().unwrap() }).unwrap();
        drop(core);
        let core = start_empty(&f);
        core.set_backup_password(Some("horse".into())).unwrap();
        let at = core.set_aside_libraries()[0].set_aside_at;
        let file = core.export_set_aside_library(at).unwrap();
        assert!(core.describe_backup(file.clone()).is_err(), "it is sealed");
        block_on(core.restore_backup(core.unseal_backup(file, None).unwrap().unwrap(), None)).unwrap();
        assert_eq!((core.library(t()).unwrap().len(), core.app_options().unwrap().columns), (2, 4));
        assert_eq!(core.set_aside_libraries().len(), 1);
    }

    /// Plugins, extensions and logins are the same for all libraries.
    #[test]
    fn opened_library_fits_the_device() {
        let f = Fixture::new();
        let core = f.open();
        block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_tracker("gone", "1.0.0", "", "", "").unwrap();
        let account = |id: &str| Account { id: id.into(), name: id.into(), avatar: None };
        core.store.save_account("test", &account("me")).unwrap();
        add(&core, &["a"]);
        let server = |url: &str| serde_json::json!([{ "id": "komga", "kind": "komga", "url": url, "user": "me" }]).to_string();
        core.store.set_setting("servers", Some(&server("http://192.168.1.10:25600"))).unwrap();
        drop(core);

        f.publish_with("export default { page: () => ({ sections: [] }) };", serde_json::json!({ "version": "1.0.1" }));
        let core = start_empty(&f);
        block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_account("test", &account("me")).unwrap();
        core.store.set_setting("servers", Some(&server("http://192.168.1.10:25600"))).unwrap();
        core.open_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        let core = f.open();
        let tracker = core.trackers().unwrap().remove(0);
        assert_eq!((tracker.id.as_str(), tracker.version.as_str()), ("test", "1.0.1"), "its files are the ones of the newer version");
        assert!(tracker.account.is_some(), "it is the same account");
        assert!(!core.store.trackers().unwrap().iter().any(|t| t.id == "gone"));
        assert_eq!(core.servers().unwrap().len(), 1);

        // Now somebody else is signed in, and the server is another one.
        let at = core.set_aside_libraries()[0].set_aside_at;
        core.store.save_account("test", &account("you")).unwrap();
        core.record_login("test", Some("you")).unwrap();
        core.store.set_setting("servers", Some(&server("http://192.168.1.99:25600"))).unwrap();
        core.record_server_access(&core.servers().unwrap()[0]).unwrap();
        core.open_set_aside_library(at).unwrap();
        let core = f.open();
        assert!(core.trackers().unwrap().remove(0).account.is_none(), "its changes would go to the other account");
        assert!(core.servers().unwrap().is_empty(), "the password belongs to the other address");
    }

    fn sign_in(core: &Vendetta, id: &str) {
        core.store.save_account("test", &Account { id: id.into(), name: id.into(), avatar: None }).unwrap();
        core.record_login("test", Some(id)).unwrap();
    }

    /// The library in between knows nothing of the login that is stored.
    #[test]
    fn changes_never_go_to_the_account_of_another_library() {
        let f = Fixture::new();
        let core = f.open();
        block_on(core.install_tracker(t(), None)).unwrap();
        sign_in(&core, "me");
        add(&core, &["a"]);
        drop(core);
        let core = start_empty(&f);
        block_on(core.install_tracker(t(), None)).unwrap();
        sign_in(&core, "you");
        drop(core);
        let core = start_empty(&f);
        let libraries = core.set_aside_libraries();
        core.open_set_aside_library(libraries[1].set_aside_at).unwrap();
        let core = f.open();
        assert!(core.trackers().unwrap().remove(0).account.is_none());
        assert_eq!((core.store.pending_edits("test").unwrap().len(), titles(&core).len()), (1, 1), "they wait until the right account signs in");
        // The other library still has its login.
        core.open_set_aside_library(libraries[0].set_aside_at).unwrap();
        assert_eq!(f.open().trackers().unwrap().remove(0).account.unwrap().id, "you");
    }

    /// Versions before didn't store whose login it is.
    #[test]
    fn login_that_nobody_knows_belongs_to_somebody_else() {
        let f = Fixture::new();
        let core = f.open();
        block_on(core.install_tracker(t(), None)).unwrap();
        sign_in(&core, "me");
        drop(core);
        let core = start_empty(&f);
        fs::remove_file(core.data_dir().join("device.json")).unwrap();
        core.open_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        assert!(f.open().trackers().unwrap().remove(0).account.is_none());
    }

    #[test]
    fn each_library_has_its_own_backups() {
        let f = Fixture::new();
        let core = f.open();
        core.set_app_options(AppOptions { max_backup_count: 2, ..core.app_options().unwrap() }).unwrap();
        add(&core, &["a"]);
        // From a version that didn't name the library.
        let start = now() - 100;
        let own = core.write_backup(start, None).unwrap().created_at;
        fs::rename(core.backups_dir.join(format!("{own}-{}.gz", core.library_id().unwrap())), core.backups_dir.join(format!("{own}.gz"))).unwrap();
        assert_eq!(core.create_local_backup_if_due().unwrap(), None);
        drop(core);
        let core = start_empty(&f);
        core.set_app_options(AppOptions { max_backup_count: 2, ..core.app_options().unwrap() }).unwrap();
        add(&core, &["b"]);
        assert_eq!(core.latest_regular_backup(), None, "it would be copied under the name of this library");
        assert!(core.write_backup_if_due(start + 10).unwrap().is_some(), "the one of the other library doesn't count");
        let newest = (20..23).map(|n| core.write_backup(start + n, None).unwrap().created_at).last();
        let listed: Vec<_> = core.local_backups().into_iter().map(|b| b.label).collect();
        assert_eq!(listed, [None, None, Some(t::backup::OF_ANOTHER_LIBRARY.into())]);
        assert_eq!(latest_backup_in(f.data()).map(|b| b.created_at), newest);
        core.open_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        let core = f.open();
        assert_eq!(core.latest_regular_backup().map(|b| b.created_at), Some(own));
        drop(core);
        assert_eq!(latest_backup_in(f.data()).map(|b| b.created_at), Some(own), "the other one has a newer one");
    }

    #[test]
    fn backups_stay_sealed_in_every_library() {
        let f = Fixture::new();
        let core = f.open();
        add(&core, &["a"]);
        drop(core);
        let core = start_empty(&f);
        core.set_backup_password(Some("horse".into())).unwrap();
        core.open_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        let core = f.open();
        assert!(core.has_backup_password().unwrap());
        core.set_backup_password(None).unwrap();
        core.open_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        assert!(!f.open().has_backup_password().unwrap(), "it couldn't make copies without the password");
    }

    /// If the storage is full, the library can't get its id.
    #[test]
    fn passwords_never_go_to_another_address() {
        let f = Fixture::new();
        let core = f.open();
        let server = |url: &str| serde_json::json!([{ "id": "komga", "kind": "komga", "name": "K", "url": url }]).to_string();
        core.store.set_setting("servers", Some(&server("http://nas:1"))).unwrap();
        drop(core);
        let core = start_empty(&f);
        let at = core.set_aside_libraries()[0].set_aside_at;
        core.store.set_setting("servers", Some(&server("http://nas:2"))).unwrap();
        let current = core.servers().unwrap().remove(0);
        core.record_server_access(&current).unwrap();
        core.platform.set_secret("komga-server".into(), Some("hunter2468".into())).unwrap();
        assert_eq!(core.server_password(&current).as_deref(), Some("hunter2468"));
        assert_eq!(core.server_password(&crate::sources::servers::SourceServer { url: "http://nas:1".into(), ..current }), None);
        rusqlite::Connection::open(aside_path(Path::new(&f.data()), at)).unwrap().execute_batch(
            "DELETE FROM settings WHERE key = 'library-id';
            CREATE TRIGGER is_full BEFORE INSERT ON settings WHEN NEW.key = 'library-id' BEGIN SELECT RAISE(ABORT, 'full'); END;",
        ).unwrap();
        core.open_set_aside_library(at).unwrap();
        assert!(f.open().servers().unwrap().is_empty());
    }

    #[test]
    fn interruption_never_turns_the_backup_password_off() {
        let f = Fixture::new();
        let core = f.open();
        let draft = Path::new(&f.data()).join("device.json.draft");
        fs::create_dir(&draft).unwrap();
        assert!(core.set_backup_password(Some("horse".into())).is_err());
        let is_on = core.has_backup_password().unwrap();
        drop(core);
        fs::remove_dir(draft).unwrap();
        let core = f.open();
        assert_eq!(core.has_backup_password().unwrap(), is_on, "it changed without a word");
        // The app was closed after the first two steps.
        core.record_backup_sealing(true).unwrap();
        drop(core);
        assert!(f.open().has_backup_password().unwrap());
    }

    #[test]
    fn deleted_library_takes_only_its_own_files() {
        let f = Fixture::new();
        let picked = Path::new(&f.data()).with_file_name("picked");
        fs::create_dir_all(&picked).unwrap();
        let add_file = |core: &Vendetta, name: &str| {
            fs::write(picked.join("1.png"), name).unwrap();
            core.add_file(crate::PickedFile { path: picked.to_string_lossy().into_owned(), name: format!("{name} 1"), folders: vec![], is_temporary_copy: false }).unwrap();
        };
        let core = f.open();
        for name in ["Shared", "Old"] {
            add_file(&core, name);
        }
        let covers = core.covers_dir.clone();
        fs::create_dir_all(&covers).unwrap();
        fs::write(covers.join("of the old one"), "").unwrap();
        drop(core);
        let core = start_empty(&f);
        for name in ["Shared", "New"] {
            add_file(&core, name);
        }
        let count = || fs::read_dir(&core.files_dir).unwrap().count();
        core.delete_unused_images().unwrap();
        assert_eq!((count(), covers.join("of the old one").exists()), (3, true));
        core.remove_set_aside_library(core.set_aside_libraries()[0].set_aside_at).unwrap();
        assert_eq!((count(), covers.join("of the old one").exists()), (2, false));
        assert_eq!(core.local_files().unwrap().len(), 2);
    }
}
