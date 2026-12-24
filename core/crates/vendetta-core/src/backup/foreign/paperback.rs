//! Paperback.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use serde_json::{Map, Value};

use crate::error::Result;
use crate::sources::matching::words;
use super::*;

/// Seconds since 2001. Apple's "never" is far before that.
pub(super) fn apple_time(v: &Value) -> Option<i64> {
    v.as_f64().filter(|t| *t > 0.0).map(|t| t as i64 + 978_307_200)
}

/// By kind. Large kinds are split over several files.
pub(super) fn paperback_files(data: &[u8]) -> Result<HashMap<String, Map<String, Value>>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| unknown())?;
    let mut left = LIMIT;
    let mut kinds: HashMap<String, Map<String, Value>> = HashMap::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| unknown())?;
        let name = file.name().rsplit('/').next().unwrap_or_default().trim_start_matches('_').to_owned();
        let Some((kind, _)) = name.split_once("_V4") else { continue };
        let mut text = vec![];
        file.take(left + 1).read_to_end(&mut text)?;
        left = left.checked_sub(text.len() as u64).ok_or_else(too_large)?;
        if let Ok(Value::Object(rows)) = serde_json::from_slice(&text) {
            kinds.entry(kind.to_owned()).or_default().extend(rows);
        }
    }
    if kinds.contains_key("LIBRARY_MANGA") { Ok(kinds) } else { Err(unknown()) }
}

pub(super) fn paperback(mut kinds: HashMap<String, Map<String, Value>>) -> Result<Foreign> {
    let mut take = |kind: &str| kinds.remove(kind).unwrap_or_default();
    let (library, sources, infos) = (take("LIBRARY_MANGA"), take("SOURCE_MANGA"), take("MANGA_INFO"));
    let (chapters, markers) = (take("CHAPTER"), take("CHAPTER_PROGRESS_MARKER"));
    let mut read: HashMap<&str, Vec<ForeignChapter>> = HashMap::new();
    let marked: HashMap<_, _> = markers.iter().map(|(id, m)| (m["chapter"]["id"].as_str().unwrap_or(id), m)).collect();
    for (id, c) in &chapters {
        if let (Some(source), Some(chapter)) = (c["sourceManga"]["id"].as_str(), paperback_chapter(c, marked.get(id.as_str()).copied())) {
            read.entry(source).or_default().push(chapter);
        }
    }
    let mut series: Vec<_> = library.values().filter_map(|entry| {
        let own = [&entry["primarySource"]].into_iter().chain(rows(entry, "secondarySources")).chain(rows(entry, "trackedSources"));
        let ids: Vec<_> = own.filter_map(|r| r["id"].as_str()).collect();
        let info = ids.iter().find_map(|id| infos.get(sources.get(*id)?["mangaInfo"]["id"].as_str()?))?;
        let mut found = paperback_series(entry, info, ids.iter().filter_map(|id| sources.get(*id)))?;
        found.chapters = ids.iter().flat_map(|id| read.get(id).cloned().unwrap_or_default()).collect();
        Some((entry["dateBookmarked"].as_f64().unwrap_or(0.0), found))
    }).collect();
    series.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    let tabs = library.values().flat_map(|e| rows(e, "libraryTabs"));
    Ok(Foreign { app: "Paperback", made_at: None, categories: paperback_tabs(tabs), series: series.into_iter().map(|s| s.1).collect() })
}

/// One file with everything, from before version 0.8.
pub(super) fn old_paperback(backup: &Value) -> Result<Foreign> {
    let mut sources: HashMap<&str, Vec<&Value>> = HashMap::new();
    for s in rows(backup, "sourceMangas") {
        sources.entry(s["manga"]["id"].as_str().unwrap_or_default()).or_default().push(s);
    }
    let mut read: HashMap<(&str, &str), Vec<ForeignChapter>> = HashMap::new();
    for m in rows(backup, "chapterMarkers") {
        let c = &m["chapter"];
        if let (Some(source), Some(manga), Some(chapter)) = (c["sourceId"].as_str(), c["mangaId"].as_str(), paperback_chapter(c, Some(m))) {
            read.entry((source, manga)).or_default().push(chapter);
        }
    }
    let series = rows(backup, "library").iter().filter_map(|entry| {
        let own = sources.get(entry["manga"]["id"].as_str()?).cloned().unwrap_or_default();
        let mut found = paperback_series(entry, &entry["manga"], own.iter().copied())?;
        found.chapters = own.iter().flat_map(|s| read.get(&(s["sourceId"].as_str()?, s["mangaId"].as_str()?)).cloned()).flatten().collect();
        // Only opened chapters are in the file.
        found.is_complete = false;
        Some(found)
    });
    let series = series.collect();
    let tabs = rows(backup, "library").iter().flat_map(|e| rows(e, "libraryTabs"));
    Ok(Foreign { app: "Paperback", made_at: apple_time(&backup["date"]), series, categories: paperback_tabs(tabs) })
}

pub(super) fn paperback_tabs<'a>(tabs: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut tabs: Vec<_> = tabs.filter_map(|t| Some((t["sortOrder"].as_i64().unwrap_or(0), some(t).or_else(|| some(&t["name"]))?))).collect();
    tabs.sort();
    tabs.dedup();
    tabs.into_iter().map(|t| t.1).collect()
}

pub(super) fn paperback_chapter(c: &Value, marker: Option<&Value>) -> Option<ForeignChapter> {
    let n = c["chapNum"].as_f64().filter(|n| *n >= 0.0)?;
    let Some(m) = marker else { return Some(ForeignChapter { number: n, ..Default::default() }) };
    let count = |key: &str| m[key].as_i64().unwrap_or(0).clamp(0, 100_000) as u32;
    Some(ForeignChapter {
        number: n,
        read: m["completed"].as_bool().unwrap_or(false),
        page: count("lastPage"),
        pages: count("totalPages"),
        read_at: apple_time(&m["time"]),
        ..Default::default()
    })
}

pub(super) fn paperback_series<'a>(entry: &Value, info: &Value, sources: impl Iterator<Item = &'a Value>) -> Option<ForeignSeries> {
    let mut titles = rows(info, "titles").iter().filter_map(some);
    let (mut pages, mut source) = (vec![], None);
    for s in sources {
        let (name, manga) = (text(&s["sourceId"]), text(&s["mangaId"]));
        match name.to_lowercase() {
            n if n.contains("mangadex") => pages.push(mangadex(&manga)),
            n if n.contains("anilist") => pages.push(format!("https://anilist.co/manga/{manga}")),
            n if n.contains("myanimelist") => pages.push(format!("https://myanimelist.net/manga/{manga}")),
            _ => {}
        }
        source.get_or_insert(ForeignSource { name, id: None, manga });
    }
    Some(ForeignSeries {
        title: titles.next()?,
        other_titles: titles.collect(),
        cover: some(&info["image"]),
        pages,
        is_complete: words(&text(&info["status"])) == "completed",
        categories: rows(entry, "libraryTabs").iter().filter_map(|t| some(t).or_else(|| some(&t["name"]))).collect(),
        source,
        ..Default::default()
    })
}
