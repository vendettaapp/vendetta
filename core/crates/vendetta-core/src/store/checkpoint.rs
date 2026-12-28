//! Checkpoints of the write-ahead log on a thread of their own.
//!
//! SQLite appends each commit to `vendetta.db-wal`, which is fast, and a checkpoint copies the log into the database later, which waits for
//! the disk: seconds on a busy one. By default the checkpoint runs inside of the commit that reaches 1000 pages, for example while the user
//! turns a page. With `wal_autocheckpoint` at 0 and this thread, no commit waits.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rusqlite::{Connection, Result};

use crate::log::{LogArea, LogLevel};
use super::{BUSY_TIMEOUT, open_connection};

/// In pages of 4 KB, the same as SQLite's default, because pages that aren't in the database yet can be lost in a power failure.
const CHECKPOINT_INTERVAL: i32 = 1000;
/// In pages. A longer log restarts even while the user reads. A shorter one restarts when the user leaves the app.
const MAX_LOG_LENGTH: i32 = 10_000;
/// How long a restart waits for open read transactions. It holds the write lock meanwhile.
const RESTART_TIMEOUT: Duration = Duration::from_millis(50);
/// How often a restart copies what was committed meanwhile, before it takes the write lock anyway.
const MAX_COPY_PASSES: usize = 5;

enum Command {
    Checkpoint,
    /// A checkpoint that also empties the log.
    Restart,
}

