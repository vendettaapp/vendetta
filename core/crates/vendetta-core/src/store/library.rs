//! The library, and pending edits that the tracker doesn't have yet.

use std::collections::{HashMap, HashSet};
use std::cmp::Ordering;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::all_sources::BUILT_IN;
use crate::dates::format_iso;
use crate::error::Result;
use crate::library::text_search::parse_number;
use crate::library::volumes::{KnownChapter, ReleasedVolume, VolumeChapter, VolumeProgress, counts_on};
use crate::library::{LibraryEntry, PendingEdit, Tracking, TrackingStatus};
use crate::model::SeriesItem;
use crate::series::chapter_numbers::{CHAPTER_NUMBER_LIMIT, is_date_number};
use crate::series::options::SeriesOptions;
use crate::sources::chapter_matching::comparison_key;
use super::downloads::MovedDownload;
use super::history::chapter_number;
use super::members::series;
use super::{Store, from_json, members, or_update, settings, to_json};

/// The series of each tracker that changed since its library was last loaded. Triggers in the database note them, so that no code that writes
/// can forget to.
pub(super) type ChangedSeries = Arc<Mutex<HashMap<String, SeriesChanges>>>;

#[derive(Debug, PartialEq)]
pub(super) enum SeriesChanges {
    Some(HashSet<String>),
    /// So many series changed that the whole library is loaded again.
    TooMany,
}
impl Default for SeriesChanges {
    fn default() -> Self {
        Self::Some(HashSet::new())
    }
}
impl SeriesChanges {
    pub(super) fn add(&mut self, series: String) {
        if let Self::Some(changed) = self {
            changed.insert(series);
            if changed.len() > MAX_SINGLE_UPDATES {
                *self = Self::TooMany;
            }
        }
    }
}

/// With more changed series than this, loading the whole library again is faster.
const MAX_SINGLE_UPDATES: usize = 200;

/// The library of one tracker as it is kept in memory.
#[derive(Default, Clone)]
pub struct CachedLibrary {
    /// By id, as the database sorts them.
    pub entries: Vec<LibraryEntry>,
}

