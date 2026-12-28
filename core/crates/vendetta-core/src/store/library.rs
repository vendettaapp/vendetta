//! The library, and pending edits that the tracker doesn't have yet.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::all_sources::BUILT_IN;
use crate::error::Result;
use crate::library::text_search::parse_number;
use crate::library::{LibraryEntry, PendingEdit, Tracking, TrackingStatus};
use crate::model::SeriesItem;
use crate::sources::chapter_matching::comparison_key;
use super::downloads::MovedDownload;
use super::{Store, from_json, members, or_update, settings, to_json};

/// How often the library of each tracker changed. Triggers in the database count it, so that no code that writes can forget to.
pub(super) type LibraryRevisions = Arc<Mutex<HashMap<String, u64>>>;

/// The library of one tracker as it is kept in memory.
#[derive(Default)]
pub struct CachedLibrary {
    pub entries: Vec<LibraryEntry>,
    indexes: HashMap<String, usize>,
}

impl CachedLibrary {
    pub fn get(&self, series: &str) -> Option<&LibraryEntry> {
        self.entries.get(*self.indexes.get(series)?)
    }
}

impl Store {
    /// Replaces the data of a series in the library, but not its tracking.
    pub fn update_item(&self, tracker: &str, item: SeriesItem) -> Result<()> {
        self.write_transaction(|tx| {
            let id = item.id.clone();
            let key = [tracker, id.as_str()];
            if let Some(e) = load_entry(tx, key)? {
                save_entry(tx, key, Some(&LibraryEntry { item, ..e }))?;
            }
            Ok(())
        })
    }
    /// The library of a tracker, which stays in memory until it changes.
    pub fn cached_library(&self, tracker: &str) -> Result<Arc<CachedLibrary>> {
        // Holding the database keeps other threads from writing.
        let db = self.db();
        let revision = self.library_revisions.lock().unwrap().get(tracker).copied().unwrap_or(0);
        if let Some((_, library)) = self.library_cache.lock().unwrap().get(tracker).filter(|(cached_revision, _)| *cached_revision == revision) {
            return Ok(library.clone());
        }
        let entries = load_entries(&db, tracker)?;
        let indexes = entries.iter().enumerate().map(|(i, e)| (e.item.id.clone(), i)).collect();
        let library = Arc::new(CachedLibrary { entries, indexes });
        self.library_cache.lock().unwrap().insert(tracker.to_owned(), (revision, library.clone()));
        Ok(library)
    }
    /// The notes that the user wrote on the tracker, by series.
    pub fn tracker_notes(&self, tracker: &str) -> Result<Vec<(String, String)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, json_extract(entry, '$.tracking.note') AS note FROM library WHERE tracker = ?1 AND note <> ''")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    pub fn library(&self, tracker: &str) -> Result<Vec<LibraryEntry>> {
        Ok(self.cached_library(tracker)?.entries.clone())
    }
    pub fn entry(&self, tracker: &str, series: &str) -> Result<Option<LibraryEntry>> {
        Ok(self.cached_library(tracker)?.get(series).cloned())
    }
    /// Today's date in the time zone of the device. Most stored dates are in UTC.
    pub fn today(&self) -> Result<String> {
        Ok(self.db().query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?)
    }
    pub fn yesterday(&self) -> Result<String> {
        Ok(self.db().query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day')", [], |r| r.get(0))?)
    }
    /// Applies an edit to the library and queues it for the tracker. An edit back to what the tracker has cancels the pending one. The built-in
    /// library has no tracker to send edits to, so nothing is queued for it.
    pub fn save_edit(&self, tracker: &str, item: SeriesItem, desired: Option<Tracking>) -> Result<()> {
        self.write_transaction(|tx| save_edit(tx, tracker, item, desired))
    }
    /// Restores an earlier version of an entry with its dates, if the series is still in the library.
    pub fn restore_entry(&self, tracker: &str, e: &LibraryEntry) -> Result<()> {
        self.write_transaction(|tx| {
            let key = [tracker, e.item.id.as_str()];
            if load_entry(tx, key)?.is_some() { save_entry(tx, key, Some(e)) } else { Ok(()) }
        })
    }
    pub fn pending_edit_count(&self, tracker: &str) -> Result<u32> {
        Ok(self.db().query_row("SELECT count(*) FROM outbox WHERE tracker = ?1", [tracker], |r| r.get(0))?)
    }
    pub fn pending_edits(&self, tracker: &str) -> Result<Vec<PendingEdit>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, base, wanted FROM outbox WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.map(|row| {
            let (series, base, desired): (_, Option<String>, Option<String>) = row?;
            let parse = |t: Option<String>| t.as_deref().map(from_json).transpose();
            Ok(PendingEdit { series, base: parse(base)?, desired: parse(desired)? })
        })
        .collect()
    }
    /// Finishes an edit that was sent. The tracker now has `remote`. The user may have edited the series again in the meantime.
    pub fn complete_edit(&self, tracker: &str, sent: &PendingEdit, remote: Option<&Tracking>) -> Result<()> {
        self.write_transaction(|tx| {
            let key = [tracker, sent.series.as_str()];
            let removed = tx.execute(
                "DELETE FROM outbox WHERE tracker = ?1 AND series = ?2 AND wanted IS ?3",
                params![tracker, sent.series, optional_json(&sent.desired)?],
            )?;
            if removed == 0 {
                // Changes since the edit was sent are applied on top of `remote`, even if they only undid the edit.
                let entry = load_entry(tx, key)?;
                let local = entry.as_ref().map(|e| e.tracking.clone());
                let newer_edit = PendingEdit { series: sent.series.clone(), base: sent.desired.clone(), desired: local.clone() };
                let desired = if newer_edit.desired == newer_edit.base { remote.cloned() } else { newer_edit.merged_with(remote) };
                tx.execute("DELETE FROM outbox WHERE tracker = ?1 AND series = ?2", key)?;
                if desired.as_ref() != remote {
                    let base = remote.map(to_json).transpose()?;
                    tx.execute("INSERT INTO outbox VALUES (?1, ?2, ?3, ?4)", params![tracker, sent.series, base, optional_json(&desired)?])?;
                }
                if let (Some(e), Some(t)) = (entry, desired) {
                    save_entry(tx, key, Some(&LibraryEntry { tracking: t, ..e }))?;
                }
            } else {
                let entry = load_entry(tx, key)?;
                match (entry, remote) {
                    (Some(e), Some(t)) => save_entry(tx, key, Some(&LibraryEntry { tracking: t.clone(), ..e }))?,
                    (_, None) => save_entry(tx, key, None)?,
                    // If the tracker refused a removal, the next fetch restores the series.
                    (None, Some(_)) => {}
                }
            }
            Ok(())
        })
    }
    /// Replaces the library with the tracker's, except for series with pending edits. What a tracker doesn't provide, such as the time when a
    /// series was last read, is kept. Returns the downloads whose files have to be moved.
    pub fn replace_library(&self, tracker: &str, entries: &[LibraryEntry]) -> Result<Vec<MovedDownload>> {
        self.write_transaction(|tx| {
            let stored: HashMap<String, LibraryEntry> = {
                let mut q = tx.prepare("SELECT series, entry FROM library WHERE tracker = ?1")?;
                let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
                rows.map(|row| row.map_err(Into::into).and_then(|(series, entry)| Ok((series, from_json(&entry)?)))).collect::<Result<_>>()?
            };
            let time: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))?;
            let pending: HashSet<String> = tx.prepare("SELECT series FROM outbox WHERE tracker = ?1")?.query_map([tracker], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let fetched_ids: HashSet<&str> = entries.iter().map(|e| e.item.id.as_str()).collect();
            let mut replaced_entries = HashMap::new();
            let (mut removed, mut moved) = (vec![], vec![]);
            for old in stored.values().filter(|e| !fetched_ids.contains(e.item.id.as_str()) && !pending.contains(&e.item.id)) {
                // Trackers merge duplicates. A new series with the same title is probably the one that this was merged into.
                let title = comparison_key(&old.item.title);
                let mut matches = entries.iter().filter(|e| !stored.contains_key(&e.item.id) && !title.is_empty() && comparison_key(&e.item.title) == title);
                if let (Some(replacement), None) = (matches.next(), matches.next()) {
                    moved.extend(members::replace_member_id(tx, tracker, &old.item.id, &replacement.item)?);
                    replaced_entries.insert(replacement.item.id.as_str(), old);
                } else if members::has_user_data(tx, tracker, &old.item.id)? {
                    removed.push(old);
                }
                save_entry(tx, [tracker, &old.item.id], None)?;
            }
            for e in entries.iter().filter(|e| !pending.contains(&e.item.id)) {
                let previous = stored.get(&e.item.id);
                let updated = previous.or_else(|| replaced_entries.get(e.item.id.as_str()).copied()).map_or_else(|| e.clone(), |stored| with_stored_dates(e.clone(), stored, &time));
                if previous != Some(&updated) {
                    save_entry(tx, [tracker, &e.item.id], Some(&updated))?;
                }
            }
            let mut reported = load_removed_series(tx, tracker)?;
            reported.retain(|e| !fetched_ids.contains(e.item.id.as_str()));
            reported.extend(removed.into_iter().cloned());
            save_removed_series(tx, tracker, &reported)?;
            Ok(moved)
        })
    }
    /// The series that disappeared from the tracker although the user had stored something for them.
    pub fn removed_series(&self, tracker: &str) -> Result<Vec<LibraryEntry>> {
        let library = self.cached_library(tracker)?;
        let removed = load_removed_series(&self.db(), tracker)?;
        Ok(removed.into_iter().filter(|e| library.get(&e.item.id).is_none()).collect())
    }
    /// Replaces the removed series `old` with `new`, which the tracker lists in its place, together with all that is stored about it. Returns
    /// the downloads whose files have to be moved.
    pub fn replace_removed(&self, tracker: &str, old: &str, new: &SeriesItem) -> Result<Vec<MovedDownload>> {
        self.write_transaction(|tx| {
            let mut removed = load_removed_series(tx, tracker)?;
            let Some(index) = removed.iter().position(|e| e.item.id == old) else { return Ok(vec![]) };
            let moved = members::replace_member_id(tx, tracker, old, new)?;
            if load_entry(tx, [tracker, &new.id])?.is_some() || removed.iter().any(|e| e.item.id == new.id) {
                removed.remove(index);
            } else {
                removed[index].item = new.clone();
            }
            save_removed_series(tx, tracker, &removed)?;
            Ok(moved)
        })
    }
    pub fn dismiss_removed_series(&self, tracker: &str, series: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            let mut removed = load_removed_series(tx, tracker)?;
            removed.retain(|e| !series.contains(&e.item.id));
            save_removed_series(tx, tracker, &removed)
        })
    }
    pub fn clear_library(&self, tracker: &str) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["library", "outbox", "source_chapters"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1"), [tracker])?;
            }
            save_removed_series(tx, tracker, &[])
        })
    }
    /// The newest chapter of each series when the user last opened the series, by tracker and series.
    pub fn last_seen_chapters(&self) -> Result<HashMap<(String, String), f64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, series, chapter FROM visits")?;
        let rows = q.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_last_seen_chapter(&self, tracker: &str, series: &str, chapter: f64) -> Result<()> {
        self.db().execute(&format!("INSERT INTO visits VALUES (?1, ?2, ?3) {}", or_update(&["tracker", "series"], &["chapter"])), params![tracker, series, chapter])?;
        Ok(())
    }
}

