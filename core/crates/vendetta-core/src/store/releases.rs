//! The chapter lists of sources and the release times of their chapters. They are stored by the source's own series, so that they count for
//! all series that are linked to it.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, params};

use crate::error::Result;
use crate::series::chapters::normalize_number;
use crate::sources::SourceLink;
use crate::sources::chapter_matching::SourceChapter;
use super::downloads::MovedDownload;
use super::renumbering::move_renumbered_chapters;
use super::{Store, from_json, is_within, now, to_json};

const DAY_SECONDS: i64 = 24 * 3600;
/// A list with at least this many chapters is only replaced by a much shorter one after `SHRINK_CONFIRMATION_SECONDS`.
const MIN_TRUSTED_CHAPTERS: usize = 10;
/// How long a source has to return a much shorter list until it counts.
const SHRINK_CONFIRMATION_SECONDS: i64 = 2 * DAY_SECONDS;
/// A release date that is older than this when the chapter is found is ignored. It is probably that of the first release elsewhere.
const MAX_RELEASE_AGE_SECONDS: i64 = 60 * DAY_SECONDS;
/// If the latest chapter of a tracker rises by more than this, the earlier number was probably wrong.
const MAX_CHAPTER_JUMP: f64 = 20.0;

/// The series that a chapter list belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChapterListKey {
    pub place: String,
    pub source: String,
    pub manga: String,
}
impl From<&SourceLink> for ChapterListKey {
    fn from(l: &SourceLink) -> Self {
        Self { place: l.backend.stored_name().into(), source: l.source.clone(), manga: l.manga.clone() }
    }
}
impl ChapterListKey {
    /// The key for the latest chapters that a tracker reports for a series without a chapter list.
    pub fn for_tracker(tracker: &str, series: &str) -> Self {
        Self { place: "tracker".into(), source: tracker.into(), manga: series.into() }
    }
    pub fn is_of_tracker(&self) -> bool { self.place == "tracker" }
}

pub struct CachedChapterList {
    /// In the order of the source.
    pub chapters: Vec<SourceChapter>,
    pub checked_at: i64,
}

/// A chapter with its release time.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub chapter: SourceChapter,
    pub out_at: i64,
    /// 0 for chapters that were already in the list when it was first loaded.
    pub found_at: i64,
}

pub(super) struct StoredRelease {
    pub(super) id: String,
    pub(super) is_listed: bool,
    pub(super) found_at: i64,
    out_at: i64,
    pub(super) chapter: SourceChapter,
}

