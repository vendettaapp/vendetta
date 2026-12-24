//! Reads the backups of other readers: Mihon and its forks, Aidoku and Paperback.

mod aidoku;
mod mihon;
mod paperback;

use std::collections::HashSet;
use std::io::{Cursor, Read};

use flate2::read::GzDecoder;
use serde_json::Value;

use crate::TrackingStatus;
use crate::error::{CoreError, Result};
use crate::sources::matching::words;
use crate::t;
use self::aidoku::{aidoku, json_of};
use self::mihon::mihon;
use self::paperback::{paperback_files, old_paperback, paperback};

/// Unpacked. A small file can grow to anything.
const LIMIT: u64 = 256 << 20;

/// What another app knows, in one shape whichever app it was.
#[derive(Debug, Default)]
pub struct Foreign {
    pub app: &'static str,
    /// Seconds since 1970.
    pub made_at: Option<i64>,
    pub series: Vec<ForeignSeries>,
    /// In the reader's order.
    pub categories: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct ForeignSeries {
    pub title: String,
    pub other_titles: Vec<String>,
    pub cover: Option<String>,
    /// Its pages at trackers and the like, which say for certain what it is.
    pub pages: Vec<String>,
    /// Only what the reader said. It can also follow from the chapters.
    pub status: Option<TrackingStatus>,
    /// Out of 10.
    pub score: Option<f64>,
    /// The highest one that a tracker knew about.
    pub tracked: Option<f64>,
    /// No more chapters will come.
    pub is_complete: bool,
    pub categories: Vec<String>,
    pub chapters: Vec<ForeignChapter>,
    pub source: Option<ForeignSource>,
}

#[derive(Debug, Default, Clone)]
pub struct ForeignChapter {
    pub number: f64,
    pub read: bool,
    /// From 0.
    pub page: u32,
    /// 0 when the app didn't keep it.
    pub pages: u32,
    pub read_at: Option<i64>,
    pub seconds: i64,
    pub bookmarked: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ForeignSource {
    pub name: String,
    /// Empty when the backup doesn't say. An id is set for Mihon's sources, which are the ones that run here too.
    pub id: Option<i64>,
    pub manga: String,
}

pub fn read(data: &[u8]) -> Result<Foreign> {
    let mut found = match data {
        [0x1f, 0x8b, ..] => {
            let mut plain = vec![];
            GzDecoder::new(data).take(LIMIT + 1).read_to_end(&mut plain).map_err(|_| unknown())?;
            if plain.len() as u64 > LIMIT {
                return Err(too_large());
            }
            if plain.starts_with(b"{") {
                let why = crate::backup::problem(data);
                return Err(why.unwrap_or_else(|| CoreError::plugin(t::import::THIS_IS_A_BACKUP_OF_VENDETTA.get())));
            }
            mihon(&plain)?
        }
        [b'P', b'K', 3, 4, ..] => paperback(paperback_files(data)?)?,
        [b'b', b'p', b'l', b'i', b's', b't', ..] | [b'<', ..] => {
            let list: plist::Value = plist::from_reader(Cursor::new(data)).map_err(|_| unknown())?;
            aidoku(&json_of(list))?
        }
        _ => {
            let value: Value = serde_json::from_slice(data).map_err(|_| unknown())?;
            if value.get("sourceMangas").is_some() { old_paperback(&value)? } else { aidoku(&value)? }
        }
    };
    if found.series.is_empty() {
        return Err(CoreError::plugin(t::import::no_series(found.app)));
    }
    let used: HashSet<_> = found.series.iter().flat_map(|s| &s.categories).cloned().collect();
    found.categories.retain(|c| used.contains(c));
    for s in &mut found.series {
        // Those apps have no status, so people make a category for it.
        if s.status.is_none() {
            s.status = s.categories.iter().find_map(|c| status_of(c));
        }
        s.categories.retain(|c| status_of(c).is_none());
        let mut known = HashSet::from([s.title.clone()]);
        s.other_titles.retain(|t| !t.trim().is_empty() && known.insert(t.clone()));
    }
    found.categories.retain(|c| status_of(c).is_none());
    Ok(found)
}

fn unknown() -> CoreError {
    CoreError::plugin(t::import::THIS_ISNT_A_BACKUP_OF_VENDETTA.get())
}
fn too_large() -> CoreError {
    CoreError::plugin(t::import::THIS_BACKUP_IS_TOO_LARGE.get())
}

/// A category that is a status by another name.
fn status_of(category: &str) -> Option<TrackingStatus> {
    Some(match words(category).as_str() {
        "reading" | "currentlyreading" => TrackingStatus::Reading,
        "rereading" => TrackingStatus::Rereading,
        "completed" | "complete" | "finished" => TrackingStatus::Completed,
        "onhold" | "hold" | "paused" => TrackingStatus::OnHold,
        "dropped" => TrackingStatus::Dropped,
        "plantoread" | "planned" | "planning" | "ptr" | "toread" | "wanttoread" => TrackingStatus::Planned,
        _ => return None,
    })
}

fn mangadex(id: &str) -> String {
    format!("https://mangadex.org/title/{id}")
}



fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
fn some(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}
fn rows<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}


#[cfg(test)]
pub(crate) mod tests {
    use prost::Message;
    use serde_json::json;
    use super::mihon::*;
    use super::*;
    use std::io::Write;