impl CachedLibrary {
    pub fn get(&self, series: &str) -> Option<&LibraryEntry> {
        self.entries.get(self.position(series).ok()?)
    }
    /// The index of a series, or the one where it belongs.
    fn position(&self, series: &str) -> std::result::Result<usize, usize> {
        self.entries.binary_search_by(|e| e.item.id.as_str().cmp(series))
    }
    fn update(&mut self, series: &str, entry: Option<LibraryEntry>) {
        match (self.position(series), entry) {
            (Ok(index), Some(entry)) => self.entries[index] = entry,
            (Ok(index), None) => drop(self.entries.remove(index)),
            (Err(index), Some(entry)) => self.entries.insert(index, entry),
            (Err(_), None) => {}
        }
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
        let changed = self.changed_series.lock().unwrap().remove(tracker).unwrap_or_default();
        let mut cache = self.library_cache.lock().unwrap();
        // It is only put back if nothing fails, because the changes aren't noted anymore.
        let library = match (cache.remove(tracker), changed) {
            (Some(mut library), SeriesChanges::Some(changed)) => {
                for series in &changed {
                    let entry = load_entries(&db, tracker, Some(series))?.pop();
                    Arc::make_mut(&mut library).update(series, entry);
                }
                library
            }
            _ => Arc::new(CachedLibrary { entries: load_entries(&db, tracker, None)? }),
        };
        cache.insert(tracker.to_owned(), library.clone());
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
                } else if members::has_user_data(tx, tracker, &old.item.id)? || members::is_linked(tx, tracker, &old.item.id)? {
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
            for table in ["library", "outbox", "source_chapters", "released_volumes"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1"), [tracker])?;
            }
            save_removed_series(tx, tracker, &[])
        })?;
        // Holding the database keeps other threads from noting changes that would be forgotten here.
        let _db = self.db();
        self.changed_series.lock().unwrap().remove(tracker);
        self.library_cache.lock().unwrap().remove(tracker);
        Ok(())
    }
    /// Removes the read marks of the chapters after `at`. The history keeps them.
    pub fn clear_marks_after(&self, tracker: &str, series: &str, volumes: &VolumeProgress, at: VolumeChapter) -> Result<()> {
        self.write_transaction(|tx| {
            for (chapter, ..) in finished_in_volumes(tx, tracker, series, volumes)?.into_iter().filter(|(_, place, _)| *place > at) {
                tx.execute(concat!("DELETE FROM marks WHERE series = ", series!(), " AND chapter = ?3"), params![tracker, series, chapter])?;
            }
            Ok(())
        })
    }
    /// The newest chapter of each series when the user last opened the series, by tracker and series.
    pub fn last_seen_chapters(&self) -> Result<HashMap<(String, String), KnownChapter>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, series, chapter, volume FROM visits")?;
        let rows = q.query_map([], |r| {
            let chapter = r.get(2)?;
            Ok(((r.get(0)?, r.get(1)?), r.get::<_, Option<f64>>(3)?.map_or(KnownChapter::Number(chapter), |volume| KnownChapter::InVolume(volume, chapter))))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_last_seen_chapter(&self, tracker: &str, series: &str, chapter: KnownChapter) -> Result<()> {
        let (chapter, volume) = match chapter {
            KnownChapter::Number(number) => (number, None),
            KnownChapter::InVolume(volume, number) => (number, Some(volume)),
        };
        self.db().execute(&format!("INSERT INTO visits (tracker, series, chapter, volume) VALUES (?1, ?2, ?3, ?4) {}", or_update(&["tracker", "series"], &["chapter", "volume"])), params![tracker, series, chapter, volume])?;
        Ok(())
    }
}

fn load_removed_series(db: &Connection, tracker: &str) -> Result<Vec<LibraryEntry>> {
    Ok(settings::load_setting(db, "", &format!("gone:{tracker}"))?.and_then(|json| from_json(&json).ok()).unwrap_or_default())
}
fn save_removed_series(db: &Connection, tracker: &str, removed: &[LibraryEntry]) -> Result<()> {
    settings::save_setting(db, "", &format!("gone:{tracker}"), Some(to_json(&removed)?.as_str()).filter(|_| !removed.is_empty()))
}

/// Loads the library of a tracker, or one series of it.
fn load_entries(db: &Connection, tracker: &str, series: Option<&str>) -> Result<Vec<LibraryEntry>> {
    let mut q = db.prepare_cached(&format!(
        "SELECT entry, o.series IS NOT NULL, c.chapter, c.updated_at, l.series, v.volumes, v.dates FROM library l
         LEFT JOIN outbox o USING (tracker, series) LEFT JOIN source_chapters c USING (tracker, series)
         LEFT JOIN released_volumes v USING (tracker, series) WHERE l.tracker = ?1 {} ORDER BY l.series",
        if series.is_some() { "AND l.series = ?2" } else { "AND ?2 IS NULL" }
    ))?;
    let rows = q.query_map(params![tracker, series], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?, r.get(3)?, r.get(4)?, r.get::<_, Option<String>>(5)?, r.get::<_, Option<String>>(6)?)))?;
    rows.map(|row| {
        let (entry, is_pending, chapter, date, id, volumes, dates) = row?;
        let mut entry = LibraryEntry { is_pending, ..from_json(&entry)? };
        // The entries are searched by it.
        entry.item.id = id;
        if let Some(volumes) = volumes {
            add_volumes(db, tracker, &mut entry, from_json(&volumes)?)?;
        }
        if chapter.is_some() && parse_number(chapter.as_deref()) > parse_number(entry.item.chapter.as_deref()) {
            (entry.item.chapter, entry.item.updated_at) = (chapter, date);
        }
        // Trackers don't get dates as progress, so only this device knows what was read.
        if tracker != BUILT_IN && is_date_number(entry.item.chapter.as_deref())
            && let Some((date, read_at)) = last_read_date(db, tracker, &entry.item.id)?
            && parse_number(Some(&date)) > parse_number(entry.tracking.chapter.as_deref())
        {
            entry.last_read_date = Some(date);
            entry.read_at = entry.read_at.max(Some(format_iso(read_at)));
        }
        let dates: Vec<f64> = dates.as_deref().map(from_json).transpose()?.unwrap_or_default();
        entry.unread_count = entry.count_unread(&dates);
        let is_date = is_date_number(entry.last_read_chapter().map(String::as_str));
        entry.progress = match (&entry.volumes, entry.unread_count) {
            (Some(volumes), _) => entry.last_read_number().filter(|read| *read > 0.0).map(|read| read / f64::from(volumes.chapter_count())),
            (None, Some(unread)) if is_date && !dates.is_empty() => Some(1.0 - f64::from(unread) / dates.len() as f64),
            (None, _) => entry.tracking.read_fraction(entry.item.chapter.as_deref()),
        };
        Ok(entry)
    })
    .collect()
}