impl Store {
    pub fn cached_chapter_list(&self, key: &ChapterListKey) -> Result<Option<CachedChapterList>> {
        let db = self.db();
        let list: Option<(i64, i64)> = db.query_row(
            "SELECT id, checked_at FROM release_lists WHERE place = ?1 AND source = ?2 AND manga = ?3", [&key.place, &key.source, &key.manga], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        let Some((id, checked_at)) = list else { return Ok(None) };
        let mut q = db.prepare_cached("SELECT chapter FROM releases WHERE list = ?1 AND position IS NOT NULL ORDER BY position")?;
        let rows = q.query_map([id], |r| r.get::<_, String>(0))?;
        Ok(Some(CachedChapterList { chapters: rows.map(|r| from_json(&r?)).collect::<Result<_>>()?, checked_at }))
    }
    #[cfg(test)]
    pub fn cache_chapter_list(&self, key: &ChapterListKey, chapters: &[SourceChapter]) -> Result<bool> {
        Ok(self.replace_chapter_list(key, chapters)?.is_some())
    }
    /// Saves a source's list. Returns `None` if the list was ignored: a source that suddenly has far fewer chapters is probably broken, so the
    /// old list is kept for a while. The same goes for one whose chapters have lost their numbers. Otherwise returns the downloads whose files
    /// have to be moved.
    pub fn replace_chapter_list(&self, key: &ChapterListKey, chapters: &[SourceChapter]) -> Result<Option<Vec<MovedDownload>>> {
        self.write_transaction(|tx| {
            let (list, doubted_at) = find_list(tx, key)?;
            let stored = load_releases(tx, list.unwrap_or(-1))?;
            let listed_count = stored.iter().filter(|k| k.is_listed).count();
            let numbered_count = stored.iter().filter(|k| k.is_listed && k.chapter.number.is_some()).count();
            let has_far_fewer = |count: usize, before: usize| before >= MIN_TRUSTED_CHAPTERS && count * 2 < before;
            let is_doubtful = chapters.is_empty() && listed_count > 0 || has_far_fewer(chapters.len(), listed_count)
                || has_far_fewer(chapters.iter().filter(|c| c.number.is_some()).count(), numbered_count);
            if is_doubtful {
                let since = doubted_at.unwrap_or_else(now);
                if is_within(since, SHRINK_CONFIRMATION_SECONDS) {
                    tx.execute("UPDATE release_lists SET checked_at = ?2, doubted_at = ?3 WHERE id = ?1", params![list, now(), since])?;
                    return Ok(None);
                }
            }
            let moved = move_renumbered_chapters(tx, key, &stored, chapters)?;
            let list = upsert_list(tx, key)?;
            tx.execute("UPDATE releases SET position = NULL WHERE list = ?1", [list])?;
            // When a locked chapter opens, that is its release. Until then it has no date, so that nothing counts it as one.
            let (locked, open): (Vec<_>, Vec<_>) = stored.iter().partition(|k| k.chapter.is_locked());
            let locked: HashSet<String> = locked.into_iter().map(|k| chapter_identity(&k.chapter)).collect();
            let by_id: HashMap<&str, &StoredRelease> = open.iter().map(|k| (k.id.as_str(), *k)).collect();
            let mut by_identity: HashMap<String, (i64, i64)> = HashMap::new();
            for k in open {
                let earliest = by_identity.entry(chapter_identity(&k.chapter)).or_insert((k.found_at, k.out_at));
                *earliest = (earliest.0.min(k.found_at), earliest.1.min(k.out_at));
            }
            let mut save = tx.prepare_cached("INSERT OR REPLACE INTO releases (list, id, position, found_at, out_at, chapter) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for (position, c) in chapters.iter().enumerate() {
                let release_times = by_id.get(c.id.as_str()).map(|k| (k.found_at, k.out_at));
                // The same chapter can have a new id or a second upload.
                let (found_at, out_at) = release_times.or_else(|| by_identity.get(&chapter_identity(c)).copied()).unwrap_or_else(|| {
                    if stored.is_empty() {
                        (0, c.released_at.unwrap_or(0).min(now()))
                    } else if locked.contains(&chapter_identity(c)) {
                        (now(), now())
                    } else {
                        (now(), estimate_release_time(c, now()))
                    }
                });
                let out_at = if c.is_locked() { 0 } else { out_at };
                save.execute(params![list, c.id, position as i64, found_at, out_at, to_json(c)?])?;
            }
            Ok(Some(moved))
        })
    }
    /// Records the latest chapter of each series as reported by a tracker, with its release date. The chapters between the previous latest
    /// one and this count as released, too.
    pub fn record_tracker_releases(&self, tracker: &str, latest: &[(String, f64, Option<i64>)]) -> Result<()> {
        let previous: HashMap<String, f64> = {
            let db = self.db();
            let mut q = db.prepare("SELECT l.manga, max(CAST(json_extract(r.chapter, '$.number') AS REAL)) FROM releases r JOIN release_lists l ON l.id = r.list WHERE l.place = 'tracker' AND l.source = ?1 GROUP BY l.id")?;
            let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        // Usually nothing changed.
        let changed: Vec<_> = latest.iter().filter(|(series, number, _)| previous.get(series).is_none_or(|n| number > n)).collect();
        if changed.is_empty() {
            return Ok(());
        }
        self.write_transaction(|tx| {
            for (series, number, released_at) in changed {
                let list = upsert_list(tx, &ChapterListKey::for_tracker(tracker, series))?;
                let previous_number = previous.get(series);
                let first = previous_number.map(|b| b.floor() + 1.0).filter(|f| number.fract() == 0.0 && number - f < MAX_CHAPTER_JUMP).unwrap_or(*number);
                for n in 0..=(number - first) as i64 {
                    let n = normalize_number(&(first + n as f64).to_string());
                    let chapter = SourceChapter { id: format!("c{n}"), name: String::new(), number: Some(n), volume: None, group: None, released_at: *released_at, detail: None };
                    let (found_at, out_at) = if previous_number.is_some() { (now(), estimate_release_time(&chapter, now())) } else { (0, released_at.unwrap_or(0).min(now())) };
                    tx.execute("INSERT OR IGNORE INTO releases (list, id, found_at, out_at, chapter) VALUES (?1, ?2, ?3, ?4, ?5)", params![list, chapter.id, found_at, out_at, to_json(&chapter)?])?;
                }
            }
            Ok(())
        })
    }
    /// Replaces everything that is known about the releases of a tracker's series, for the demo. The numbers of the chapters come with their times.
    pub fn replace_tracker_releases(&self, tracker: &str, releases: &[(String, Vec<(i64, i64)>)]) -> Result<()> {
        self.write_transaction(|tx| {
            for (series, chapters) in releases {
                let list = upsert_list(tx, &ChapterListKey::for_tracker(tracker, series))?;
                tx.execute("DELETE FROM releases WHERE list = ?1", [list])?;
                for (number, out_at) in chapters {
                    let chapter = SourceChapter { id: format!("c{number}"), name: String::new(), number: Some(number.to_string()), volume: None, group: None, released_at: Some(*out_at), detail: None };
                    tx.execute("INSERT INTO releases (list, id, found_at, out_at, chapter) VALUES (?1, ?2, 0, ?3, ?4)", params![list, chapter.id, out_at, to_json(&chapter)?])?;
                }
            }
            Ok(())
        })
    }
    /// The chapters of a list that were released since a time, newest first. Includes chapters that the source removed again.
    pub fn releases_since(&self, list: i64, time: i64) -> Result<Vec<Release>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT chapter, out_at, found_at FROM releases WHERE list = ?1 AND out_at >= ?2 ORDER BY out_at DESC")?;
        let rows = q.query_map([list, time], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
        rows.map(|row| {
            let (chapter, out_at, found_at) = row?;
            Ok(Release { chapter: from_json(&chapter)?, out_at, found_at })
        }).collect()
    }
    /// The ids of all chapter lists.
    pub fn chapter_list_ids(&self) -> Result<HashMap<ChapterListKey, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT place, source, manga, id FROM release_lists")?;
        let rows = q.query_map([], |r| Ok((ChapterListKey { place: r.get(0)?, source: r.get(1)?, manga: r.get(2)? }, r.get(3)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The times of all releases since a time, by the id of the chapter list. Only reads an index, because there can be many.
    pub fn release_times(&self, since: i64) -> Result<HashMap<i64, Vec<i64>>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT list, out_at FROM releases WHERE out_at >= ?1")?;
        let mut rows = q.query([since])?;
        let mut times: HashMap<i64, Vec<i64>> = HashMap::new();
        while let Some(row) = rows.next()? {
            times.entry(row.get(0)?).or_default().push(row.get(1)?);
        }
        Ok(times)
    }
}

/// The release time of a chapter, if the source's date is plausible, or else the time when the chapter was found.
fn estimate_release_time(c: &SourceChapter, found_at: i64) -> i64 {
    c.released_at.filter(|t| found_at - t < MAX_RELEASE_AGE_SECONDS).map_or(found_at, |t| t.min(found_at))
}

/// A text that is the same for all uploads of a chapter.
fn chapter_identity(c: &SourceChapter) -> String {
    match &c.number {
        Some(number) => format!("{} {}", c.volume.as_deref().map(normalize_number).unwrap_or_default(), normalize_number(number)),
        None => format!("t{}", c.name),
    }
}

/// The id of a list and since when it is doubted.
fn find_list(tx: &Transaction, key: &ChapterListKey) -> Result<(Option<i64>, Option<i64>)> {
    let row = tx.query_row("SELECT id, doubted_at FROM release_lists WHERE place = ?1 AND source = ?2 AND manga = ?3", [&key.place, &key.source, &key.manga], |r| Ok((r.get(0)?, r.get(1)?)));
    Ok(row.optional()?.unwrap_or_default())
}
/// Adds a list or updates the time of its last check. Returns its id.
fn upsert_list(tx: &Transaction, key: &ChapterListKey) -> Result<i64> {
    Ok(tx.query_row(
        "INSERT INTO release_lists (place, source, manga, checked_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET checked_at = ?4, doubted_at = NULL RETURNING id",
        params![key.place, key.source, key.manga, now()], |r| r.get(0),
    )?)
}
fn load_releases(tx: &Transaction, list: i64) -> Result<Vec<StoredRelease>> {
    let mut q = tx.prepare_cached("SELECT id, position IS NOT NULL, found_at, out_at, chapter FROM releases WHERE list = ?1 ORDER BY position")?;
    let rows = q.query_map([list], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, String>(4)?)))?;
    rows.map(|r| {
        let (id, is_listed, found_at, out_at, chapter) = r?;
        Ok(StoredRelease { id, is_listed, found_at, out_at, chapter: from_json(&chapter)? })
    }).collect()
}

/// Deletes lists that haven't been used for a long time and that no series is linked to.
pub(super) fn prune(db: &rusqlite::Connection) -> Result<()> {
    let unused = db.execute("DELETE FROM release_lists WHERE checked_at < ?1 AND place != 'tracker' AND NOT EXISTS (SELECT 1 FROM links l WHERE l.source = release_lists.source AND l.manga = release_lists.manga)", [now() - 60 * DAY_SECONDS])?;
    let orphaned = db.execute("DELETE FROM release_lists WHERE place = 'tracker' AND NOT EXISTS (SELECT 1 FROM library l WHERE l.tracker = source AND l.series = manga)", [])?;
    // This statement goes through all chapters, which would take too long at every start.
    if unused + orphaned > 0 {
        db.execute("DELETE FROM releases WHERE list NOT IN (SELECT id FROM release_lists)", [])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    fn chapter(id: &str, number: u32, released_at: Option<i64>) -> SourceChapter {
        SourceChapter { id: id.into(), name: format!("Chapter {number}"), number: Some(number.to_string()), volume: None, group: None, released_at, detail: None }
    }
    fn key() -> ChapterListKey {
        ChapterListKey { place: "device".into(), source: "s".into(), manga: "m".into() }
    }
    fn list(numbers: std::ops::RangeInclusive<u32>, prefix: &str) -> Vec<SourceChapter> {
        numbers.rev().map(|n| chapter(&format!("{prefix}{n}"), n, None)).collect()
    }

    #[test]
    fn first_chapter_list_creates_no_releases() {
        let fixture = Fixture::new();
        let store = fixture.open().store.clone();
        let old = now() - 5 * DAY_SECONDS;
        assert!(store.cache_chapter_list(&key(), &[chapter("b", 2, Some(old)), chapter("a", 1, None)]).unwrap());
        let since = |time| store.releases_since(store.chapter_list_ids().unwrap()[&key()], time).unwrap().into_iter().map(|r| (r.chapter.id, r.found_at > 0)).collect::<Vec<_>>();
        assert_eq!(since(1), [("b".to_owned(), false)], "the release time of the other one is unknown");
        // The first chapter is new although its date is long ago.
        store.cache_chapter_list(&key(), &[chapter("d", 4, Some(1000)), chapter("c", 3, Some(now() - DAY_SECONDS)), chapter("b", 2, Some(old)), chapter("a", 1, None)]).unwrap();
        assert_eq!(since(now() - 2 * DAY_SECONDS), [("d".to_owned(), true), ("c".to_owned(), true)]);
        // Other ids, and a chapter that is listed again.
        store.cache_chapter_list(&key(), &[chapter("d2", 4, None), chapter("c", 3, None)]).unwrap();
        store.cache_chapter_list(&key(), &[chapter("d2", 4, None), chapter("c", 3, None), chapter("b9", 2, None)]).unwrap();
        assert!(since(now() - DAY_SECONDS / 2).iter().all(|(id, _)| id == "d" || id == "d2"), "none of them is a new chapter");
        assert_eq!(store.cached_chapter_list(&key()).unwrap().unwrap().chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["d2", "c", "b9"]);
    }

    #[test]
    fn a_locked_chapter_is_released_when_it_opens() {
        let fixture = Fixture::new();
        let store = fixture.open().store.clone();
        let old = now() - 5 * DAY_SECONDS;
        let locked = |c: SourceChapter| SourceChapter { name: format!("🔒 {}", c.name), ..c };
        let save = |list: &[SourceChapter]| assert!(store.cache_chapter_list(&key(), list).unwrap());
        let since = |time| store.releases_since(store.chapter_list_ids().unwrap()[&key()], time).unwrap().into_iter().map(|r| r.chapter.id).collect::<Vec<_>>();
        let first = || chapter("a", 1, Some(old));
        save(&[locked(chapter("c", 3, Some(old))), locked(chapter("b", 2, Some(old))), first()]);
        save(&[locked(chapter("c", 3, Some(old))), locked(chapter("b", 2, Some(old))), first()]);
        assert_eq!(since(1), ["a"], "they have no date yet");
        save(&[locked(chapter("c", 3, Some(old))), chapter("b", 2, Some(old)), first()]);
        assert_eq!(since(now() - DAY_SECONDS), ["b"]);
        save(&[chapter("c9", 3, Some(old)), chapter("b", 2, Some(old)), first()]);
        assert!(since(now() - DAY_SECONDS).contains(&"c9".to_owned()), "with another id as well");
        store.db().execute("UPDATE releases SET found_at = 5, out_at = 5", []).unwrap();
        save(&[chapter("c9", 3, Some(old)), locked(chapter("b", 2, Some(old))), first()]);
        save(&[chapter("c9", 3, Some(old)), chapter("b", 2, Some(old)), first()]);
        assert_eq!(since(now() - DAY_SECONDS), ["b"], "closed and opened again");
    }

    #[test]
    fn shortened_list_needs_confirmation() {
        let fixture = Fixture::new();
        let store = fixture.open().store.clone();
        let chapter_count = || store.cached_chapter_list(&key()).unwrap().unwrap().chapters.len();
        store.cache_chapter_list(&key(), &list(1..=20, "a")).unwrap();
        assert!(!store.cache_chapter_list(&key(), &[]).unwrap() && !store.cache_chapter_list(&key(), &list(1..=9, "a")).unwrap());
        assert_eq!(chapter_count(), 20);
        let without_numbers: Vec<_> = list(1..=20, "b").into_iter().map(|c| SourceChapter { number: None, ..c }).collect();
        assert!(!store.cache_chapter_list(&key(), &without_numbers).unwrap(), "progress is counted in numbers");
        assert!(store.cache_chapter_list(&key(), &list(1..=10, "a")).unwrap(), "half as many chapters are accepted");
        store.cache_chapter_list(&key(), &list(1..=20, "a")).unwrap();
        store.cache_chapter_list(&key(), &list(1..=3, "a")).unwrap();
        store.db().execute("UPDATE release_lists SET doubted_at = doubted_at - ?1", [SHRINK_CONFIRMATION_SECONDS]).unwrap();
        assert!(store.cache_chapter_list(&key(), &list(1..=3, "a")).unwrap(), "the source returned the short list for long enough");
        assert_eq!(chapter_count(), 3);
        store.cache_chapter_list(&key(), &list(1..=20, "b")).unwrap();
        assert!(store.release_times(1).unwrap().is_empty(), "the same chapters with other ids are no releases");
    }

    #[test]
    fn tracker_releases_have_only_the_latest_chapter() {
        let fixture = Fixture::new();
        let store = fixture.open().store.clone();
        for n in [5.0, 6.0, 6.0, 5.5, 9.0, 9.5, 70.0] {
            store.record_tracker_releases("t", &[("s".to_owned(), n, None)]).unwrap();
        }
        let mut releases: Vec<_> = store.releases_since(store.chapter_list_ids().unwrap()[&ChapterListKey::for_tracker("t", "s")], 1).unwrap().iter().map(|r| r.chapter.number.clone().unwrap()).collect();
        releases.sort();
        assert_eq!(releases, ["6", "7", "70", "8", "9", "9.5"], "the first one was already out");
    }
}
