//! A copy of the database from before a migration, in case the migration goes wrong.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::{CoreError, Result};
use super::now;

const RETENTION_DAYS: i64 = 30;
/// Is complete once there is no library anymore, see `restore_copy`.
pub const RESTORED_COPY: &str = "back.draft";
/// Unfinished files: a new copy with the journal that SQLite writes next to it, and a copy that is being restored.
const TEMP_FILES: [&str; 3] = ["before.draft", "before.draft-journal", RESTORED_COPY];

/// The setting with the id of a library.
pub const LIBRARY_KEY: &str = "library-id";
/// Eight hexadecimal digits.
pub fn random_id() -> Result<String> {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).map_err(CoreError::internal)?;
    Ok(format!("{:08x}", u32::from_be_bytes(bytes)))
}

/// The creation times and paths of the copies, newest first.
pub fn list_copies(folder: &Path) -> Vec<(i64, PathBuf)> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let time = |path: &Path| path.file_name()?.to_str()?.strip_prefix("before-")?.strip_suffix(".db")?.parse().ok();
    let mut copies: Vec<_> = files.flatten().filter_map(|f| Some((time(&f.path())?, f.path()))).collect();
    copies.sort_by_key(|(at, _)| -at);
    copies
}

/// Copies the database before a migration and deletes older copies.
pub(super) fn create(db: &Connection, path: &Path) -> Result<()> {
    let Some(folder) = path.parent() else { return Ok(()) };
    name_library(db)?;
    let temp_file = folder.join(TEMP_FILES[0]);
    delete_temp_files(path);
    if let Err(e) = db.execute("VACUUM INTO ?1", [temp_file.to_string_lossy()]) {
        // The disk is probably full, and an unfinished copy would use up what is left.
        delete_temp_files(path);
        return Err(e.into());
    }
    let copy = folder.join(format!("before-{}.db", now()));
    fs::rename(&temp_file, &copy)?;
    // Not by their times, because the clock may have been wrong when an older one was made.
    list_copies(folder).into_iter().filter(|(_, old)| *old != copy).try_for_each(|(_, old)| fs::remove_file(old))?;
    Ok(())
}
/// Gives the library its id already now. Otherwise the copy would get another one if it is opened again, and wouldn't know its own backups.
fn name_library(db: &Connection) -> Result<()> {
    let has_scopes = db.prepare("SELECT scope FROM settings LIMIT 0").is_ok();
    let values = if has_scopes { "('', ?1, ?2, 0)" } else { "(?1, ?2)" };
    db.execute(&format!("INSERT OR IGNORE INTO settings VALUES {values}"), [LIBRARY_KEY, &random_id()?])?;
    Ok(())
}
fn delete_temp_files(path: &Path) {
    for name in TEMP_FILES {
        let _ = fs::remove_file(path.with_file_name(name));
    }
}
/// Deletes old copies and files of interrupted runs.
pub(super) fn clean_up(path: &Path) {
    delete_temp_files(path);
    for (at, copy) in path.parent().map(list_copies).unwrap_or_default() {
        if at < now() - RETENTION_DAYS * 86_400 {
            let _ = fs::remove_file(copy);
        }
    }
}

/// Replaces the database with the newest copy. The database must be closed. `move_library_aside` is called once the copy was read completely.
pub fn restore_copy(folder: &Path, move_library_aside: impl FnOnce() -> Result<()>) -> Result<()> {
    let Some((_, copy)) = list_copies(folder).into_iter().next() else { return Ok(()) };
    let temp_file = folder.join(RESTORED_COPY);
    // The copy itself stays, because the next migration can fail again.
    if let Err(e) = fs::copy(copy, &temp_file).and_then(|_| fs::File::open(&temp_file)?.sync_all()) {
        let _ = fs::remove_file(&temp_file);
        return Err(e.into());
    }
    move_library_aside()?;
    Ok(fs::rename(temp_file, folder.join("vendetta.db"))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn unreadable_copy_keeps_current_library() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("vendetta.db"), "the library").unwrap();
        // Copying a folder like a file fails.
        fs::create_dir(folder.path().join("before-5.db")).unwrap();
        assert!(restore_copy(folder.path(), || panic!("the library is still needed")).is_err());
        assert_eq!(fs::read_to_string(folder.path().join("vendetta.db")).unwrap(), "the library");
        assert!(!folder.path().join(RESTORED_COPY).exists());
    }

    #[test]
    fn only_the_new_copy_stays() {
        let folder = tempfile::tempdir().unwrap();
        for at in [5, now() + 365 * 86_400] {
            fs::write(folder.path().join(format!("before-{at}.db")), "old").unwrap();
        }
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT)").unwrap();
        create(&db, &folder.path().join("vendetta.db")).unwrap();
        let copies = list_copies(folder.path());
        assert_eq!(copies.len(), 1);
        assert!(copies[0].0 <= now() && fs::read(&copies[0].1).unwrap() != b"old");
    }

    #[test]
    fn unfinished_copies_are_deleted() {
        let fixture = Fixture::new();
        drop(fixture.open());
        let temp_files = TEMP_FILES.map(|name| Path::new(&fixture.data()).join(name));
        temp_files.iter().for_each(|f| fs::write(f, "unfinished").unwrap());
        fixture.open();
        assert!(temp_files.iter().all(|f| !f.exists()));
    }
}