/// Adds the position in the volumes, unless the user clearly counts on from one volume to the next. That the tracker's latest chapter does isn't
/// enough, as the user can still have the chapters of the source.
fn add_volumes(db: &Connection, tracker: &str, entry: &mut LibraryEntry, released: Vec<ReleasedVolume>) -> Result<()> {
    let highest = released.iter().map(|v| v.last_chapter).fold(0.0, f64::max);
    // The tracker can have the number of read volumes along with a chapter that counts on.
    if released.is_empty() || parse_number(entry.tracking.chapter.as_deref()).is_some_and(|n| n > highest) {
        return Ok(());
    }
    let mut volumes = VolumeProgress { released, last_read: None };
    volumes.last_read = volumes.find_progress(&entry.tracking);
    // Chapters are also marked as read only on this device, whatever the tracker has. What was read before a reread that began on the tracker
    // says nothing about it.
    if entry.tracking.volume.is_none() || !entry.is_rereading() || counts_on(&volumes.released, &entry.tracking) {
        let furthest = finished_in_volumes(db, tracker, &entry.item.id, &volumes)?.into_iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
        if let Some((_, at, read_at)) = furthest.filter(|(_, at, _)| volumes.last_read.is_none_or(|last_read| *at > last_read)) {
            volumes.last_read = Some(at);
            entry.read_at = entry.read_at.take().max(Some(format_iso(read_at)));
        } else if entry.tracking.volume.is_none() && counts_on(&volumes.released, &entry.tracking) && volumes.is_below(entry.item.chapter.as_deref()) {
            return Ok(());
        }
    }
    entry.volumes = Some(volumes);
    Ok(())
}

