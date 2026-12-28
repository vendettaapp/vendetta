//! The files of the log and their format. Lines are only added at the end, so that nothing is lost if the app is ended meanwhile.
//!
//! An entry is `@milliseconds⇥level area⇥text`. `*removed⇥count:last⇥…` changes the entries before it, see `Fold`. Versions before 0.1.2 wrote
//! `seconds⇥text`.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::repeats::{Fold, Repetition};
use super::redaction::DETAIL_MARKS;
use super::{LogArea, LogLevel};
use crate::settings::form::stored_name;

/// The log is kept in two files of this size.
const MAX_FILE_BYTES: u64 = 256 << 10;
/// While the user has more details logged.
const MAX_DETAILED_FILE_BYTES: u64 = 4 << 20;
/// Problems and warnings that are older than those files.
const MAX_PROBLEMS_BYTES: usize = 128 << 10;
const MAX_ENTRY_CHARS: usize = 8000;
/// Replaces line breaks inside of a message, such as in a stack trace.
const LINE_BREAK: char = '\u{b}';

#[derive(Debug, Clone, PartialEq)]
pub(super) struct StoredEntry {
    /// Milliseconds since 1970.
    pub at: i64,
    pub level: LogLevel,
    pub area: LogArea,
    /// Whether the app started with this entry.
    pub is_start: bool,
    /// With the marks around titles.
    pub text: String,
    pub repetition: Repetition,
}
impl StoredEntry {
    pub fn new(at: i64, level: LogLevel, area: LogArea, text: String) -> Self {
        Self { at, level, area, is_start: false, text, repetition: Repetition { count: 1, last_at: at } }
    }
    pub fn is_problem(&self) -> bool {
        matches!(self.level, LogLevel::Problem | LogLevel::Warning)
    }
    pub fn has_private_details(&self) -> bool {
        self.text.contains(DETAIL_MARKS)
    }
    fn line(&self) -> String {
        let level = match self.level {
            _ if self.is_start => 'S',
            LogLevel::Problem => 'P',
            LogLevel::Warning => 'W',
            LogLevel::Normal => 'N',
            LogLevel::Detail => 'D',
        };
        let text: String = self.text.trim().chars().take(MAX_ENTRY_CHARS).map(|c| if c == '\n' { LINE_BREAK } else { c }).collect();
        format!("@{}\t{level} {}\t{text}\n", self.at, stored_name(&self.area))
    }
    fn parse(line: &str) -> Option<Self> {
        let decode = |text: &str| text.replace(LINE_BREAK, "\n");
        let Some(line) = line.strip_prefix('@') else {
            let (seconds, text) = line.split_once('\t')?;
            return Some(Self::new(seconds.parse::<i64>().ok()? * 1000, LogLevel::Normal, LogArea::App, decode(text)));
        };
        let mut parts = line.splitn(3, '\t');
        let (at, kind, text) = (parts.next()?.parse().ok()?, parts.next()?, parts.next()?);
        let (level, area) = kind.split_once(' ')?;
        // A newer version may know more.
        let area = LogArea::ALL.iter().find(|a| stored_name(*a) == area).copied().unwrap_or_default();
        let known_level = match level {
            "P" => LogLevel::Problem,
            "W" => LogLevel::Warning,
            "D" => LogLevel::Detail,
            _ => LogLevel::Normal,
        };
        Some(Self { is_start: level == "S", ..Self::new(at, known_level, area, decode(text)) })
    }
}

fn fold_line(fold: &Fold) -> String {
    let counts: Vec<_> = fold.entries.iter().map(|e| format!("{}:{}", e.count, e.last_at)).collect();
    format!("*{}\t{}\n", fold.removed, counts.join("\t"))
}
fn apply_fold(line: &str, entries: &mut Vec<StoredEntry>) -> Option<()> {
    let mut parts = line.split('\t');
    let removed: usize = parts.next()?.parse().ok()?;
    let counts = parts.map(|part| {
        let (count, last_at) = part.split_once(':')?;
        Some(Repetition { count: count.parse().ok()?, last_at: last_at.parse().ok()? })
    }).collect::<Option<Vec<_>>>()?;
    // The entries can be missing if a file was damaged.
    if entries.len() >= removed + counts.len() {
        entries.truncate(entries.len() - removed);
        let first = entries.len() - counts.len();
        entries[first..].iter_mut().zip(counts).for_each(|(entry, repetition)| entry.repetition = repetition);
    }
    Some(())
}

fn parse(text: &str) -> Vec<StoredEntry> {
    let mut entries = vec![];
    for line in text.lines() {
        match line.strip_prefix('*') {
            Some(fold) => drop(apply_fold(fold, &mut entries)),
            None => entries.extend(StoredEntry::parse(line)),
        }
    }
    entries
}
fn read(path: &Path) -> Vec<StoredEntry> {
    fs::read(path).map(|bytes| parse(&String::from_utf8_lossy(&bytes))).unwrap_or_default()
}

/// All entries, oldest first.
pub(super) fn read_all(folder: &Path) -> Vec<StoredEntry> {
    ["problems.txt", "older.txt", "log.txt"].iter().flat_map(|name| read(&folder.join(name))).collect()
}