    pub fn mihon_file() -> Vec<u8> {
        let chapter = |n: f32, read: bool| Chapter { url: format!("/c/{n}"), name: format!("Ch {n}"), read, bookmark: n == 1.0, page: if read { 0 } else { 6 }, number: n };
        let backup = Backup {
            manga: vec![
                Manga {
                    source: 7, url: "/manga/one".into(), title: "One".into(), status: 1, cover: None,
                    chapters: vec![chapter(3.0, false), chapter(2.1, true), chapter(1.0, true), chapter(-1.0, true)],
                    categories: vec![1, 0], favorite: None,
                    tracking: vec![Track { service: 2, url: "https://anilist.co/manga/11".into(), chapter: 2.0, score: 85.0, status: 3 }],
                    history: vec![History { url: "/c/2.1".into(), read_at: 1_700_000_000_000, duration: 90_000 }],
                },
                Manga { title: "Read but not kept".into(), favorite: Some(false), ..Default::default() },
                Manga { source: 8, url: "/two".into(), title: "Two".into(), status: 2, chapters: vec![chapter(1.0, true)], ..Default::default() },
            ],
            categories: vec![Category { name: "Later".into(), order: 1 }, Category { name: "Favourites".into(), order: 0 }, Category { name: "Empty".into(), order: 2 }],
            sources: vec![Source { name: "Some Scans".into(), id: 7 }],
        };
        let mut file = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        file.write_all(&backup.encode_to_vec()).unwrap();
        file.finish().unwrap()
    }

    #[test]
    fn mihon_backups_are_read() {
        let f = read(&mihon_file()).unwrap();
        assert_eq!((f.app, f.series.len()), ("Mihon", 2));
        assert_eq!(f.categories, ["Favourites", "Later"], "in order, and only those with something in them");
        let one = &f.series[0];
        assert_eq!((one.status, one.score, one.tracked), (Some(TrackingStatus::OnHold), Some(8.5), Some(2.0)));
        assert_eq!(one.chapters.iter().map(|c| c.number).collect::<Vec<_>>(), [3.0, 2.1, 1.0]);
        assert_eq!((one.chapters[1].read_at, one.chapters[1].seconds), (Some(1_700_000_000), 90));
        assert_eq!((one.chapters[0].page, one.chapters[2].bookmarked), (6, true));
        assert_eq!(one.source.as_ref().unwrap().name, "Some Scans");
        assert!(f.series[1].is_complete);
    }

    #[test]
    fn aidoku_backups_are_read() {
        let chapters = [1, 2, 3].map(|n| json!({ "sourceId": "multi.mangadex", "mangaId": "m", "id": n.to_string(), "chapter": n }));
        let backup = json!({
            "date": 1_700_000_000, "categories": ["Dropped", { "title": "Good" }],
            "library": [{ "sourceId": "multi.mangadex", "mangaId": "m", "categories": ["Good", "Dropped"] }, { "sourceId": "gone", "mangaId": "x" }],
            "manga": [{ "sourceId": "multi.mangadex", "id": "m", "title": "One", "status": 2 }],
            "chapters": chapters,
            "history": [
                { "sourceId": "multi.mangadex", "mangaId": "m", "chapterId": "1", "dateRead": 1_600_000_000, "completed": true, "progress": 9 },
                { "sourceId": "multi.mangadex", "mangaId": "m", "chapterId": "2", "dateRead": 1_600_000_100, "completed": false, "progress": 4, "total": 20 },
            ],
            "trackItems": [{ "id": "5", "trackerId": "myanimelist", "sourceId": "multi.mangadex", "mangaId": "m" }],
        });
        let mut binary = vec![];
        plist::to_writer_binary(&mut binary, &backup).unwrap();
        for file in [backup.to_string().into_bytes(), binary] {
            let f = read(&file).unwrap();
            let one = &f.series[0];
            assert_eq!((f.series.len(), one.status, f.made_at), (1, Some(TrackingStatus::Dropped), Some(1_700_000_000)));
            assert_eq!((&f.categories, &one.categories), (&vec!["Good".to_owned()], &vec!["Good".to_owned()]));
            assert_eq!(one.pages, ["https://myanimelist.net/manga/5", "https://mangadex.org/title/m"]);
            assert_eq!(one.chapters.iter().map(|c| (c.number, c.read, c.page, c.pages)).collect::<Vec<_>>(), [(1.0, true, 8, 0), (2.0, false, 3, 20), (-1.0, false, 0, 0)]);
        }
    }