/// The id, the place and the time of each chapter that was finished on this device.
fn finished_in_volumes(db: &Connection, tracker: &str, series: &str, volumes: &VolumeProgress) -> Result<Vec<(String, VolumeChapter, i64)>> {
    let place = |id: &str, label: &str| Some(VolumeChapter { chapter: parse_number(Some(label))?, ..volumes.find_by_id(id)? });
    Ok(finished_chapters(db, tracker, series)?.into_iter().filter_map(|(id, label, read_at)| place(&id, &label).map(|at| (id, at, read_at))).collect())
}
/// The highest date among the numbers of the finished chapters of a series, and when that chapter was read.
fn last_read_date(db: &Connection, tracker: &str, series: &str) -> Result<Option<(String, i64)>> {
    let dates = finished_chapters(db, tracker, series)?.into_iter()
        .filter_map(|(_, label, read_at)| Some((parse_number(Some(&label)).filter(|n| *n >= CHAPTER_NUMBER_LIMIT)?, label, read_at)));
    Ok(dates.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, label, read_at)| (label, read_at)))
}
/// The id, the corrected number and the time of each chapter that was finished on this device.
fn finished_chapters(db: &Connection, tracker: &str, series: &str) -> Result<Vec<(String, String, i64)>> {
    let mut q = db.prepare_cached(concat!("SELECT chapter, read_at FROM marks WHERE series = ", series!(), " AND finished AND NOT unread"))?;
    let read: Vec<(String, i64)> = q.query_map([tracker, series], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    if read.is_empty() {
        return Ok(vec![]);
    }
    let mut q = db.prepare_cached(concat!("SELECT options FROM series_options WHERE series = ", series!()))?;
    let options: Option<String> = q.query_row([tracker, series], |r| r.get(0)).optional()?;
    let options: SeriesOptions = options.as_deref().map(from_json).transpose()?.unwrap_or_default();
    Ok(read.into_iter().filter_map(|(id, read_at)| {
        let label = options.correct_label(&id, chapter_number(&id), |_| false)?;
        Some((id, label, read_at))
    }).collect())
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
        last_read_date: None,
        volumes: None,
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
    use crate::library::volumes::Released;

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

    #[test]
    fn cached_library_is_the_stored_one_after_each_change() {
        let core = crate::tests::Fixture::new().open();
        let store = &core.store;
        let edit = |id: &str, tracking: Option<Tracking>| store.save_edit("one", SeriesItem { id: id.into(), title: id.into(), ..Default::default() }, tracking).unwrap();
        let at = |chapter: &str| Some(Tracking { chapter: Some(chapter.into()), ..Default::default() });
        ["b", "a", "d"].iter().for_each(|id| edit(id, at("1")));
        let run = |sql: &str| { store.db().execute(sql, []).unwrap(); };
        let mark = |chapter: &str, read_at: i64| crate::ChapterProgress { chapter: chapter.into(), name: String::new(), page: 0, page_offset: 0.0, page_count: 0, is_finished: true, read_at };
        let d = || SeriesItem { id: "d".into(), title: "d".into(), ..Default::default() };
        let changes: [(&str, &dyn Fn()); 21] = [
            ("nothing", &|| {}),
            ("an edit", &|| edit("b", at("2"))),
            ("a new series", &|| edit("c", at("1"))),
            ("a removed series", &|| edit("a", None)),
            ("a sent edit", &|| store.complete_edit("one", &store.pending_edits("one").unwrap()[0], at("2").as_ref()).unwrap()),
            ("another chapter of the source", &|| run("INSERT INTO source_chapters VALUES ('one', 'd', '9', NULL, 0)")),
            ("a date as the chapter of the source", &|| run("UPDATE source_chapters SET chapter = '20240207'")),
            ("a date that was read", &|| store.record_reading("one", &d(), &mark("c20240131", 5), 0).unwrap()),
            ("more dates that were read", &|| store.mark_chapters_read("one", &d(), &[mark("c20240207", 6), mark("c20240124", 6)]).unwrap()),
            ("reading a date again", &|| store.record_reading("one", &d(), &mark("c20240207", 1_900_000_000), 0).unwrap()),
            ("an unread mark", &|| store.mark_chapters_unread("one", "d", &["c20240207".into()]).unwrap()),
            ("a corrected number", &|| store.save_series_options("one", "d", &SeriesOptions {
                corrected_numbers: vec![crate::series::chapter_numbers::CorrectedNumber { chapter: "c20240131".into(), number: Some("20240201".into()) }], ..Default::default()
            }).unwrap()),
            ("a link to another series", &|| {
                store.record_reading("two", &d(), &mark("c20240205", 7), 0).unwrap();
                store.library("one").unwrap();
                store.link_series(("one", &d()), ("two", &d())).unwrap();
            }),
            ("an unlinked series", &|| {
                store.unlink_series("one", "d", "two").unwrap();
                store.library("one").unwrap();
                store.clear_unread_marks("one", "d", true).unwrap();
            }),
            ("a reread", &|| store.start_reread("one", "d", None).unwrap()),
            ("the end of a reread", &|| store.clear_unread_marks("one", "d", true).unwrap()),
            ("no more chapter of the source", &|| run("DELETE FROM source_chapters")),
            ("volumes of the source", &|| {
                let volumes = [1.0, 2.0].map(|volume| ReleasedVolume { volume, last_chapter: 3.0, chapter_count: 3 });
                let released = Released { volumes: volumes.into(), dates: vec![] };
                assert!(store.save_released("one", "d", &released).unwrap() && !store.save_released("one", "d", &released).unwrap());
            }),
            ("a chapter of a volume that was read", &|| store.record_reading("one", &d(), &mark("v2 c1", 8), 0).unwrap()),
            // The app always changes the entry as well.
            ("a pending edit", &|| run("INSERT OR IGNORE INTO outbox VALUES ('one', 'b', NULL, NULL)")),
            ("no more pending edits", &|| run("DELETE FROM outbox")),
        ];
        for (what, change) in changes {
            store.library("one").unwrap();
            change();
            let (cached, stored) = (store.library("one").unwrap(), load_entries(&store.db(), "one", None).unwrap());
            assert_eq!(cached, stored, "after {what}");
            assert!(cached.iter().all(|e| store.entry("one", &e.item.id).unwrap().as_ref() == Some(e)));
        }
        assert_eq!(store.library("one").unwrap().iter().map(|e| e.item.id.as_str()).collect::<Vec<_>>(), ["b", "c", "d"]);
        // A caller can keep the library that it got.
        let before = store.cached_library("one").unwrap();
        edit("b", at("3"));
        assert_ne!(store.entry("one", "b").unwrap().as_ref(), before.get("b"));
    }

    #[test]
    fn a_cleared_library_leaves_the_memory() {
        let core = crate::tests::Fixture::new().open();
        let store = &core.store;
        let entries: Vec<_> = (0..MAX_SINGLE_UPDATES + 50).map(|i| LibraryEntry {
            item: SeriesItem { id: format!("s{i}"), title: format!("Series {i}"), ..Default::default() },
            tracking: Tracking::default(), read_at: None, updated_at: None, added_at: None, previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None,
            tracker_names: vec![], other_ids: vec![],
        }).collect();
        store.replace_library("one", &entries[..1]).unwrap();
        store.library("one").unwrap();
        store.replace_library("one", &entries).unwrap();
        assert_eq!(store.changed_series.lock().unwrap().get("one"), Some(&SeriesChanges::TooMany), "their ids aren't needed");
        assert_eq!(store.library("one").unwrap().len(), entries.len());

        store.clear_library("one").unwrap();
        assert!(!store.library_cache.lock().unwrap().contains_key("one") && !store.changed_series.lock().unwrap().contains_key("one"));
        assert!(store.library("one").unwrap().is_empty());
        store.replace_library("one", &entries[..2]).unwrap();
        assert_eq!(store.library("one").unwrap().len(), 2);
    }
}
