//! The names of the copies in a folder that the user chose, and which of them are deleted.
//!
//! The folder can have copies of several libraries, or be shared by several devices. Each file has the id of its library in its name, because a
//! library may only delete its own.

use crate::Vendetta;
use crate::backup::webdav::date_in_name;
use crate::device_state::read_device_state;
use crate::error::Result;
use crate::library::days::UtcOffsetChange;

#[derive(Debug, Clone, uniffi::Record)]
pub struct FolderFile {
    pub name: String,
    /// Bigger numbers are later.
    pub changed_at: i64,
}

/// The name without what a folder adds to that of a second file, which is " (1)" before or after ".gz".
fn without_counter(name: &str) -> String {
    let Some((start, rest)) = name.split_once(" (") else { return name.to_owned() };
    match rest.split_once(')') {
        Some((digits, end)) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => format!("{start}{end}"),
        _ => name.to_owned(),
    }
}
/// The id of the library in the name of a copy, or `Some(None)` for one from before names had an id. `None` for all other files.
fn library_of(name: &str) -> Option<Option<&str>> {
    let name = name.strip_prefix("Vendetta ")?.strip_suffix(".gz")?;
    let (date, id) = name.split_at_checked("2026-12-28 10.30".len())?;
    let is_date = date.bytes().zip(*b"0000-00-00 00.00").all(|(b, form)| if form == b'0' { b.is_ascii_digit() } else { b == form });
    let id = if id.is_empty() { None } else { Some(id.strip_prefix(' ').filter(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()))?) };
    is_date.then_some(id)
}

#[uniffi::export]
impl Vendetta {
    /// Such as "Vendetta 2026-12-28 10.30 a3f9c21b.gz", with the local time by `clock`.
    pub fn folder_copy_name(&self, created_at: i64, clock: Vec<UtcOffsetChange>) -> Result<String> {
        Ok(format!("Vendetta {} {}.gz", date_in_name(created_at, &clock), self.library_id()?))
    }
    /// The positions of the files that are deleted after `newest` was written. As many copies of this library stay as in the app.
    pub fn outdated_folder_copies(&self, files: Vec<FolderFile>, newest: String) -> Result<Vec<u32>> {
        let library = self.library_id()?;
        let has_unnamed = read_device_state(self.data_dir()).unnamed_copies.as_ref() == Some(&library);
        let is_own = |name: &str| library_of(name).is_some_and(|id| id.map_or(has_unnamed, |id| id == library));
        let names = files.iter().map(|file| without_counter(&file.name));
        let mut own: Vec<_> = names.enumerate().filter(|(_, name)| *name != newest && is_own(name)).map(|(i, _)| i).collect();
        // Not by the names, because their local time can go back when traveling.
        own.sort_by_key(|i| std::cmp::Reverse(files[*i].changed_at));
        // The same backup from before names had an id. It can be one that anybody can read, from before there was a password.
        let is_replaced = |i: &usize| newest.starts_with(without_counter(&files[*i].name).trim_end_matches(".gz"));
        let (replaced, others): (Vec<_>, Vec<_>) = own.into_iter().partition(is_replaced);
        let limit = self.app_options()?.max_backup_count.saturating_sub(1) as usize;
        Ok(replaced.into_iter().chain(others.into_iter().skip(limit)).map(|i| i as u32).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::set_aside::move_library_aside;
    use crate::tests::Fixture;
    use crate::{AppOptions, SeriesItem, Tracking};

    fn open(f: &Fixture) -> std::sync::Arc<Vendetta> {
        let core = f.open();
        core.set_app_options(AppOptions { max_backup_count: 2, ..core.app_options().unwrap() }).unwrap();
        core
    }

    #[test]
    fn library_only_deletes_its_own_copies_in_a_folder() {
        let f = Fixture::new();
        let core = open(&f);
        core.set_tracking("test".into(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, Some(Tracking::default())).unwrap();
        drop(core);
        // The first start with this version. From then on, the copies without an id are those of this library.
        let core = open(&f);
        let name = |core: &Vendetta, at: i64| core.folder_copy_name(at, vec![UtcOffsetChange { starts_at: 0, offset_seconds: 3600 }]).unwrap();
        assert_eq!(name(&core, 1_798_511_400), format!("Vendetta 2026-12-29 03.30 {}.gz", core.library_id().unwrap()));
        let mut files: Vec<_> = ["Vendetta 2026-12-01 10.00.gz", "Vendetta 2026-12-02 10.00.gz (1)", "Vendetta 2026-12-02 10.00 (1).gz", "Vendetta 2026-12-02 10.00 0123456789abcdef.gz", "Vendetta notes.gz", "Mine.gz"]
            .into_iter().map(str::to_owned).chain((1..=3).map(|n| name(&core, n * 86_400))).enumerate().map(|(i, name)| FolderFile { name, changed_at: i as i64 }).collect();
        let outdated = |core: &Vendetta, files: &[FolderFile], newest: String| {
            let mut found = core.outdated_folder_copies(files.to_vec(), newest).unwrap();
            found.sort();
            found
        };
        assert_eq!(outdated(&core, &files, name(&core, 3 * 86_400)), [0, 1, 2, 6], "one stays next to the newest");
        let renamed = [FolderFile { name: "Vendetta 1970-01-04 01.00.gz".into(), changed_at: 9 }];
        assert_eq!(outdated(&core, &renamed, name(&core, 3 * 86_400)), [0], "the same backup");
        drop(core);

        move_library_aside(f.data()).unwrap();
        let core = open(&f);
        files.extend((4..=6).map(|n| FolderFile { name: name(&core, n * 86_400), changed_at: n + 100 }));
        assert_eq!(outdated(&core, &files, name(&core, 6 * 86_400)), [9], "all others belong to the first library");
        assert_ne!(name(&core, 86_400), files[6].name, "from the same minute");
    }
}
