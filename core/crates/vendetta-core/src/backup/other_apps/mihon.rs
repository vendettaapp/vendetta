//! Parses the backups of Mihon and its forks, and writes them.
//!
//! In a file for those apps, the fields that they require are always written, also when they are 0 or empty. They don't read a file without them.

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
    /// In milliseconds.
    #[prost(int64, tag = "13")]
    pub(super) added_at: i64,
    /// The reading mode. Newer versions save it in `viewer_flags`.
    #[prost(int32, tag = "14")]
    pub(super) viewer: i32,
    #[prost(int32, optional, tag = "103")]
    pub(super) viewer_flags: Option<i32>,
    /// The `order` of the categories, not their ids. Those apps don't read packed numbers.
    #[prost(int64, repeated, packed = "false", tag = "17")]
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
    #[prost(string, optional, tag = "3")]
    pub(super) group: Option<String>,
    #[prost(bool, tag = "4")]
    pub(super) read: bool,
    #[prost(bool, tag = "5")]
    pub(super) bookmark: bool,
    #[prost(int64, tag = "6")]
    pub(super) page: i64,
    /// In milliseconds.
    #[prost(int64, tag = "8")]
    pub(super) released_at: i64,
    #[prost(float, tag = "9")]
    pub(super) number: f32,
    /// The position in the list of the source, newest first.
    #[prost(int64, tag = "10")]
    pub(super) position: i64,
}

#[derive(Message)]
pub(super) struct Track {
    #[prost(int32, tag = "1")]
    pub(super) service: i32,
    /// The entry at the tracker. Required, but 0 if it isn't known.
    #[prost(int64, optional, tag = "2")]
    pub(super) entry: Option<i64>,
    #[prost(string, tag = "4")]
    pub(super) url: String,
    #[prost(string, tag = "5")]
    pub(super) title: String,
    #[prost(float, tag = "6")]
    pub(super) chapter: f32,
    #[prost(float, tag = "8")]
    pub(super) score: f32,
    #[prost(int32, tag = "9")]
    pub(super) status: i32,
    /// The series at the tracker.
    #[prost(int64, tag = "100")]
    pub(super) series: i64,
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

pub(super) fn parse(contents: &Contents) -> Result<Option<ImportedLibrary>> {
    let Contents::Unpacked(data) = contents else { return Ok(None) };
    let mut backup = Backup::decode(data.as_slice()).map_err(|_| unknown_format())?;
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
    Ok(Some(ImportedLibrary { app: "Mihon", created_at: None, series, categories: backup.categories.iter().map(|c| c.name.clone()).collect(), ..Default::default() }))
}

/// The number of each status depends on the tracker.
fn statuses(service: i32) -> &'static [(i32, TrackingStatus)] {
    use TrackingStatus::*;
    match service {
        1 => &[(1, Reading), (2, Completed), (3, OnHold), (4, Dropped), (6, Planned), (7, Rereading)],
        // AniList, Kitsu, Shikimori, MangaBaka and Comick.
        2 | 3 | 4 | 11 | 12 => &[(1, Reading), (2, Completed), (3, OnHold), (4, Dropped), (5, Planned), (6, Rereading)],
        5 => &[(1, Planned), (2, Completed), (3, Reading), (4, OnHold), (5, Dropped)],
        7 => &[(0, Reading), (1, Planned), (2, Completed), (3, Dropped), (4, OnHold)],
        10 => &[(0, Reading), (1, Completed), (2, OnHold), (3, Dropped), (4, Planned), (5, Rereading)],
        _ => &[],
    }
}
pub(super) fn tracker_status(t: &Track) -> Option<TrackingStatus> {
    statuses(t.service).iter().find(|(n, _)| *n == t.status).map(|(_, s)| *s)
}

/// By how much a score is higher than one from 0 to 10.
fn score_scale(service: i32) -> Option<f64> {
    Some(match service {
        2 | 11 => 10.0,
        3 => 2.0,
        1 | 4 | 5 | 7 | 10 | 12 => 1.0,
        _ => return None,
    })
}
pub(super) fn tracker_score(t: &Track) -> Option<f64> {
    let score = f64::from(t.score) / score_scale(t.service)?;
    (score > 0.0 && score <= 10.0).then_some(score)
}