pub(super) struct LogFiles {
    folder: PathBuf,
    current: File,
    size: u64,
}
impl LogFiles {
    pub fn open(folder: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(folder)?;
        let mut current = OpenOptions::new().create(true).append(true).read(true).open(folder.join("log.txt"))?;
        let size = current.metadata()?.len();
        let mut files = Self { folder: folder.to_owned(), current: current.try_clone()?, size };
        if size > 0 {
            let mut last = [0];
            current.seek(SeekFrom::End(-1))?;
            current.read_exact(&mut last)?;
            // The app was ended in the middle of a line.
            if last != *b"\n" {
                files.append("\n")?;
            }
        }
        Ok(files)
    }
    fn append(&mut self, line: &str) -> std::io::Result<()> {
        self.current.write_all(line.as_bytes())?;
        self.size += line.len() as u64;
        Ok(())
    }
    pub fn is_full(&self, is_detailed: bool) -> bool {
        self.size > if is_detailed { MAX_DETAILED_FILE_BYTES } else { MAX_FILE_BYTES }
    }
    pub fn write(&mut self, entry: &StoredEntry) -> std::io::Result<()> {
        self.append(&entry.line())
    }
    pub fn write_fold(&mut self, fold: &Fold) -> std::io::Result<()> {
        self.append(&fold_line(fold))
    }
    /// Begins a new file. Of the file that is deleted for it, problems and warnings are kept.
    pub fn rotate(&mut self) -> std::io::Result<()> {
        let [problems, older, current] = ["problems.txt", "older.txt", "log.txt"].map(|name| self.folder.join(name));
        let old: Vec<_> = read(&problems).into_iter().chain(read(&older).into_iter().filter(StoredEntry::is_problem)).collect();
        let mut kept = vec![];
        let mut size = 0;
        for entry in old.iter().rev() {
            let mut line = entry.line();
            if entry.repetition.count > 1 {
                line += &fold_line(&Fold { removed: 0, entries: vec![entry.repetition] });
            }
            size += line.len();
            if size > MAX_PROBLEMS_BYTES {
                break;
            }
            kept.push(line);
        }
        kept.reverse();
        // Replaced in one step, so that a crash in between loses nothing.
        let temporary = self.folder.join("problems.part");
        fs::write(&temporary, kept.concat())?;
        fs::rename(temporary, problems)?;
        fs::rename(&current, older)?;
        *self = Self::open(&self.folder)?;
        Ok(())
    }
    pub fn clear(&mut self) -> std::io::Result<()> {
        for name in ["problems.txt", "older.txt", "log.txt"] {
            let _ = fs::remove_file(self.folder.join(name));
        }
        *self = Self::open(&self.folder)?;
        Ok(())
    }

    /// This file exists while the app is in the foreground. If it exists at the start, the app was killed or crashed there.
    fn foreground_marker(&self) -> PathBuf {
        self.folder.join("open")
    }
    pub fn was_in_foreground(&self) -> bool {
        self.foreground_marker().exists()
    }
    pub fn set_in_foreground(&self, now: bool) {
        let _ = if now { fs::write(self.foreground_marker(), "") } else { fs::remove_file(self.foreground_marker()) };
    }
    /// Stores the version of the app and the system, and returns what was stored before.
    pub fn replace_description(&self, about: &str) -> Option<String> {
        let path = self.folder.join("version.txt");
        let previous = fs::read_to_string(&path).ok();
        if previous.as_deref() != Some(about) {
            let _ = fs::write(path, about);
        }
        previous
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_format_of_older_versions() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("older.txt"), "5\tno chapters of \u{2}Some Title\u{3}: gone\u{b}there\nnot a line\n").unwrap();
        fs::write(folder.path().join("log.txt"), "1700000000\ta\tb\n17000").unwrap();
        let mut files = LogFiles::open(folder.path()).unwrap();
        files.write(&StoredEntry::new(1_700_000_001_234, LogLevel::Warning, LogArea::Reader, "new\nline\ttab".into())).unwrap();
        assert_eq!(read_all(folder.path()), [
            StoredEntry::new(5000, LogLevel::Normal, LogArea::App, "no chapters of \u{2}Some Title\u{3}: gone\nthere".into()),
            StoredEntry::new(1_700_000_000_000, LogLevel::Normal, LogArea::App, "a\tb".into()),
            StoredEntry::new(1_700_000_001_234, LogLevel::Warning, LogArea::Reader, "new\nline\ttab".into()),
        ], "a line that was cut off doesn't take the next one with it");
    }

    #[test]
    fn unknown_kinds_and_damaged_folds_are_no_problem() {
        let entries = parse("*1\t5:9\n@1\tX moon\ttext\n*3\t2:2\n*0\tx\n*0\t2:7\n");
        assert_eq!(entries, [StoredEntry { repetition: Repetition { count: 2, last_at: 7 }, ..StoredEntry::new(1, LogLevel::Normal, LogArea::App, "text".into()) }]);
    }
}