/// Sends commands to the thread, which ends when this and the connection's hook are dropped.
pub(super) struct Checkpoints {
    /// `None` while this is dropped.
    sender: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Checkpoints {
    pub fn restart_log(&self) {
        let _ = self.sender.as_ref().map(|s| s.send(Command::Restart));
    }
}
/// Waits until the thread has closed its connections. The last one to close deletes the log, and the files can belong to another library soon.
/// The connection with the hook must be closed before.
impl Drop for Checkpoints {
    fn drop(&mut self) {
        self.sender = None;
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

/// Starts the thread and replaces the connection's automatic checkpoints.
pub(super) fn start(db: &mut Connection, path: &Path) -> Result<Checkpoints> {
    let checkpointer = Checkpointer { db: open_connection(path)?, reader: open_connection(path)? };
    match std::fs::metadata(path.with_extension("db-wal")).map_or(0, |log| log.len()) {
        0 => checkpointer.write_log_header()?,
        // A migration can leave a log that is larger than the database. Nobody uses the app yet, so this is the best time to wait.
        size if size > CHECKPOINT_INTERVAL as u64 * 4096 => {
            checkpointer.restart_log()?;
        }
        _ => {}
    }
    let (sender, commands) = mpsc::channel();
    let (hook_sender, mut last_length) = (sender.clone(), 0);
    db.wal_hook(Some(move |_: &mut _, length: i32| {
        last_length = last_length.min(length);
        if length - last_length >= CHECKPOINT_INTERVAL {
            last_length = length;
            let _ = hook_sender.send(if length >= MAX_LOG_LENGTH { Command::Restart } else { Command::Checkpoint });
        }
        Ok(())
    }))?;
    let thread = thread::Builder::new().name("checkpoints".into()).spawn(move || checkpointer.run(&commands)).map_err(|e| rusqlite::Error::UserFunctionError(e.into()))?;
    Ok(Checkpoints { sender: Some(sender), thread: Some(thread) })
}

struct Checkpointer {
    db: Connection,
    /// Holds a read transaction since the last checkpoint. SQLite can't restart the log while a transaction reads it, and the first commit
    /// after a restart syncs the log's header, which waits for the disk.
    reader: Connection,
}

impl Checkpointer {
    fn run(self, commands: &Receiver<Command>) {
        while let Ok(command) = commands.recv() {
            // Commands pile up while the disk is slow. One checkpoint does for all of them.
            let restarts = std::iter::once(command).chain(commands.try_iter()).fold(false, |restarts, c| restarts || matches!(c, Command::Restart));
            let result = if restarts { self.restart_log() } else { self.checkpoint().map(drop) };
            if let Err(e) = result {
                crate::log::write_log(LogLevel::Problem, LogArea::Library, format!("The changes couldn't be copied into the database: {e}"));
            }
        }
    }
    /// Copies the log into the database. Other connections can read and write meanwhile.
    fn checkpoint(&self) -> Result<LogState> {
        if !self.reader.is_autocommit() {
            let state = self.run_checkpoint("PASSIVE")?;
            if state.is_copied() {
                return Ok(state);
            }
        }
        // A checkpoint copies only up to the oldest open transaction, so the reader has to move on. The log can't restart in between,
        // because it has pages that aren't copied yet.
        self.end_read()?;
        self.reader.execute_batch("BEGIN; SELECT count(*) FROM sqlite_schema")?;
        self.run_checkpoint("PASSIVE")
    }
    /// Does nothing if another connection reads for longer than `RESTART_TIMEOUT`, such as a backup. The next command tries again.
    fn restart_log(&self) -> Result<()> {
        // TRUNCATE copies and syncs the rest of the log while it holds the write lock, and commits wait for that. So everything is copied
        // before, also what was committed while an earlier pass waited for the disk.
        let mut state = self.checkpoint()?;
        for _ in 1..MAX_COPY_PASSES {
            let last = std::mem::replace(&mut state, self.checkpoint()?);
            if state.copied == last.copied {
                break;
            }
        }
        if !state.is_copied() {
            return Ok(());
        }
        self.end_read()?;
        self.db.busy_timeout(RESTART_TIMEOUT)?;
        let result = self.run_checkpoint("TRUNCATE");
        self.db.busy_timeout(BUSY_TIMEOUT)?;
        result?;
        // Also if the log didn't restart: its last page isn't copied then, so that no commit of the user restarts it.
        self.write_log_header()
    }
    /// Writes the version that is there already, so that no commit of the user has to sync the header.
    fn write_log_header(&self) -> Result<()> {
        let version: i64 = self.db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        self.db.pragma_update(None, "user_version", version)
    }
    fn end_read(&self) -> Result<()> {
        if self.reader.is_autocommit() { Ok(()) } else { self.reader.execute_batch("ROLLBACK") }
    }
    fn run_checkpoint(&self, mode: &str) -> Result<LogState> {
        self.db.query_row(&format!("PRAGMA wal_checkpoint({mode})"), [], |r| Ok(LogState { length: r.get(1)?, copied: r.get(2)? }))
    }
}

/// In pages.
struct LogState {
    length: i64,
    /// How many of them are in the database.
    copied: i64,
}
impl LogState {
    fn is_copied(&self) -> bool {
        self.copied == self.length
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;
    use crate::library::history::ChapterProgress;
    use crate::model::SeriesItem;
    use crate::tests::Fixture;
    use crate::Vendetta;

    /// Set in the process that `run_with_library` starts.
    #[cfg(target_os = "linux")]
    const MODE: &str = "CHECKPOINT_MODE";

    fn paths(f: &Fixture) -> [PathBuf; 2] {
        ["vendetta.db", "vendetta.db-wal"].map(|name| Path::new(&f.data()).join(name))
    }
    /// The salt in the log's header, which changes with every restart.
    fn log_salt(log: &Path) -> Vec<u8> {
        std::fs::read(log).unwrap().into_iter().skip(16).take(8).collect()
    }
    fn record_page(core: &Vendetta, page: u32) {
        let reading = ChapterProgress { chapter: format!("c{}", page / 20), name: "Chapter".into(), page: page % 20, page_offset: 0.0, page_count: 30, is_finished: false, read_at: 0 };
        core.record_reading("t".into(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, reading, 5).unwrap();
    }
    fn wait_until(condition: &str, is_met: impl Fn() -> bool) {
        let start = Instant::now();
        while !is_met() {
            assert!(start.elapsed() < Duration::from_secs(60), "{condition}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn reading_does_not_wait_for_checkpoints() {
        let f = Fixture::new();
        let core = f.open();
        let [file, log] = paths(&f);
        let (first, size) = (log_salt(&log), || std::fs::metadata(&file).unwrap().len());
        // Several times enough for a checkpoint.
        for part in 1..4_u8 {
            let before = size();
            core.store.cache_page("t", &format!("{part}"), &"x".repeat(CHECKPOINT_INTERVAL as usize * 4096)).unwrap();
            wait_until("the checkpoint reaches the database", || size() > before + CHECKPOINT_INTERVAL as u64 * 4000);
            // The whole log is in the database, so without the reader this commit would restart it.
            (0..5).for_each(|page| record_page(&core, page));
            assert_eq!(log_salt(&log), first, "recording a page restarted the log");
        }
        // The user leaves the app.
        core.save_open_chapter(None).unwrap();
        wait_until("the log restarts", || (1..100_000).contains(&std::fs::metadata(&log).unwrap().len()) && log_salt(&log) != first);
        let second = log_salt(&log);
        record_page(&core, 6);
        assert_eq!(log_salt(&log), second, "the first page after a restart restarted it again");
    }

    #[test]
    fn closed_library_leaves_no_log() {
        let f = Fixture::new();
        for page in 0..20 {
            record_page(&f.open(), page);
            assert!(!paths(&f)[1].exists(), "the thread still has the library open");
        }
    }

    #[test]
    fn log_length_is_limited() {
        let f = Fixture::new();
        let core = f.open();
        let [_, log] = paths(&f);
        let first = log_salt(&log);
        let page = "x".repeat(MAX_LOG_LENGTH as usize * 1000);
        (0..6).for_each(|part| core.store.cache_page("t", &format!("{part}"), &page).unwrap());
        wait_until("the log restarts", || log_salt(&log) != first && std::fs::metadata(&log).unwrap().len() < MAX_LOG_LENGTH as u64 * 1000);
    }

    /// Runs a test of this file again in another process, where `code` replaces functions of the system.
    #[cfg(target_os = "linux")]
    fn run_with_library(test: &str, code: &str, mode: &str) -> std::process::Output {
        let dir = tempfile::tempdir().unwrap();
        let (source, library) = (dir.path().join("disk.c"), dir.path().join("disk.so"));
        std::fs::write(&source, format!("#define _GNU_SOURCE\n#include <unistd.h>\n#include <sys/syscall.h>\n{code}")).unwrap();
        assert!(std::process::Command::new("cc").args(["-shared", "-fPIC", "-o"]).args([&library, &source]).status().unwrap().success());
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([&format!("store::checkpoint::tests::{test}"), "--exact", "--include-ignored", "--nocapture"]).env(MODE, mode).env("LD_PRELOAD", &library).output().unwrap()
    }

    /// Each sync takes `SYNC` here and never reaches the disk, and only the time that SQLite waits for a lock counts. So it makes no difference
    /// whether the real disk is busy.
    #[cfg(target_os = "linux")]
    #[test]
    fn restarts_do_not_make_commits_wait_for_the_disk() {
        use std::sync::{Arc, Mutex};
        const SYNC: Duration = Duration::from_millis(500);
        if std::env::var(MODE).is_err() {
            let code = format!("int fsync(int f) {{ usleep({0}); return 0; }}\nint fdatasync(int f) {{ usleep({0}); return 0; }}\n", SYNC.as_micros());
            let out = run_with_library("restarts_do_not_make_commits_wait_for_the_disk", &code, "slow");
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr));
            return;
        }
        let f = Fixture::new();
        let core = f.open();
        let [file, log] = paths(&f);
        let waited = Arc::new(Mutex::new(Duration::ZERO));
        let total = waited.clone();
        core.store.db().busy_handler(Some(move |_| {
            let start = Instant::now();
            thread::sleep(Duration::from_millis(1));
            *total.lock().unwrap() += start.elapsed();
            true
        })).unwrap();
        let wait_of = |page| {
            *waited.lock().unwrap() = Duration::ZERO;
            record_page(&core, page);
            *waited.lock().unwrap()
        };

        record_page(&core, 0);
        let first = log_salt(&log);
        core.save_open_chapter(None).unwrap();
        // The restart copies the log first, which takes two syncs. This page comes too late for that and is copied while the next one is recorded.
        thread::sleep(SYNC / 2);
        record_page(&core, 1);
        thread::sleep(SYNC * 2);
        let wait = wait_of(2);
        // Only the sync of the new log's header has to hold the lock.
        assert!(wait < SYNC * 3 / 2, "a page waited {wait:?} for the copy of another one");
        wait_until("the log restarts", || std::fs::metadata(&log).unwrap().len() > 0 && log_salt(&log) != first);

        // Waits for the end of the restart.
        record_page(&core, 3);
        let long_read = open_connection(&file).unwrap();
        long_read.execute_batch("BEGIN; SELECT count(*) FROM marks").unwrap();
        let length = || std::fs::metadata(&log).unwrap().len();
        let before = length();
        core.save_open_chapter(None).unwrap();
        wait_until("the thread writes to the log", || length() > before);
        let wait = wait_of(4);
        assert!(wait < SYNC / 2, "a page waited {wait:?} for a restart that didn't work because of the open read transaction");
    }

    /// `nb test page_times_on_a_slow_disk -- --ignored`. It always fails, so that the test runner prints the times.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "prints times and always fails"]
    fn page_times_on_a_slow_disk() {
        if let Ok(mode) = std::env::var(MODE) {
            let f = Fixture::new();
            let core = f.open();
            match mode.as_str() {
                "sqlite-default" => core.store.db().pragma_update(None, "wal_autocheckpoint", 1000).unwrap(),
                // Shows how much the computer itself varies.
                "none" => core.store.db().pragma_update(None, "wal_autocheckpoint", 0).unwrap(),
                _ => {}
            }
            let mut times: Vec<_> = (0..2000).map(|page| {
                thread::sleep(Duration::from_millis(5));
                let start = Instant::now();
                record_page(&core, page);
                start.elapsed().as_secs_f64() * 1000.0
            }).collect();
            times.sort_by(f64::total_cmp);
            println!("{mode}: median {:.2} ms, slowest {:.0} ms, {} over 100 ms, {:.1} s in total", times[1000], times[1999], times.iter().filter(|t| **t > 100.0).count(), times.iter().sum::<f64>() / 1000.0);
            return;
        }
        let code = "int fsync(int f) { sleep(1); return syscall(SYS_fsync, f); }\nint fdatasync(int f) { sleep(1); return syscall(SYS_fdatasync, f); }\n";
        let mut report = String::new();
        for mode in ["sqlite-default", "own-thread", "none"] {
            report += &String::from_utf8_lossy(&run_with_library("page_times_on_a_slow_disk", code, mode).stdout);
        }
        panic!("{report}");
    }
}
