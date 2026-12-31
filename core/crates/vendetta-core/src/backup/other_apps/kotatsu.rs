//! Parses the backups of Kotatsu and its successors. They don't have chapter numbers, so the progress is calculated from the read fraction of the series.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read};

use serde_json::Value;

use crate::error::Result;
use super::*;

pub(super) fn parse(contents: &Contents) -> Result<Option<ImportedLibrary>> {
    let Contents::Zip(data) = contents else { return Ok(None) };
    Ok(read_archive(data)?.map(|lists| parse_library(&lists)))
}

/// The JSON lists that the import uses, by name. `None` if the file is from another app.
fn read_archive(data: &[u8]) -> Result<Option<HashMap<String, Value>>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| unknown_format())?;
    let mut remaining_bytes = MAX_UNPACKED_BYTES;
    let mut lists = HashMap::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|_| unknown_format())?;
        // Files are in a folder if the user unpacked and repacked the archive.
        let name = file.name().rsplit('/').next().unwrap_or_default().trim_end_matches(".json").to_lowercase();
        if !["index", "history", "categories", "favourites", "scrobbling"].contains(&name.as_str()) {
            continue;
        }
        let mut text = vec![];
        file.take(remaining_bytes + 1).read_to_end(&mut text)?;
        remaining_bytes = remaining_bytes.checked_sub(text.len() as u64).ok_or_else(too_large_error)?;
        lists.insert(name, serde_json::from_slice::<Value>(&text).unwrap_or_default());
    }
    Ok((lists.contains_key("history") || lists.contains_key("favourites")).then_some(lists))
}

fn parse_library(lists: &HashMap<String, Value>) -> ImportedLibrary {
    let list = |name: &str| lists.get(name).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut names: Vec<_> = list("categories").iter().filter_map(|c| Some((c["sort_key"].as_i64()?, c["category_id"].as_i64()?, non_empty_text(&c["title"])?))).collect();
    names.sort();
    // The history also has series that were only opened once, so it is only used if there are no favorites.
    let favorites: HashSet<_> = list("favourites").iter().filter_map(|f| f["manga_id"].as_i64()).collect();
    let mut order = vec![];
    let mut series_by_id: BTreeMap<i64, ImportedSeries> = BTreeMap::new();
    for entry in list("favourites").iter().chain(list("history")) {
        let (Some(id), Some(title)) = (entry["manga_id"].as_i64(), non_empty_text(&entry["manga"]["title"])) else { continue };
        if !favorites.is_empty() && !favorites.contains(&id) {
            continue;
        }
        let s = series_by_id.entry(id).or_insert_with(|| {
            order.push(id);
            let manga = &entry["manga"];
            ImportedSeries {
                title,
                other_titles: non_empty_text(&manga["alt_title"]).into_iter().flat_map(|t| t.split('\n').map(|t| t.trim().to_owned()).collect::<Vec<_>>()).collect(),
                cover: non_empty_text(&manga["cover_url"]),
                is_complete: matches!(manga["state"].as_str(), Some("FINISHED")),
                tracker_urls: non_empty_text(&manga["url"]).filter(|_| manga["source"].as_str() == Some("MANGADEX")).map(|id| mangadex_url(&id)).into_iter().collect(),
                ..Default::default()
            }
        });
        s.categories.extend(names.iter().find(|(_, c, _)| Some(*c) == entry["category_id"].as_i64()).map(|(_, _, n)| n.clone()).filter(|n| !s.categories.contains(n)));
        let (read_fraction, chapters) = (entry["percent"].as_f64().unwrap_or(-1.0), entry["chapters"].as_f64().unwrap_or(0.0));
        if read_fraction > 0.0 && read_fraction <= 1.0 && chapters > 0.0 {
            // The app rounds the fraction, so a small tolerance is added before rounding down to whole chapters.
            s.tracker_chapter = Some((read_fraction * chapters + 0.01).floor()).filter(|n| *n > 0.0);
            if read_fraction > 0.999 && s.is_complete {
                s.status = Some(TrackingStatus::Completed);
            }
        }
        // A series in the history has been started.
        if entry["updated_at"].as_i64().is_some() && s.status.is_none() {
            s.status = Some(TrackingStatus::Reading);
        }
    }
    for entry in list("scrobbling") {
        let Some(s) = entry["manga_id"].as_i64().and_then(|id| series_by_id.get_mut(&id)) else { continue };
        let url = entry["target_id"].as_i64().and_then(|id| Some(match entry["scrobbler"].as_i64()? {
            1 => format!("https://shikimori.one/mangas/{id}"),
            2 => format!("https://anilist.co/manga/{id}"),
            3 => format!("https://myanimelist.net/manga/{id}"),
            4 => format!("https://kitsu.app/manga/{id}"),
            6 => format!("https://mangabaka.org/{id}"),
            _ => return None,
        }));
        s.tracker_urls.extend(url);
        // The status of a tracker was set by the user, and its chapter number is exact.
        s.status = match entry["status"].as_str() {
            Some("PLANNED") => Some(TrackingStatus::Planned),
            Some("READING") => Some(TrackingStatus::Reading),
            Some("RE_READING") => Some(TrackingStatus::Rereading),
            Some("COMPLETED") => Some(TrackingStatus::Completed),
            Some("ON_HOLD") => Some(TrackingStatus::OnHold),
            Some("DROPPED") => Some(TrackingStatus::Dropped),
            _ => s.status,
        };
        s.tracker_chapter = entry["chapter"].as_f64().filter(|n| *n > 0.0).or(s.tracker_chapter);
        s.score = entry["rating"].as_f64().filter(|r| *r > 0.0 && *r <= 1.0).map(|r| (r * 100.0).round() / 10.0).or(s.score);
    }
    let created_at = lists.get("index").and_then(|i| i[0]["created_at"].as_i64().or(i["created_at"].as_i64())).map(|t| t / 1000);
    let series = order.iter().filter_map(|id| series_by_id.remove(id)).collect();
    ImportedLibrary { app: "Kotatsu", created_at, series, categories: names.into_iter().map(|(_, _, n)| n).collect(), ..Default::default() }
}
