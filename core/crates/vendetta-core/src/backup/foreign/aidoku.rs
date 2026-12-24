//! Aidoku.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::error::Result;
use super::*;
use super::mihon::number;

/// Dates become seconds since 1970, as in Aidoku's older backups.
pub(super) fn json_of(value: plist::Value) -> Value {
    match value {
        plist::Value::Array(a) => a.into_iter().map(json_of).collect(),
        plist::Value::Dictionary(d) => Value::Object(d.into_iter().map(|(k, v)| (k, json_of(v))).collect::<Map<_, _>>()),
        plist::Value::Boolean(b) => json!(b),
        plist::Value::Date(d) => json!(std::time::SystemTime::from(d).duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())),
        plist::Value::Real(n) => json!(n),
        plist::Value::Integer(n) => n.as_signed().map_or(Value::Null, |n| json!(n)),
        plist::Value::String(s) => json!(s),
        _ => Value::Null,
    }
}

pub(super) fn aidoku(backup: &Value) -> Result<Foreign> {
    if !backup["library"].is_array() || !backup["manga"].is_array() {
        return Err(unknown());
    }
    let key = |v: &Value, id: &str| (text(&v["sourceId"]), text(&v[id]));
    let manga: HashMap<_, _> = rows(backup, "manga").iter().map(|m| (key(m, "id"), m)).collect();
    let numbers: HashMap<_, _> = rows(backup, "chapters").iter()
        .filter_map(|c| Some(((key(c, "mangaId"), text(&c["id"])), c["chapter"].as_f64()?)))
        .collect();
    let mut chapters: HashMap<_, Vec<ForeignChapter>> = HashMap::new();
    let mut totals: HashMap<_, usize> = HashMap::new();
    for (id, _) in numbers.keys() {
        *totals.entry(id.clone()).or_default() += 1;
    }
    for h in rows(backup, "history") {
        let id = key(h, "mangaId");
        // Without a chapter list, the id often still ends in the number, but guessing would be worse than leaving it out.
        let Some(n) = numbers.get(&(id.clone(), text(&h["chapterId"]))) else { continue };
        chapters.entry(id).or_default().push(ForeignChapter {
            number: number(*n as f32),
            read: h["completed"].as_bool().unwrap_or(false),
            // From 1.
            page: h["progress"].as_i64().map_or(0, |p| (p - 1).clamp(0, 100_000) as u32),
            pages: h["total"].as_i64().map_or(0, |p| p.clamp(0, 100_000) as u32),
            read_at: h["dateRead"].as_f64().map(|t| t as i64).filter(|t| *t > 0),
            ..Default::default()
        });
    }
    let mut pages: HashMap<_, Vec<String>> = HashMap::new();
    for t in rows(backup, "trackItems") {
        let id = text(&t["id"]);
        let page = match t["trackerId"].as_str() {
            Some("anilist") => format!("https://anilist.co/manga/{id}"),
            Some("myanimelist") => format!("https://myanimelist.net/manga/{id}"),
            Some("mangabaka") => format!("https://mangabaka.org/{id}"),
            Some("kitsu") => format!("https://kitsu.app/manga/{id}"),
            _ => continue,
        };
        pages.entry(key(t, "mangaId")).or_default().push(page);
    }
    let series = rows(backup, "library").iter().filter_map(|entry| {
        let id = key(entry, "mangaId");
        let m = manga.get(&id)?;
        let mut pages = pages.remove(&id).unwrap_or_default();
        let source = id.0.rsplit('.').next().unwrap_or(&id.0).to_owned();
        if source == "mangadex" {
            pages.push(mangadex(&id.1));
        }
        let mut chapters = chapters.remove(&id).unwrap_or_default();
        // So that it shows when some weren't read.
        let known = chapters.len();
        chapters.extend((known..totals.get(&id).copied().unwrap_or(0)).map(|_| ForeignChapter { number: -1.0, ..Default::default() }));
        Some(ForeignSeries {
            title: some(&m["title"])?,
            cover: some(&m["cover"]),
            pages,
            is_complete: m["status"].as_i64() == Some(2),
            categories: rows(entry, "categories").iter().filter_map(some).collect(),
            chapters,
            source: Some(ForeignSource { name: source, id: None, manga: id.1 }),
            ..Default::default()
        })
    });
    let series = series.collect();
    // Newer ones have more than a name.
    let categories = rows(backup, "categories").iter().filter_map(|c| some(c).or_else(|| some(&c["title"]))).collect();
    Ok(Foreign { app: "Aidoku", made_at: backup["date"].as_f64().map(|t| t as i64), series, categories })
}
