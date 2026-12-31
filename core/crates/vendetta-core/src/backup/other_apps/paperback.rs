//! Parses Paperback's backups.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use serde_json::{Map, Value};

use crate::error::Result;
use crate::sources::chapter_matching::comparison_key;
use super::*;

/// The archives of current versions, and the single JSON file of versions before 0.8.
pub(super) fn parse(contents: &Contents) -> Result<Option<ImportedLibrary>> {
    Ok(match contents {
        Contents::Zip(data) => read_archive(data)?.map(parse_library),
        Contents::Json(backup) if backup.get("sourceMangas").is_some() => Some(parse_legacy_library(backup)),
        _ => None,
    })
}

/// Converts seconds since 2001 to seconds since 1970. Apple's distant past, which means "never", gives `None`.
pub(super) fn from_apple_time(v: &Value) -> Option<i64> {
    v.as_f64().filter(|t| *t > 0.0).map(|t| t as i64 + 978_307_200)
}

/// The objects in the archive, by kind and id. `None` if it is from another app. A kind with many objects is split into several files.
fn read_archive(data: &[u8]) -> Result<Option<HashMap<String, Map<String, Value>>>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| unknown_format())?;
    let mut remaining_bytes = MAX_UNPACKED_BYTES;
    let mut kinds: HashMap<String, Map<String, Value>> = HashMap::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| unknown_format())?;
        let name = file.name().rsplit('/').next().unwrap_or_default().trim_start_matches('_').to_owned();
        let Some((kind, _)) = name.split_once("_V4") else { continue };
        let mut text = vec![];
        file.take(remaining_bytes + 1).read_to_end(&mut text)?;
        remaining_bytes = remaining_bytes.checked_sub(text.len() as u64).ok_or_else(too_large_error)?;
        if let Ok(Value::Object(rows)) = serde_json::from_slice(&text) {
            kinds.entry(kind.to_owned()).or_default().extend(rows);
        }
    }
    Ok(kinds.contains_key("LIBRARY_MANGA").then_some(kinds))
}

fn parse_library(mut kinds: HashMap<String, Map<String, Value>>) -> ImportedLibrary {
    let mut take = |kind: &str| kinds.remove(kind).unwrap_or_default();
    let (library, sources, infos) = (take("LIBRARY_MANGA"), take("SOURCE_MANGA"), take("MANGA_INFO"));
    let (chapters, markers) = (take("CHAPTER"), take("CHAPTER_PROGRESS_MARKER"));
    let mut chapters_by_source: HashMap<&str, Vec<ImportedChapter>> = HashMap::new();
    let markers_by_chapter: HashMap<_, _> = markers.iter().map(|(id, m)| (m["chapter"]["id"].as_str().unwrap_or(id), m)).collect();
    for (id, c) in &chapters {
        if let (Some(source), Some(chapter)) = (c["sourceManga"]["id"].as_str(), parse_chapter(c, markers_by_chapter.get(id.as_str()).copied())) {
            chapters_by_source.entry(source).or_default().push(chapter);
        }
    }
    let mut series: Vec<_> = library.values().filter_map(|entry| {
        let entry_sources = [&entry["primarySource"]].into_iter().chain(array(entry, "secondarySources")).chain(array(entry, "trackedSources"));
        let ids: Vec<_> = entry_sources.filter_map(|r| r["id"].as_str()).collect();
        let info = ids.iter().find_map(|id| infos.get(sources.get(*id)?["mangaInfo"]["id"].as_str()?))?;
        let mut series = parse_series(entry, info, ids.iter().filter_map(|id| sources.get(*id)))?;
        series.chapters = ids.iter().flat_map(|id| chapters_by_source.get(id).cloned().unwrap_or_default()).collect();
        Some((entry["dateBookmarked"].as_f64().unwrap_or(0.0), series))
    }).collect();
    series.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    let tabs = library.values().flat_map(|e| array(e, "libraryTabs"));
    ImportedLibrary { app: "Paperback", created_at: None, categories: category_names(tabs), series: series.into_iter().map(|s| s.1).collect(), ..Default::default() }
}

