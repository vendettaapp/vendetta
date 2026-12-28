//! Parses the backups of Mihon and its forks.

use std::collections::HashMap;

use prost::Message;

use crate::{ReaderMode, TrackingStatus};
use crate::error::Result;
use crate::series::chapter_numbers::round_chapter_number;
use super::*;

#[derive(Message)]
pub(super) struct Backup {
    #[prost(message, repeated, tag = "1")]
    pub(super) manga: Vec<Manga>,
    #[prost(message, repeated, tag = "2")]
    pub(super) categories: Vec<Category>,
    #[prost(message, repeated, tag = "101")]
    pub(super) sources: Vec<Source>,
}

#[derive(Message)]
pub(super) struct Manga {
    #[prost(int64, tag = "1")]
    pub(super) source: i64,
    #[prost(string, tag = "2")]
    pub(super) url: String,
    #[prost(string, tag = "3")]
    pub(super) title: String,
    #[prost(int32, tag = "8")]
    pub(super) status: i32,
    #[prost(string, optional, tag = "9")]
    pub(super) cover: Option<String>,
    #[prost(message, repeated, tag = "16")]
    pub(super) chapters: Vec<Chapter>,
    /// The reading mode. Newer versions save it in `viewer_flags`.
    #[prost(int32, tag = "14")]
    pub(super) viewer: i32,
    #[prost(int32, optional, tag = "103")]
    pub(super) viewer_flags: Option<i32>,
    /// The `order` of the categories, not their ids.
    #[prost(int64, repeated, tag = "17")]
    pub(super) categories: Vec<i64>,
    #[prost(message, repeated, tag = "18")]
    pub(super) tracking: Vec<Track>,
    /// Whether the series is in the library. Missing means yes.
    #[prost(bool, optional, tag = "100")]
    pub(super) favorite: Option<bool>,
    #[prost(message, repeated, tag = "104")]
    pub(super) history: Vec<History>,
}

#[derive(Message)]
pub(super) struct Category {
    #[prost(string, tag = "1")]
    pub(super) name: String,
    #[prost(int64, tag = "2")]
    pub(super) order: i64,
}

#[derive(Message)]
pub(super) struct Source {
    #[prost(string, tag = "1")]
    pub(super) name: String,
    #[prost(int64, tag = "2")]
    pub(super) id: i64,
}

#[derive(Message)]
pub(super) struct Chapter {
    #[prost(string, tag = "1")]
    pub(super) url: String,
    #[prost(string, tag = "2")]
    pub(super) name: String,
    #[prost(bool, tag = "4")]
    pub(super) read: bool,
    #[prost(bool, tag = "5")]
    pub(super) bookmark: bool,
    #[prost(int64, tag = "6")]
    pub(super) page: i64,
    #[prost(float, tag = "9")]
    pub(super) number: f32,
}

#[derive(Message)]
pub(super) struct Track {
    #[prost(int32, tag = "1")]
    pub(super) service: i32,
    #[prost(string, tag = "4")]
    pub(super) url: String,
    #[prost(float, tag = "6")]
    pub(super) chapter: f32,
    #[prost(float, tag = "8")]
    pub(super) score: f32,
    #[prost(int32, tag = "9")]
    pub(super) status: i32,
}

#[derive(Message)]
pub(super) struct History {
    #[prost(string, tag = "1")]
    pub(super) url: String,
    /// Milliseconds, like `duration`.
    #[prost(int64, tag = "2")]
    pub(super) read_at: i64,
    #[prost(int64, tag = "3")]
    pub(super) duration: i64,
}