fn load_removed_series(db: &Connection, tracker: &str) -> Result<Vec<LibraryEntry>> {
    Ok(settings::load_setting(db, "", &format!("gone:{tracker}"))?.and_then(|json| from_json(&json).ok()).unwrap_or_default())
}
fn save_removed_series(db: &Connection, tracker: &str, removed: &[LibraryEntry]) -> Result<()> {
    settings::save_setting(db, "", &format!("gone:{tracker}"), Some(to_json(&removed)?.as_str()).filter(|_| !removed.is_empty()))
}

fn load_entries(db: &Connection, tracker: &str) -> Result<Vec<LibraryEntry>> {
    let mut q = db.prepare(
        "SELECT entry, o.series IS NOT NULL, c.chapter, c.updated_at FROM library l
         LEFT JOIN outbox o USING (tracker, series) LEFT JOIN source_chapters c USING (tracker, series) WHERE l.tracker = ?1",
    )?;
    let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?, r.get(3)?)))?;
    rows.map(|row| {
        let (entry, is_pending, chapter, date) = row?;
        let mut entry = LibraryEntry { is_pending, ..from_json(&entry)? };
        if chapter.is_some() && parse_number(chapter.as_deref()) > parse_number(entry.item.chapter.as_deref()) {
            (entry.item.chapter, entry.item.updated_at) = (chapter, date);
        }
        entry.unread_count = entry.tracking.unread_count(entry.item.chapter.as_deref());
        entry.progress = entry.tracking.read_fraction(entry.item.chapter.as_deref());
        Ok(entry)
    })
    .collect()
}

