//! Parses the backups of other reader apps (Mihon and its forks, Aidoku, Paperback and Kotatsu) and lists that users keep themselves.

mod aidoku;
pub(super) mod csv;
mod kotatsu;
pub(super) mod mihon;
mod paperback;

use std::collections::HashSet;
use std::io::{Cursor, Read};

use flate2::read::GzDecoder;
use serde_json::{Map, Value, json};

use crate::{ReaderMode, TrackingStatus};
use crate::error::{CoreError, Result};
use crate::sources::chapter_matching::comparison_key;
use crate::t;
use super::{MAX_UNPACKED_BYTES, possible_time};

/// The contents of another app's backup, in the same form for all apps.
#[derive(Debug, Default)]
pub struct ImportedLibrary {
    pub app: &'static str,
    /// Seconds since 1970.
    pub created_at: Option<i64>,
    pub series: Vec<ImportedSeries>,
    /// In the user's order.
    pub categories: Vec<String>,
    /// How many series are missing, because the other place no longer has them.
    pub left_out_count: u32,
}

#[derive(Debug, Default, Clone)]
pub struct ImportedSeries {
    pub title: String,
    pub other_titles: Vec<String>,
    pub cover: Option<String>,
    /// Pages of the series on trackers and similar sites, which identify it with certainty.
    pub tracker_urls: Vec<String>,
    /// Only a status that the user set. Otherwise it is derived from the chapters.
    pub status: Option<TrackingStatus>,
    /// From 0 to 10.
    pub score: Option<f64>,
    /// The highest chapter among the trackers of the series.
    pub tracker_chapter: Option<f64>,
    pub volume: Option<f64>,
    /// A date such as "2026-03-18", or only its year or its year and month.
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub rereads: Option<u32>,
    pub note: Option<String>,
    /// Whether the series is completed and no more chapters are expected.
    pub is_complete: bool,
    pub categories: Vec<String>,
    pub chapters: Vec<ImportedChapter>,
    pub source: Option<ImportedSource>,
    /// The reading mode, if the user set one for the series.
    pub reader_mode: Option<ReaderMode>,
    /// When the last chapter was read, or came out, if `chapters` doesn't say so.
    pub read_at: Option<i64>,
    /// Whether the user has probably read further, because some read chapters no longer exist.
    pub is_progress_uncertain: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ImportedChapter {
    pub number: f64,
    pub is_read: bool,
    pub page_index: u32,
    /// 0 if the app doesn't save it.
    pub page_count: u32,
    pub read_at: Option<i64>,
    pub seconds: i64,
    pub is_bookmarked: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ImportedSource {
    pub name: String,
    /// Only set for Mihon's sources, which are the ones that also run here.
    pub id: Option<i64>,
    pub manga: String,
}

/// A file, unpacked far enough that every format can tell whether it is one of its own.
enum Contents<'a> {
    /// What was in a file that was packed with gzip.
    Unpacked(Vec<u8>),
    /// An archive with several files.
    Zip(&'a [u8]),
    /// From JSON or a property list.
    Json(Value),
    Text(&'a [u8]),
}

/// Parses the backup of one app. `None` if the file is from another one.
type Parser = fn(&Contents) -> Result<Option<ImportedLibrary>>;

/// The formats, in the order in which they are tried. A new one only needs its own file, and its name in the texts.
const PARSERS: &[Parser] = &[mihon::parse, kotatsu::parse, paperback::parse, aidoku::parse, csv::parse];

fn open_contents(data: &[u8]) -> Result<Contents<'_>> {
    Ok(match data {
        [0x1f, 0x8b, ..] => {
            let mut unpacked = vec![];
            GzDecoder::new(data).take(MAX_UNPACKED_BYTES + 1).read_to_end(&mut unpacked).map_err(|_| unknown_format())?;
            if unpacked.len() as u64 > MAX_UNPACKED_BYTES {
                return Err(too_large_error());
            }
            if unpacked.starts_with(b"{") {
                let error = crate::backup::backup_error(data);
                return Err(error.unwrap_or_else(|| CoreError::plugin(t::import::THIS_IS_A_BACKUP_OF_VENDETTA.get())));
            }
            Contents::Unpacked(unpacked)
        }
        [b'P', b'K', 3, 4, ..] => Contents::Zip(data),
        [b'b', b'p', b'l', b'i', b's', b't', ..] | [b'<', ..] => Contents::Json(plist_to_json(plist::from_reader(Cursor::new(data)).map_err(|_| unknown_format())?)),
        [b'{' | b'[', ..] => Contents::Json(serde_json::from_slice(data).map_err(|_| unknown_format())?),
        _ => Contents::Text(data),
    })
}

/// Converts a property list to JSON. Dates become seconds since 1970.
fn plist_to_json(value: plist::Value) -> Value {
    match value {
        plist::Value::Array(a) => a.into_iter().map(plist_to_json).collect(),
        plist::Value::Dictionary(d) => Value::Object(d.into_iter().map(|(k, v)| (k, plist_to_json(v))).collect::<Map<_, _>>()),
        plist::Value::Boolean(b) => json!(b),
        plist::Value::Date(d) => json!(std::time::SystemTime::from(d).duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())),
        plist::Value::Real(n) => json!(n),
        plist::Value::Integer(n) => n.as_signed().map_or(Value::Null, |n| json!(n)),
        plist::Value::String(s) => json!(s),
        _ => Value::Null,
    }
}

/// Detects the format of a file and parses it.
pub fn parse_import(data: &[u8]) -> Result<ImportedLibrary> {
    let contents = open_contents(data)?;
    let mut library = PARSERS.iter().find_map(|parse| parse(&contents).transpose()).unwrap_or_else(|| Err(unknown_format()))?;
    if library.series.is_empty() {
        return Err(if library.app == t::import::YOUR_LIST.get() { unknown_format() } else { CoreError::plugin(t::import::no_series(library.app)) });
    }
    let used: HashSet<_> = library.series.iter().flat_map(|s| &s.categories).cloned().collect();
    library.categories.retain(|c| used.contains(c));
    library.created_at = library.created_at.map(possible_time);
    for s in &mut library.series {
        // Some of the apps have no status, so their users make categories for it.
        if s.status.is_none() {
            s.status = s.categories.iter().find_map(|c| status_from_category(c));
        }
        s.categories.retain(|c| status_from_category(c).is_none());
        let mut seen = HashSet::from([s.title.clone()]);
        s.other_titles.retain(|t| !t.trim().is_empty() && seen.insert(t.clone()));
    }
    library.categories.retain(|c| status_from_category(c).is_none());
    Ok(library)
}

fn unknown_format() -> CoreError {
    CoreError::plugin(t::import::THIS_ISNT_A_BACKUP_OF_VENDETTA.get())
}
fn too_large_error() -> CoreError {
    CoreError::plugin(t::import::THIS_BACKUP_IS_TOO_LARGE.get())
}

/// The status that a category name stands for.
fn status_from_category(category: &str) -> Option<TrackingStatus> {
    Some(match comparison_key(category).as_str() {
        "reading" | "currentlyreading" => TrackingStatus::Reading,
        "rereading" => TrackingStatus::Rereading,
        "completed" | "complete" | "finished" => TrackingStatus::Completed,
        "onhold" | "hold" | "paused" => TrackingStatus::OnHold,
        "dropped" => TrackingStatus::Dropped,
        "plantoread" | "planned" | "planning" | "ptr" | "toread" | "wanttoread" => TrackingStatus::Planned,
        _ => return None,
    })
}

pub(super) fn mangadex_url(id: &str) -> String {
    format!("https://mangadex.org/title/{id}")
}


fn text_or_empty(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
fn non_empty_text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}
fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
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
        let chapter = |n: f32, read: bool| Chapter { url: format!("/c/{n}"), name: format!("Ch {n}"), read, bookmark: n == 1.0, page: if read { 0 } else { 6 }, number: n, ..Default::default() };
        let backup = Backup {
            manga: vec![
                Manga {
                    source: 7, url: "/manga/one".into(), title: "One".into(), status: 1, cover: None,
                    chapters: vec![chapter(3.0, false), chapter(2.1, true), chapter(1.0, true), chapter(-1.0, true)],
                    categories: vec![1, 0], favorite: None, viewer: 1, viewer_flags: Some(0x0c),
                    tracking: vec![Track { service: 2, url: "https://anilist.co/manga/11".into(), chapter: 2.0, score: 85.0, status: 3, ..Default::default() }],
                    history: vec![History { url: "/c/2.1".into(), read_at: 1_700_000_000_000, duration: 90_000 }],
                    ..Default::default()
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
    fn parses_mihon_backup() {
        let library = parse_import(&mihon_file()).unwrap();
        assert_eq!((library.app, library.series.len()), ("Mihon", 2));
        assert_eq!(library.categories, ["Favourites", "Later"], "in order, without empty categories");
        let one = &library.series[0];
        assert_eq!((one.status, one.score, one.tracker_chapter), (Some(TrackingStatus::OnHold), Some(8.5), Some(2.0)));
        assert_eq!(one.chapters.iter().map(|c| c.number).collect::<Vec<_>>(), [3.0, 2.1, 1.0]);
        assert_eq!((one.chapters[1].read_at, one.chapters[1].seconds), (Some(1_700_000_000), 90));
        assert_eq!((one.chapters[0].page_index, one.chapters[2].is_bookmarked), (6, true));
        assert_eq!(one.source.as_ref().unwrap().name, "Some Scans");
        assert!(library.series[1].is_complete);
        assert_eq!((one.reader_mode, library.series[1].reader_mode), (Some(ReaderMode::LongStrip), None));
    }

    #[test]
    fn parses_aidoku_backup() {
        let chapters = [1, 2, 3].map(|n| json!({ "sourceId": "multi.mangadex", "mangaId": "m", "id": n.to_string(), "chapter": n }));
        let sessions = [(1, 100, 160), (1, 500, 530), (2, 700, 600), (3, 10, 20)].map(|(chapter, start, end)| {
            json!({ "sourceId": "multi.mangadex", "mangaId": "m", "chapterId": chapter.to_string(), "startDate": start, "endDate": end })
        });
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
            "readingSessions": sessions,
        });
        let mut binary = vec![];
        plist::to_writer_binary(&mut binary, &backup).unwrap();
        for file in [backup.to_string().into_bytes(), binary] {
            let library = parse_import(&file).unwrap();
            let one = &library.series[0];
            assert_eq!((library.series.len(), one.status, library.created_at), (1, Some(TrackingStatus::Dropped), Some(1_700_000_000)));
            assert_eq!((&library.categories, &one.categories), (&vec!["Good".to_owned()], &vec!["Good".to_owned()]));
            assert_eq!(one.tracker_urls, ["https://myanimelist.net/manga/5", "https://mangadex.org/title/m"]);
            assert_eq!(one.chapters.iter().map(|c| (c.number, c.is_read, c.page_index, c.page_count)).collect::<Vec<_>>(), [(1.0, true, 8, 0), (2.0, false, 3, 20), (-1.0, false, 0, 0)]);
            assert_eq!(one.chapters.iter().map(|c| c.seconds).collect::<Vec<_>>(), [90, 0, 0], "an end before the start doesn't count");
        }
    }

    #[test]
    fn parses_paperback_backup() {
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
        let library = parse_import(&zip.finish().unwrap().into_inner()).unwrap();
        let one = &library.series[0];
        assert_eq!((one.title.as_str(), &one.other_titles, &library.categories), ("One", &vec!["Uno".to_owned()], &vec!["A".to_owned(), "B".to_owned()]));
        let mut chapters: Vec<_> = one.chapters.iter().map(|c| (c.number, c.is_read, c.page_index, c.read_at)).collect();
        chapters.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(chapters, [(1.0, true, 0, Some(1_678_307_200)), (2.5, false, 3, None)]);
    }

    #[test]
    fn parses_kotatsu_backup() {
        let manga = |id: i64, title: &str, state: &str| json!({ "id": id, "title": title, "alt_title": "Uno\nUn", "url": "/x", "source": "SOME", "state": state });
        let files = [
            ("index", json!([{ "created_at": 1_700_000_000_000_i64 }])),
            ("categories", json!([{ "category_id": 1, "sort_key": 2, "title": "B" }, { "category_id": 2, "sort_key": 1, "title": "A" }])),
            ("favourites", json!([
                { "manga_id": 7, "category_id": 1, "manga": manga(7, "One", "ONGOING") }, { "manga_id": 7, "category_id": 2, "manga": manga(7, "One", "ONGOING") },
                { "manga_id": 8, "category_id": 1, "manga": manga(8, "Two", "FINISHED") }, { "manga_id": 9, "category_id": 1, "manga": manga(9, "Three", "ONGOING") },
            ])),
            ("history", json!([
                { "manga_id": 7, "updated_at": 1, "percent": 0.4499, "chapters": 20, "manga": manga(7, "One", "ONGOING") },
                { "manga_id": 8, "updated_at": 1, "percent": 1.0, "chapters": 50, "manga": manga(8, "Two", "FINISHED") },
                { "manga_id": 5, "updated_at": 1, "percent": 1.0, "chapters": 50, "manga": manga(5, "Only looked at", "FINISHED") },
            ])),
            ("scrobbling", json!([{ "manga_id": 8, "scrobbler": 2, "target_id": 11, "status": "ON_HOLD", "chapter": 48, "rating": 0.85 }])),
        ];
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, rows) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(rows.to_string().as_bytes()).unwrap();
        }
        let library = parse_import(&zip.finish().unwrap().into_inner()).unwrap();
        assert_eq!((library.app, library.created_at, library.series.len()), ("Kotatsu", Some(1_700_000_000), 3));
        let [one, two, three] = &library.series[..] else { panic!() };
        assert_eq!((one.status, one.tracker_chapter, &one.categories, &one.other_titles), (Some(TrackingStatus::Reading), Some(9.0), &vec!["B".to_owned(), "A".to_owned()], &vec!["Uno".to_owned(), "Un".to_owned()]));
        assert_eq!((two.status, two.tracker_chapter, two.score, &two.tracker_urls), (Some(TrackingStatus::OnHold), Some(48.0), Some(8.5), &vec!["https://anilist.co/manga/11".to_owned()]));
        assert_eq!((three.status, three.tracker_chapter, &library.categories), (None, None, &vec!["A".to_owned(), "B".to_owned()]));
    }

    #[test]
    fn parses_legacy_paperback_backup() {
        let backup = json!({
            "date": 700_000_000,
            "library": [{ "manga": { "id": "I", "titles": ["One"], "status": "Completed" }, "libraryTabs": [{ "name": "Reading", "sortOrder": 0 }] }],
            "sourceMangas": [{ "mangaId": "m", "sourceId": "S", "manga": { "id": "I" } }],
            "chapterMarkers": [{ "chapter": { "chapNum": 4, "mangaId": "m", "sourceId": "S" }, "completed": true, "time": 700_000_000 }],
        });
        let library = parse_import(backup.to_string().as_bytes()).unwrap();
        assert_eq!((library.series[0].status, library.series[0].chapters.len(), library.categories.len()), (Some(TrackingStatus::Reading), 1, 0));
    }

    #[test]
    fn rejects_unknown_files() {
        for file in [&b""[..], b"hello", b"{}", b"PK\x03\x04", b"bplist00", b"<html>", &[0x1f, 0x8b, 1]] {
            assert!(parse_import(file).is_err());
        }
        // An archive that none of the formats knows.
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        zip.start_file::<_, ()>("notes", Default::default()).unwrap();
        assert_eq!(parse_import(&zip.finish().unwrap().into_inner()).unwrap_err(), unknown_format());
    }

    /// Backups of real apps, which can't be in the repository: `VENDETTA_BACKUPS=dir cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn parses_real_backups() {
        for file in std::fs::read_dir(std::env::var("VENDETTA_BACKUPS").unwrap()).unwrap().flatten() {
            let library = parse_import(&std::fs::read(file.path()).unwrap()).unwrap();
            println!("{:?}: {} {:?} {:?}", file.file_name(), library.app, library.created_at, library.categories);
            for s in &library.series {
                let read = s.chapters.iter().filter(|c| c.is_read).count();
                let minutes = s.chapters.iter().map(|c| c.seconds).sum::<i64>() / 60;
                println!("  {} | {:?} {:?} | {read}/{} | {minutes} min | {:?} | {:?}", s.title, s.status, s.score, s.chapters.len(), s.source.as_ref().map(|s| &s.name), s.tracker_urls);
            }
        }
    }
}
