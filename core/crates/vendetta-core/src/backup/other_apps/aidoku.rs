//! Parses Aidoku's backups.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::error::Result;
use crate::series::chapter_numbers::round_chapter_number;
use super::*;

/// Converts a property list to JSON. Dates become seconds since 1970, as in Aidoku's older backups.
pub(super) fn plist_to_json(value: plist::Value) -> Value {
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

pub(super) fn parse_aidoku(backup: &Value) -> Result<ImportedLibrary> {
    if !backup["library"].is_array() || !backup["manga"].is_array() {
        return Err(unknown_format());
    }
    let key = |v: &Value, id: &str| (text_or_empty(&v["sourceId"]), text_or_empty(&v[id]));
    let manga: HashMap<_, _> = array(backup, "manga").iter().map(|m| (key(m, "id"), m)).collect();
    let numbers: HashMap<_, _> = array(backup, "chapters").iter()
        .filter_map(|c| Some(((key(c, "mangaId"), text_or_empty(&c["id"])), c["chapter"].as_f64()?)))
        .collect();
    let mut chapters: HashMap<_, Vec<ImportedChapter>> = HashMap::new();
    let mut totals: HashMap<_, usize> = HashMap::new();
    for (id, _) in numbers.keys() {
        *totals.entry(id.clone()).or_default() += 1;
    }
    // Newer versions save every time a chapter was open. Older ones don't, and then nothing is known about the time.
    let mut seconds: HashMap<_, i64> = HashMap::new();
    for session in array(backup, "readingSessions") {
        let (Some(start), Some(end)) = (session["startDate"].as_f64(), session["endDate"].as_f64()) else { continue };
        *seconds.entry((key(session, "mangaId"), text_or_empty(&session["chapterId"]))).or_default() += (end - start).max(0.0) as i64;
    }
    for h in array(backup, "history") {
        let id = key(h, "mangaId");
        // Readings of chapters without a known number are left out, because guessing the number from the id is unreliable.
        let chapter = (id.clone(), text_or_empty(&h["chapterId"]));
        let Some(n) = numbers.get(&chapter) else { continue };
        chapters.entry(id).or_default().push(ImportedChapter {
            number: round_chapter_number(*n),
            is_read: h["completed"].as_bool().unwrap_or(false),
            // Aidoku counts pages from 1.
            page_index: h["progress"].as_i64().map_or(0, |p| (p - 1).clamp(0, 100_000) as u32),
            page_count: h["total"].as_i64().map_or(0, |p| p.clamp(0, 100_000) as u32),
            read_at: h["dateRead"].as_f64().map(|t| t as i64).filter(|t| *t > 0),
            seconds: seconds.get(&chapter).copied().unwrap_or(0),
            ..Default::default()
        });
    }
    let mut tracker_urls: HashMap<_, Vec<String>> = HashMap::new();
    for t in array(backup, "trackItems") {
        let id = text_or_empty(&t["id"]);
        let url = match t["trackerId"].as_str() {
            Some("anilist") => format!("https://anilist.co/manga/{id}"),
            Some("myanimelist") => format!("https://myanimelist.net/manga/{id}"),
            Some("mangabaka") => format!("https://mangabaka.org/{id}"),
            Some("kitsu") => format!("https://kitsu.app/manga/{id}"),
            _ => continue,
        };
        tracker_urls.entry(key(t, "mangaId")).or_default().push(url);
    }
    let series = array(backup, "library").iter().filter_map(|entry| {
        let id = key(entry, "mangaId");
        let m = manga.get(&id)?;
        let mut tracker_urls = tracker_urls.remove(&id).unwrap_or_default();
        let source = id.0.rsplit('.').next().unwrap_or(&id.0).to_owned();
        if source == "mangadex" {
            tracker_urls.push(mangadex_url(&id.1));
        }
        let mut chapters = chapters.remove(&id).unwrap_or_default();
        // Placeholders for the unread chapters, so that the series doesn't count as completely read.
        let read_count = chapters.len();
        chapters.extend((read_count..totals.get(&id).copied().unwrap_or(0)).map(|_| ImportedChapter { number: -1.0, ..Default::default() }));
        Some(ImportedSeries {
            title: non_empty_text(&m["title"])?,
            cover: non_empty_text(&m["cover"]),
            tracker_urls,
            is_complete: m["status"].as_i64() == Some(2),
            categories: array(entry, "categories").iter().filter_map(non_empty_text).collect(),
            chapters,
            source: Some(ImportedSource { name: source, id: None, manga: id.1 }),
            ..Default::default()
        })
    });
    let series = series.collect();
    // Newer versions save an object for each category instead of its name.
    let categories = array(backup, "categories").iter().filter_map(|c| non_empty_text(c).or_else(|| non_empty_text(&c["title"]))).collect();
    Ok(ImportedLibrary { app: "Aidoku", created_at: backup["date"].as_f64().map(|t| t as i64), series, categories })
}