    #[test]
    fn paperback_backups_are_read() {
        let files = [
            ("__LIBRARY_MANGA_V4", json!({ "l": { "primarySource": { "id": "s" }, "libraryTabs": [{ "name": "B", "sortOrder": 2 }, { "name": "A", "sortOrder": 1 }] } })),
            ("__SOURCE_MANGA_V4", json!({ "s": { "sourceId": "MangaDex", "mangaId": "m", "mangaInfo": { "id": "i" } } })),
            ("__MANGA_INFO_V4", json!({ "i": { "titles": ["One", "Uno", "One"], "status": "Completed" } })),
            ("__CHAPTER_V4", json!({ "a": { "sourceManga": { "id": "s" }, "chapNum": 1 }, "b": { "sourceManga": { "id": "s" }, "chapNum": 2.5 } })),
            ("__CHAPTER_PROGRESS_MARKER_V4-1", json!({ "a": { "chapter": { "id": "a" }, "completed": true, "time": 700_000_000 } })),
            ("__CHAPTER_PROGRESS_MARKER_V4-2", json!({ "b": { "chapter": { "id": "b" }, "completed": false, "lastPage": 3, "totalPages": 9, "time": -63_114_076_800_i64 } })),
        ];
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, rows) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(rows.to_string().as_bytes()).unwrap();
        }
        let f = read(&zip.finish().unwrap().into_inner()).unwrap();
        let one = &f.series[0];
        assert_eq!((one.title.as_str(), &one.other_titles, &f.categories), ("One", &vec!["Uno".to_owned()], &vec!["A".to_owned(), "B".to_owned()]));
        let mut chapters: Vec<_> = one.chapters.iter().map(|c| (c.number, c.read, c.page, c.read_at)).collect();
        chapters.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(chapters, [(1.0, true, 0, Some(1_678_307_200)), (2.5, false, 3, None)]);
    }

    #[test]
    fn older_paperback_backups_are_read() {
        let backup = json!({
            "date": 700_000_000,
            "library": [{ "manga": { "id": "I", "titles": ["One"], "status": "Completed" }, "libraryTabs": [{ "name": "Reading", "sortOrder": 0 }] }],
            "sourceMangas": [{ "mangaId": "m", "sourceId": "S", "manga": { "id": "I" } }],
            "chapterMarkers": [{ "chapter": { "chapNum": 4, "mangaId": "m", "sourceId": "S" }, "completed": true, "time": 700_000_000 }],
        });
        let f = read(backup.to_string().as_bytes()).unwrap();
        assert_eq!((f.series[0].status, f.series[0].chapters.len(), f.categories.len()), (Some(TrackingStatus::Reading), 1, 0));
    }

    #[test]
    fn anything_else_is_refused() {
        for file in [&b""[..], b"hello", b"{}", b"PK\x03\x04", b"bplist00", b"<html>", &[0x1f, 0x8b, 1]] {
            assert!(read(file).is_err());
        }
    }

    /// Files from real apps, which aren't ours to keep here: `VENDETTA_BACKUPS=dir cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_files() {
        for file in std::fs::read_dir(std::env::var("VENDETTA_BACKUPS").unwrap()).unwrap().flatten() {
            let f = read(&std::fs::read(file.path()).unwrap()).unwrap();
            println!("{:?}: {} {:?} {:?}", file.file_name(), f.app, f.made_at, f.categories);
            for s in &f.series {
                let read = s.chapters.iter().filter(|c| c.read).count();
                println!("  {} | {:?} {:?} | {read}/{} | {:?} | {:?}", s.title, s.status, s.score, s.chapters.len(), s.source.as_ref().map(|s| &s.name), s.pages);
            }
        }
    }
}