/// Adds the stored dates that the tracker's version of an entry doesn't have.
fn with_stored_dates(e: LibraryEntry, stored: &LibraryEntry, now: &str) -> LibraryEntry {
    let changed_at = || e.updated_at.clone().or_else(|| Some(now.to_owned()));
    LibraryEntry {
        // More progress than is stored here means that the series was read somewhere else.
        read_at: e.read_at.clone().or_else(|| if e.tracking.is_ahead_of(&stored.tracking) { changed_at() } else { stored.read_at.clone() }),
        added_at: e.added_at.clone().or_else(|| stored.added_at.clone()),
        previous_tracking: stored.previous_tracking.clone().filter(|_| e.tracking.status != TrackingStatus::Completed),
        updated_at: e.updated_at.clone().or_else(|| if e.tracking == stored.tracking { stored.updated_at.clone() } else { changed_at() }),
        ..e
    }
}

pub(super) fn save_edit(tx: &Transaction, tracker: &str, item: SeriesItem, desired: Option<Tracking>) -> Result<()> {
    let key = [tracker, item.id.as_str()];
    let entry = load_entry(tx, key)?;
    let pending: Option<Option<String>> = tx
        .query_row("SELECT base FROM outbox WHERE tracker = ?1 AND series = ?2", key, |r| r.get(0))
        .optional()?;
    let base = match pending {
        Some(base) => base.as_deref().map(from_json).transpose()?,
        None => entry.as_ref().map(|e| e.tracking.clone()),
    };
    if desired == base || tracker == BUILT_IN {
        tx.execute("DELETE FROM outbox WHERE tracker = ?1 AND series = ?2", key)?;
    } else {
        tx.execute(
            &format!("INSERT INTO outbox VALUES (?1, ?2, ?3, ?4) {}", or_update(&["tracker", "series"], &["base", "wanted"])),
            params![tracker, item.id, optional_json(&base)?, optional_json(&desired)?],
        )?;
    }
    let time: Option<String> = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))?;
    let edited_entry = desired.map(|tracking| LibraryEntry {
        read_at: match &entry {
            Some(e) if e.tracking.chapter == tracking.chapter => e.read_at.clone(),
            _ => time.clone().filter(|_| tracking.chapter.is_some()),
        },
        added_at: entry.as_ref().map_or(time.clone(), |e| e.added_at.clone()),
        previous_tracking: match &entry {
            Some(e) if tracking.starts_reread(&e.tracking) => Some(e.tracking.clone()),
            Some(e) if tracking.status != TrackingStatus::Completed => e.previous_tracking.clone(),
            _ => None,
        },
        item: entry.map_or(item.clone(), |e| e.item),
        tracking,
        updated_at: time,
        is_pending: false,
        unread_count: None,
        progress: None,
        tracker_names: vec![],
        other_ids: vec![],
    });
    save_entry(tx, key, edited_entry.as_ref())
}