fn parse_legacy_library(backup: &Value) -> ImportedLibrary {
    let mut sources: HashMap<&str, Vec<&Value>> = HashMap::new();
    for s in array(backup, "sourceMangas") {
        sources.entry(s["manga"]["id"].as_str().unwrap_or_default()).or_default().push(s);
    }
    let mut chapters_by_manga: HashMap<(&str, &str), Vec<ImportedChapter>> = HashMap::new();
    for m in array(backup, "chapterMarkers") {
        let c = &m["chapter"];
        if let (Some(source), Some(manga), Some(chapter)) = (c["sourceId"].as_str(), c["mangaId"].as_str(), parse_chapter(c, Some(m))) {
            chapters_by_manga.entry((source, manga)).or_default().push(chapter);
        }
    }
    let series = array(backup, "library").iter().filter_map(|entry| {
        let series_sources = sources.get(entry["manga"]["id"].as_str()?).cloned().unwrap_or_default();
        let mut series = parse_series(entry, &entry["manga"], series_sources.iter().copied())?;
        series.chapters = series_sources.iter().flat_map(|s| chapters_by_manga.get(&(s["sourceId"].as_str()?, s["mangaId"].as_str()?)).cloned()).flatten().collect();
        // Only opened chapters are in the file.
        series.is_complete = false;
        Some(series)
    });
    let series = series.collect();
    let tabs = array(backup, "library").iter().flat_map(|e| array(e, "libraryTabs"));
    ImportedLibrary { app: "Paperback", created_at: from_apple_time(&backup["date"]), series, categories: category_names(tabs), ..Default::default() }
}

/// The names of the library tabs, in their order.
pub(super) fn category_names<'a>(tabs: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut tabs: Vec<_> = tabs.filter_map(|t| Some((t["sortOrder"].as_i64().unwrap_or(0), non_empty_text(t).or_else(|| non_empty_text(&t["name"]))?))).collect();
    tabs.sort();
    tabs.dedup();
    tabs.into_iter().map(|t| t.1).collect()
}

pub(super) fn parse_chapter(c: &Value, marker: Option<&Value>) -> Option<ImportedChapter> {
    let n = c["chapNum"].as_f64().filter(|n| *n >= 0.0)?;
    let Some(m) = marker else { return Some(ImportedChapter { number: n, ..Default::default() }) };
    let count = |key: &str| m[key].as_i64().unwrap_or(0).clamp(0, 100_000) as u32;
    Some(ImportedChapter {
        number: n,
        is_read: m["completed"].as_bool().unwrap_or(false),
        page_index: count("lastPage"),
        page_count: count("totalPages"),
        read_at: from_apple_time(&m["time"]),
        ..Default::default()
    })
}

pub(super) fn parse_series<'a>(entry: &Value, info: &Value, sources: impl Iterator<Item = &'a Value>) -> Option<ImportedSeries> {
    let mut titles = array(info, "titles").iter().filter_map(non_empty_text);
    let (mut tracker_urls, mut source) = (vec![], None);
    for s in sources {
        let (name, manga) = (text_or_empty(&s["sourceId"]), text_or_empty(&s["mangaId"]));
        match name.to_lowercase() {
            n if n.contains("mangadex") => tracker_urls.push(mangadex_url(&manga)),
            n if n.contains("anilist") => tracker_urls.push(format!("https://anilist.co/manga/{manga}")),
            n if n.contains("myanimelist") => tracker_urls.push(format!("https://myanimelist.net/manga/{manga}")),
            _ => {}
        }
        source.get_or_insert(ImportedSource { name, id: None, manga });
    }
    Some(ImportedSeries {
        title: titles.next()?,
        other_titles: titles.collect(),
        cover: non_empty_text(&info["image"]),
        tracker_urls,
        is_complete: comparison_key(&text_or_empty(&info["status"])) == "completed",
        categories: array(entry, "libraryTabs").iter().filter_map(|t| non_empty_text(t).or_else(|| non_empty_text(&t["name"]))).collect(),
        source,
        ..Default::default()
    })
}
