//! Libraries that aren't open: what is in them, and what they need before they can be used again.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, OpenFlags, params};

use crate::error::{CoreError, Result};
use crate::t;
use super::backup_tables::count_library;
use super::{MIGRATIONS, Store};

/// Opens an existing database without changing anything in it.
fn open_file(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(db)
}

/// The numbers of series and of trackers with series, or an error if this version of the app can't read the library.
pub fn count_series(path: &Path) -> Result<(u32, u32)> {
    let db = open_file(path)?;
    if db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? > MIGRATIONS.len() as i64 {
        return Err(CoreError::internal(t::errors::THIS_DATA_IS_FROM_A_NEWER_VERSION.get()));
    }
    // A library of an older version has other tables, but always this one.
    count_library(&db).or_else(|_| Ok(db.query_row("SELECT count(*), 0 FROM library", [], |r| Ok((r.get(0)?, r.get(1)?)))?))
}

/// Copies the write-ahead log into the database and deletes it, so that the library is a single file that can be renamed. Waits up to `timeout`
/// for other connections, because the last one to close deletes the log by its name, which could be that of another library by then.
pub fn fold_log(path: &Path, timeout: Duration) -> Result<()> {
    let started_at = Instant::now();
    let db = open_file(path)?;
    loop {
        match db.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get::<_, String>(0)) {
            Ok(mode) if mode == "delete" => return Ok(()),
            Err(e) if !matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)) => return Err(e.into()),
            _ if started_at.elapsed() >= timeout => return Err(CoreError::internal("The library is still in use")),
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

impl Store {
    /// Opens a library to look at it, but not one that would have to be converted first.
    pub fn open_current(path: &Path) -> Result<Self> {
        let version: i64 = open_file(path)?.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == MIGRATIONS.len() as i64 { Self::open(path) } else { Err(CoreError::internal("The library is from another version")) }
    }
    /// Takes over the plugins and extensions that are installed on this device, because all libraries share their files. Those that are gone are
    /// forgotten. What the user has of them stays, so that everything is there again once they are installed.
    pub fn adopt_installed(&self, current: &Store, has_tracker: impl Fn(&str) -> bool, has_extension: impl Fn(&str) -> bool) -> Result<()> {
        type Installation = (String, String, String);
        let installed: HashMap<String, Installation> = {
            let db = current.db();
            let mut q = db.prepare("SELECT id, version, sha256, files FROM trackers")?;
            q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.collect::<Result<_, _>>()?
        };
        for tracker in self.trackers()? {
            if let Some((version, sha256, files)) = installed.get(&tracker.id) {
                self.db().execute("UPDATE trackers SET version = ?2, sha256 = ?3, files = ?4 WHERE id = ?1", params![tracker.id, version, sha256, files])?;
            } else if !has_tracker(&tracker.id) {
                self.db().execute("DELETE FROM trackers WHERE id = ?1", [&tracker.id])?;
            }
        }
        let extensions = current.extensions()?;
        for extension in self.extensions()? {
            if let Some(installed) = extensions.iter().find(|e| e.package == extension.package) {
                self.save_extension(installed)?;
            } else if !has_extension(&extension.file) {
                self.remove_extension(&extension.package)?;
            }
        }
        Ok(())
    }
}