pub(super) fn parse_mihon(data: &[u8]) -> Result<ImportedLibrary> {
    let mut backup = Backup::decode(data).map_err(|_| unknown_format())?;
    backup.categories.sort_by_key(|c| c.order);
    let names: HashMap<i64, &str> = backup.sources.iter().map(|s| (s.id, s.name.as_str())).collect();
    let series = backup.manga.iter().filter(|m| m.favorite != Some(false) && !m.title.trim().is_empty()).map(|m| {
        let source = names.get(&m.source).copied().unwrap_or_default().to_owned();
        let history: HashMap<_, _> = m.history.iter().map(|h| (h.url.as_str(), h)).collect();
        let mut tracker_urls: Vec<_> = m.tracking.iter().map(|t| t.url.clone()).filter(|u| u.starts_with("http")).collect();
        if source.starts_with("MangaDex") {
            tracker_urls.extend(m.url.rsplit('/').find(|p| !p.is_empty()).map(mangadex_url));
        }
        ImportedSeries {
            title: m.title.clone(),
            cover: m.cover.clone(),
            tracker_urls,
            status: m.tracking.iter().find_map(tracker_status),
            score: m.tracking.iter().find_map(tracker_score),
            tracker_chapter: m.tracking.iter().map(|t| round_chapter_number(t.chapter.into())).filter(|n| n.is_finite() && *n > 0.0).reduce(f64::max),
            is_complete: m.status == 2,
            categories: backup.categories.iter().filter(|c| m.categories.contains(&c.order)).map(|c| c.name.clone()).collect(),
            chapters: m.chapters.iter().filter(|c| c.number >= 0.0).map(|c| {
                let h = history.get(c.url.as_str());
                ImportedChapter {
                    number: round_chapter_number(c.number.into()),
                    is_read: c.read,
                    page_index: c.page.clamp(0, 100_000) as u32,
                    page_count: 0,
                    read_at: h.map(|h| h.read_at / 1000).filter(|t| *t > 0),
                    seconds: h.map_or(0, |h| h.duration.max(0) / 1000),
                    is_bookmarked: c.bookmark,
                }
            }).collect(),
            source: Some(ImportedSource { name: source, id: Some(m.source), manga: m.url.clone() }),
            reader_mode: match m.viewer_flags.unwrap_or(m.viewer) & 7 {
                1 => Some(ReaderMode::LeftToRight),
                2 => Some(ReaderMode::RightToLeft),
                3 => Some(ReaderMode::Vertical),
                4 => Some(ReaderMode::LongStrip),
                5 => Some(ReaderMode::LongStripWithGaps),
                _ => None,
            },
            ..Default::default()
        }
    });
    let series = series.collect();
    Ok(ImportedLibrary { app: "Mihon", created_at: None, series, categories: backup.categories.iter().map(|c| c.name.clone()).collect() })
}

/// The number of each status depends on the tracker.
pub(super) fn tracker_status(t: &Track) -> Option<TrackingStatus> {
    use TrackingStatus::*;
    let statuses: &[(i32, TrackingStatus)] = match t.service {
        1 => &[(1, Reading), (2, Completed), (3, OnHold), (4, Dropped), (6, Planned), (7, Rereading)],
        // AniList, Kitsu, Shikimori, MangaBaka and Comick.
        2 | 3 | 4 | 11 | 12 => &[(1, Reading), (2, Completed), (3, OnHold), (4, Dropped), (5, Planned), (6, Rereading)],
        5 => &[(1, Planned), (2, Completed), (3, Reading), (4, OnHold), (5, Dropped)],
        7 => &[(0, Reading), (1, Planned), (2, Completed), (3, Dropped), (4, OnHold)],
        10 => &[(0, Reading), (1, Completed), (2, OnHold), (3, Dropped), (4, Planned), (5, Rereading)],
        _ => &[],
    };
    statuses.iter().find(|(n, _)| *n == t.status).map(|(_, s)| *s)
}

pub(super) fn tracker_score(t: &Track) -> Option<f64> {
    let scale = match t.service {
        2 | 11 => 10.0,
        3 => 2.0,
        1 | 4 | 5 | 7 | 10 | 12 => 1.0,
        _ => return None,
    };
    let score = f64::from(t.score) / scale;
    (score > 0.0 && score <= 10.0).then_some(score)
}