pub(super) fn optional_json(value: &Option<Tracking>) -> Result<Option<String>> {
    value.as_ref().map(to_json).transpose()
}

pub(super) fn load_entry(tx: &Transaction, key: [&str; 2]) -> Result<Option<LibraryEntry>> {
    let json: Option<String> =
        tx.query_row("SELECT entry FROM library WHERE tracker = ?1 AND series = ?2", key, |r| r.get(0)).optional()?;
    json.as_deref().map(from_json).transpose()
}

pub(super) fn save_entry(tx: &Transaction, [tracker, series]: [&str; 2], entry: Option<&LibraryEntry>) -> Result<()> {
    match entry {
        Some(e) => tx.execute(&format!("INSERT INTO library VALUES (?1, ?2, ?3) {}", or_update(&["tracker", "series"], &["entry"])), params![tracker, series, to_json(e)?])?,
        None => tx.execute("DELETE FROM library WHERE tracker = ?1 AND series = ?2", [tracker, series])?,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TrackingStatus;

    #[test]
    fn fetching_keeps_dates_the_tracker_lacks() {
        let core = crate::tests::Fixture::new().open();
        let at = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };
        core.store.save_edit("one", SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, Some(at("7"))).unwrap();
        let edit = core.store.pending_edits("one").unwrap().remove(0);
        core.store.complete_edit("one", &edit, Some(&at("7"))).unwrap();
        let old_date = || Some("2020-01-01T00:00:00Z".to_owned());
        let before = LibraryEntry { read_at: old_date(), updated_at: old_date(), ..core.store.library("one").unwrap().remove(0) };
        core.store.restore_entry("one", &before).unwrap();
        let fetched = |e: LibraryEntry| {
            core.store.replace_library("one", &[e]).unwrap();
            core.store.library("one").unwrap().remove(0)
        };
        let without_dates = LibraryEntry { read_at: None, added_at: None, updated_at: None, ..before.clone() };
        assert_eq!(fetched(without_dates.clone()), before);
        let read_elsewhere = fetched(LibraryEntry { tracking: at("8"), ..without_dates.clone() });
        assert!(read_elsewhere.read_at > before.read_at, "the series was read somewhere else");
        assert_eq!(read_elsewhere.added_at, before.added_at);
        let with_date = fetched(LibraryEntry { read_at: Some("2021-01-01T00:00:00Z".into()), ..without_dates });
        assert_eq!(with_date.read_at.as_deref(), Some("2021-01-01T00:00:00Z"));
    }
}