/// A series for a file that those apps can open.
pub(in crate::backup) struct ExportedSeries {
    /// The number of the source, which is the same in those apps.
    pub source: i64,
    pub source_name: String,
    pub manga: String,
    pub title: String,
    pub cover: Option<String>,
    /// Seconds since 1970, or 0.
    pub added_at: i64,
    pub categories: Vec<String>,
    pub reader_mode: Option<ReaderMode>,
    pub tracks: Vec<ExportedTrack>,
    /// In the order of the source.
    pub chapters: Vec<ExportedChapter>,
}
pub(in crate::backup) struct ExportedTrack {
    /// The tracker's id in this app.
    pub tracker: String,
    pub series: String,
    pub status: TrackingStatus,
    pub chapter: f64,
    /// From 0 to 10.
    pub score: f64,
}
pub(in crate::backup) struct ExportedChapter {
    /// What the source calls it.
    pub id: String,
    pub name: String,
    pub group: Option<String>,
    pub released_at: Option<i64>,
    pub number: Option<f64>,
    pub is_read: bool,
    pub is_bookmarked: bool,
    pub page: u32,
    pub read_at: Option<i64>,
    pub seconds: i64,
}

impl ExportedTrack {
    /// Only for trackers with the same ids in those apps.
    fn to_track(&self, title: &str) -> Option<Track> {
        let (service, address) = match self.tracker.as_str() {
            "net.myanimelist" => (1, "https://myanimelist.net/manga/"),
            "co.anilist" => (2, "https://anilist.co/manga/"),
            _ => return None,
        };
        Some(Track {
            service,
            entry: Some(0),
            url: format!("{address}{}", self.series),
            title: title.to_owned(),
            chapter: self.chapter as f32,
            score: (self.score * score_scale(service)?) as f32,
            status: statuses(service).iter().find(|(_, status)| *status == self.status)?.0,
            series: self.series.parse().ok()?,
        })
    }
}

/// `categories` are all of the user, in their order.
pub(in crate::backup) fn write(series: Vec<ExportedSeries>, categories: &[String]) -> Vec<u8> {
    let mut sources: Vec<Source> = vec![];
    for s in &series {
        if !sources.iter().any(|known| known.id == s.source) {
            sources.push(Source { name: s.source_name.clone(), id: s.source });
        }
    }
    let manga = series.into_iter().map(|s| {
        let mode = s.reader_mode.map_or(0, |mode| match mode {
            ReaderMode::Automatic => 0,
            ReaderMode::LeftToRight => 1,
            ReaderMode::RightToLeft => 2,
            ReaderMode::Vertical => 3,
            ReaderMode::LongStrip => 4,
            ReaderMode::LongStripWithGaps => 5,
        });
        Manga {
            source: s.source,
            url: s.manga,
            tracking: s.tracks.iter().filter_map(|t| t.to_track(&s.title)).collect(),
            title: s.title,
            status: 0,
            cover: s.cover,
            added_at: s.added_at * 1000,
            history: s.chapters.iter().filter_map(|c| Some(History { url: c.id.clone(), read_at: c.read_at? * 1000, duration: c.seconds * 1000 })).collect(),
            chapters: s.chapters.into_iter().enumerate().map(|(position, c)| Chapter {
                // Required.
                name: if c.name.is_empty() { c.id.clone() } else { c.name },
                url: c.id,
                group: c.group,
                read: c.is_read,
                bookmark: c.is_bookmarked,
                page: c.page.into(),
                released_at: c.released_at.unwrap_or_default() * 1000,
                number: c.number.map_or(-1.0, |n| n as f32),
                position: position as i64,
            }).collect(),
            viewer: mode,
            viewer_flags: Some(mode),
            categories: categories.iter().enumerate().filter(|(_, name)| s.categories.contains(name)).map(|(i, _)| i as i64).collect(),
            favorite: Some(true),
        }
    }).collect();
    let categories = categories.iter().enumerate().map(|(i, name)| Category { name: name.clone(), order: i as i64 }).collect();
    Backup { manga, categories, sources }.encode_to_vec()
}
