//! Writes the library as a backup that Mihon and the apps based on it can open.
//!
//! Those apps know a series by its source, and a chapter by what the source calls it. So only series that are linked to a source on this
//! device can go along, with the chapters that the source listed here before.

use std::collections::{HashMap, HashSet};
use std::io::Write;

use flate2::{Compression, write::GzEncoder};
use serde::de::IgnoredAny;

use crate::backup::other_apps::mihon::{self, ExportedChapter, ExportedSeries, ExportedTrack};
use crate::error::Result;
use crate::library::text_search::parse_number;
use crate::dates::parse_timestamp;
use crate::log::LogArea;
use crate::series::chapters::{Chapter, group_uploads};
use crate::sources::SourceBackend;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter, releases_of_chapter};
use crate::{CategoryRule, ChapterProgress, LibraryEntry, SourceLink, Tracking, Vendetta, t};

#[derive(Debug, Clone, uniffi::Record)]
pub struct MihonExport {
    /// The file, or `None` if no series can go along.
    pub data: Option<Vec<u8>>,
    /// What to say once the file is saved: how many series are in it, and how many aren't. Without a file, why there is none.
    pub report: String,
}

#[uniffi::export]
impl Vendetta {
    /// The series of a tracker's library with their progress, history, bookmarks and categories. Nothing is requested.
    pub fn export_for_mihon(&self, tracker: String) -> Result<MihonExport> {
        let (mut library, restricted) = (self.library(tracker.clone())?, self.restricted_series()?);
        // Everyone can read the file, so locked series are left out.
        library.retain(|e| !e.all_ids().any(|id| self.is_locked(&restricted, &tracker, id)));
        let mut categories = self.store.categories(&tracker)?;
        categories.retain(|c| c.rule != CategoryRule::Locked);
        let mut categories_by_series: HashMap<&str, Vec<String>> = HashMap::new();
        for category in &categories {
            category.series.iter().for_each(|id| categories_by_series.entry(id).or_default().push(category.name.clone()));
        }
        let max_score = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking?.score).map_or(10.0, |s| s.max);

        // Two entries can have the same page of a source. Those apps only have it once.
        let mut pages = HashSet::new();
        let (count, mut series) = (library.len(), vec![]);
        for entry in &library {
            if let Some(mut exported) = self.export_series(&tracker, entry, max_score)?
                && pages.insert((exported.source, exported.manga.clone()))
            {
                exported.categories = entry.all_ids().flat_map(|id| categories_by_series.get(id.as_str()).cloned().unwrap_or_default()).collect();
                series.push(exported);
            }
        }
        if series.is_empty() {
            return Ok(MihonExport { data: None, report: t::backup::NOTHING_FOR_MIHON.into() });
        }
        let (exported_count, names) = (series.len(), categories.iter().map(|c| c.name.clone()).collect::<Vec<_>>());
        let mut file = GzEncoder::new(vec![], Compression::default());
        file.write_all(&mihon::write(series, &names))?;
        self.platform.log_note(LogArea::Backups, format!("Exported {exported_count} of {count} series for other apps"));
        let left_out = count - exported_count;
        let report = [
            Some(t::backup::exported_for_mihon(exported_count as u64)),
            (left_out > 0).then(|| t::backup::not_exported_for_mihon(left_out as u64)),
        ];
        Ok(MihonExport { data: Some(file.finish()?), report: report.into_iter().flatten().collect::<Vec<_>>().join("\n") })
    }
}

impl Vendetta {
    /// `None` without a source that those apps can have as well.
    fn export_series(&self, tracker: &str, entry: &LibraryEntry, max_score: f64) -> Result<Option<ExportedSeries>> {
        for id in entry.all_ids() {
            let link = self.source_links(tracker.to_owned(), id.clone())?.into_iter().find(|l| l.backend == SourceBackend::Device && l.source.parse::<i64>().is_ok());
            let Some(link) = link else { continue };
            let (owner, series) = self.resolve_series(tracker.to_owned(), id.clone());
            let listed = self.cached_chapter_lists(std::slice::from_ref(&link))?.into_iter().next().map(|(_, chapters)| chapters).unwrap_or_default();
            let (history, unread) = self.store.chapter_marks(&owner, &series)?;
            let marks = Marks {
                history: history.into_iter().map(|r| (r.chapter.clone(), r)).collect(),
                unread,
                bookmarks: self.bookmarks(owner.clone(), Some(series.clone()))?.into_iter().map(|b| b.chapter).collect(),
                seconds: self.store.seconds_by_chapter(&owner, &series)?,
            };
            let page_chapters = self.chapters_of_source(tracker, id, &link, &listed)?;
            let mut exported_ids = HashSet::new();
            let chapters = listed.into_iter().zip(page_chapters).map(|(listed, chapter)| {
                // Each release is a chapter of its own there. The history only gets the first, or the time would count several times.
                let is_first = chapter.as_ref().is_some_and(|c| exported_ids.insert(c.id.clone()));
                marks.export(&chapter.unwrap_or_default(), listed, &entry.tracking, is_first)
            }).collect();
            let tracks = entry.all_ids().map(|id| self.resolve_series(tracker.to_owned(), id.clone())).map(|(tracker, series)| Ok(ExportedTrack {
                status: entry.tracking.status,
                // Linked trackers can count differently, and those apps would send the number of another one.
                chapter: parse_number(self.tracking_of(&tracker, &series)?.as_ref().unwrap_or(&entry.tracking).chapter.as_deref()).unwrap_or_default(),
                score: entry.tracking.score.unwrap_or_default() / max_score * 10.0,
                tracker,
                series,
            })).collect::<Result<_>>()?;
            return Ok(Some(ExportedSeries {
                source: link.source.parse().unwrap_or_default(),
                source_name: link.source_name,
                manga: link.manga,
                title: entry.item.title.clone(),
                // Those of a server or of files only work here.
                cover: entry.item.cover.clone().or(link.cover).filter(|url| url.starts_with("http")),
                added_at: entry.added_at.as_deref().and_then(parse_timestamp).unwrap_or_default(),
                categories: vec![],
                reader_mode: self.own_reader_mode(&owner, &series)?,
                tracks,
                chapters,
            }));
        }
        Ok(None)
    }

    /// For each chapter in the list of a source, the one on the page of the series that it belongs to. That page is asked because the ids of the
    /// marks depend on the whole list, and one source may only have some of its volumes. Nothing may be renamed after the list of one source.
    pub(crate) fn chapters_of_source(&self, tracker: &str, id: &str, link: &SourceLink, listed: &[SourceChapter]) -> Result<Vec<Option<Chapter>>> {
        let (owner, series) = self.resolve_series(tracker.to_owned(), id.to_owned());
        let languages = self.preferred_chapter_languages(tracker.to_owned(), id.to_owned())?;
        let language = languages.iter().find(|language| self.cached::<IgnoredAny>(&owner, "chapters", (&series, language)).is_some());
        let page = self.cached_chapters_with_age(tracker.to_owned(), id.to_owned(), language.map_or("en", String::as_str));
        // The source's list alone. If numbers repeat in each volume, it is unknown which volume the marks belong to.
        let list = self.merge_chapter_lists(&owner, &series, &[(link.clone(), listed.to_vec())])?;
        let of_list = (list.implausible_number, list.volumes_restart, list.of_source);
        let mut own_chapters = group_uploads(list);
        own_chapters.iter_mut().filter(|c| c.volume.is_some() && c.number.is_some()).for_each(|c| c.id.clear());
        self.number_chapters(&owner, &series, &mut own_chapters, of_list)?;

        let indexes: HashMap<&str, usize> = listed.iter().enumerate().map(|(i, c)| (c.id.as_str(), i)).collect();
        let is_first = self.source_links(tracker.to_owned(), id.to_owned())?.first() == Some(link);
        let of_link = Some(&link.source_name).filter(|_| !is_first);
        let mut found: Vec<Option<Chapter>> = vec![None; listed.len()];
        let mut others = vec![];
        for chapter in page.map(|(chapters, _)| chapters).unwrap_or_default() {
            let uploads: Vec<_> = chapter.uploads.iter().filter(|u| u.source.as_ref() == of_link).filter_map(|u| indexes.get(u.id.as_str())).collect();
            if uploads.is_empty() {
                others.push(chapter);
            } else {
                uploads.into_iter().for_each(|i| found[*i] = Some(chapter.clone()));
            }
        }
        // The page has them from the tracker or from another source, so they are matched like when they are read.
        let (choices, offset) = (self.store.chapter_matches(&owner, &series, link)?, self.chapter_offset(&owner, &series)?);
        for chapter in others {
            let ChapterMatch::Found { index } = match_chapter(&chapter, listed, &choices, &[], None, offset) else { continue };
            let releases = releases_of_chapter(listed, index as usize);
            for i in releases.iter().filter_map(|c| indexes.get(c.id.as_str())).chain([&(index as usize)]) {
                found[*i].get_or_insert_with(|| chapter.clone());
            }
        }
        // The page doesn't have new ones yet, and isn't stored forever. Those can still be before the progress, but only a list without a page
        // knows their marks.
        let (has_page, has_volumes) = (found.iter().any(Option::is_some), found.iter().flatten().any(|c| c.volume.is_some()));
        for chapter in own_chapters {
            let chapter = if has_page { Chapter { id: String::new(), volume: chapter.volume.clone().filter(|_| has_volumes), ..chapter } } else { chapter };
            for i in chapter.uploads.iter().filter_map(|u| indexes.get(u.id.as_str())) {
                found[*i].get_or_insert_with(|| chapter.clone());
            }
        }
        Ok(found)
    }
}

/// What the user has done with the chapters of a series, by the chapters' ids.
struct Marks {
    history: HashMap<String, ChapterProgress>,
    unread: HashSet<String>,
    bookmarks: HashSet<String>,
    seconds: HashMap<String, i64>,
}
impl Marks {
    fn export(&self, chapter: &Chapter, listed: SourceChapter, tracking: &Tracking, has_history: bool) -> ExportedChapter {
        let reading = self.history.get(&chapter.id);
        let is_read = reading.is_some_and(|r| r.is_finished) || !self.unread.contains(&chapter.id) && chapter.is_read_with(Some(tracking));
        ExportedChapter {
            id: listed.id,
            name: listed.name,
            group: listed.group,
            released_at: listed.released_at,
            number: parse_number(listed.number.as_deref()),
            is_read,
            is_bookmarked: self.bookmarks.contains(&chapter.id),
            page: reading.filter(|_| !is_read).map_or(0, |r| r.page),
            read_at: reading.filter(|r| has_history && r.page_count > 0).map(|r| r.read_at),
            seconds: self.seconds.get(&chapter.id).copied().unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::backup::other_apps::parse_import;
    use crate::store::ChapterListKey;
    use crate::tests::Fixture;
    use crate::{ReaderMode, ReaderScope, SeriesItem, TrackingStatus};

    fn t() -> String {
        "test".into()
    }
    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: format!("Series {id}"), ..Default::default() }
    }
    fn link(source: &str, manga: &str) -> SourceLink {
        SourceLink { backend: SourceBackend::Device, source: source.into(), source_name: "Some Scans".into(), manga: manga.into(), title: "T".into(), cover: Some("https://site.example/a.jpg".into()), detail: None }
    }
    fn chapter(number: &str, group: &str) -> SourceChapter {
        SourceChapter { id: format!("/c/{number}/{group}"), name: format!("Chapter {number}"), number: Some(number.into()), volume: None, group: Some(group.into()), released_at: Some(1_700_000_000), detail: None }
    }

    #[test]
    fn exported_library_can_be_imported() {
        let f = Fixture::new();
        let core = f.open();
        let tracking = Tracking { status: TrackingStatus::OnHold, chapter: Some("2".into()), score: Some(8.5), ..Default::default() };
        for id in ["a", "no source", "server", "locked"] {
            core.set_tracking(t(), item(id), Some(tracking.clone())).unwrap();
        }
        let page = link("7", "/manga/a");
        core.store.add_source_link("test", "a", &page).unwrap();
        core.store.add_source_link("test", "server", &SourceLink { backend: SourceBackend::Server, ..link("7", "/manga/b") }).unwrap();
        core.store.add_source_link("test", "locked", &link("7", "/manga/c")).unwrap();
        core.add_category(t(), "Secret".into()).unwrap();
        core.set_category_membership(t(), "Secret".into(), vec!["locked".into()], true).unwrap();
        core.set_category_rule(t(), "Secret".into(), CategoryRule::Locked).unwrap();
        core.store.cache_chapter_list(&ChapterListKey::from(&page), &[chapter("4", "A"), chapter("3", "A"), chapter("2", "B"), chapter("2", "A"), chapter("1", "A")]).unwrap();
        core.add_category(t(), "Unused".into()).unwrap();
        core.add_category(t(), "Good".into()).unwrap();
        core.set_category_membership(t(), "Good".into(), vec!["a".into()], true).unwrap();
        core.set_reader_mode(ReaderScope::Series { tracker: t(), id: "a".into() }, Some(ReaderMode::LongStrip)).unwrap();
        let read = |chapter: &str, page, is_finished, seconds| {
            let progress = ChapterProgress { chapter: chapter.into(), name: chapter.into(), page, page_offset: 0.0, page_count: 20, is_finished, read_at: 1_700_000_100 };
            core.store.record_reading("test", &item("a"), &progress, seconds).unwrap();
        };
        read("c2", 19, true, 60);
        read("c3", 6, false, 30);
        core.add_bookmark(t(), crate::Bookmark { item: item("a"), chapter: "c1".into(), name: "Chapter 1".into(), added_at: 0 }).unwrap();

        let export = core.export_for_mihon(t()).unwrap();
        assert!(core.export_for_mihon("other".into()).unwrap().data.is_none(), "an empty file is of no use");
        assert_eq!(export.report, format!("{}\n{}", t::backup::exported_for_mihon(1), t::backup::not_exported_for_mihon(2)), "nobody should learn of the locked one");
        let library = parse_import(&export.data.unwrap()).unwrap();
        assert_eq!((library.app, library.categories.len(), library.series.len()), ("Mihon", 1, 1), "the import leaves out empty categories");
        let one = &library.series[0];
        let source = one.source.as_ref().unwrap();
        assert_eq!((one.title.as_str(), source.id, source.name.as_str(), source.manga.as_str()), ("Series a", Some(7), "Some Scans", "/manga/a"));
        assert_eq!((one.categories.as_slice(), one.reader_mode), (["Good".to_owned()].as_slice(), Some(ReaderMode::LongStrip)));
        assert_eq!(one.cover.as_deref(), Some("https://site.example/a.jpg"));
        let chapters: Vec<_> = one.chapters.iter().map(|c| (c.number, c.is_read, c.page_index, c.seconds, c.is_bookmarked)).collect();
        assert_eq!(chapters, [(4.0, false, 0, 0, false), (3.0, false, 6, 30, false), (2.0, true, 0, 60, false), (2.0, true, 0, 0, false), (1.0, true, 0, 0, true)]);
        assert_eq!(one.chapters[1].read_at, Some(1_700_000_100));
    }

    /// A tracker's list has three volumes that start again at chapter 1, and the source only has the last two.
    #[test]
    fn marks_stay_with_their_chapters_if_a_source_lacks_volumes() {
        let f = Fixture::new();
        let core = f.open();
        core.set_tracking(t(), item("a"), Some(Tracking::default())).unwrap();
        let page = link("7", "/manga/a");
        core.store.add_source_link("test", "a", &page).unwrap();
        let of_volume = |volume: &str| SourceChapter { id: format!("/c/{volume}"), volume: Some(volume.into()), ..chapter("1", "A") };
        core.store.cache_chapter_list(&ChapterListKey::from(&page), &[of_volume("3"), of_volume("2")]).unwrap();
        let uploads = ["3", "2", "1"].map(|volume| serde_json::json!({ "id": format!("t{volume}"), "number": "1", "volume": volume }));
        core.cache_response("test", "chapters", ("a", "en"), &serde_json::json!({ "uploads": uploads, "volumesRestart": true })).unwrap();
        for id in ["c1", "v2 c1"] {
            let progress = ChapterProgress { chapter: id.into(), name: id.into(), page: 19, page_offset: 0.0, page_count: 20, is_finished: true, read_at: 1_700_000_100 };
            core.store.record_reading("test", &item("a"), &progress, 60).unwrap();
        }
        let marks = || core.store.chapter_marks("test", "a").unwrap();
        let before = marks();
        let one = parse_import(&core.export_for_mihon(t()).unwrap().data.unwrap()).unwrap().series.remove(0);
        assert_eq!(one.chapters.iter().map(|c| (c.is_read, c.seconds)).collect::<Vec<_>>(), [(false, 0), (true, 60)]);
        assert_eq!(marks(), before);
    }

    /// The check in the background found chapter 51, but the page wasn't opened since. The source's chapter 50 is the tracker's 150.
    #[test]
    fn new_chapters_are_unread_with_a_chapter_offset() {
        let f = Fixture::new();
        let core = f.open();
        core.set_tracking(t(), item("a"), Some(Tracking { chapter: Some("150".into()), ..Default::default() })).unwrap();
        let page = link("7", "/manga/a");
        core.store.add_source_link("test", "a", &page).unwrap();
        core.set_chapter_offset(t(), "a".into(), 0, 100).unwrap();
        core.store.cache_chapter_list(&ChapterListKey::from(&page), &[chapter("51", "A"), chapter("50", "A"), chapter("49", "A")]).unwrap();
        let uploads = ["50", "49"].map(|number| serde_json::json!({ "id": format!("/c/{number}/A"), "number": number }));
        core.cache_response("test", "chapters", ("a", "en"), &serde_json::json!({ "uploads": uploads, "ofSource": true })).unwrap();
        let one = parse_import(&core.export_for_mihon(t()).unwrap().data.unwrap()).unwrap().series.remove(0);
        assert_eq!(one.chapters.iter().map(|c| c.is_read).collect::<Vec<_>>(), [false, true, true]);
    }

    #[test]
    fn each_tracker_goes_along_with_its_own_chapter() {
        let f = Fixture::new();
        let core = f.open();
        let (here, there) = (item("d:7:/manga/a"), item("11"));
        let at = |volume: &str, chapter: &str| Tracking { status: TrackingStatus::Reading, volume: Some(volume.into()), chapter: Some(chapter.into()), ..Default::default() };
        core.store.save_tracker("co.anilist", "1.0.0", "", "", "").unwrap();
        core.store.save_account("co.anilist", &crate::Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        core.store.add_source_link(BUILT_IN, &here.id, &link("7", "/manga/a")).unwrap();
        core.store.save_edit(BUILT_IN, here.clone(), Some(at("5", "1"))).unwrap();
        core.store.save_edit("co.anilist", there.clone(), Some(at("4", "45"))).unwrap();
        core.store.link_series((BUILT_IN, &here), ("co.anilist", &there)).unwrap();
        let entry = core.library(BUILT_IN.into()).unwrap().remove(0);
        let mut tracks: Vec<_> = core.export_series(BUILT_IN, &entry, 10.0).unwrap().unwrap().tracks.into_iter().map(|track| (track.tracker, track.chapter)).collect();
        tracks.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(tracks, [(BUILT_IN.to_owned(), 1.0), ("co.anilist".to_owned(), 45.0)]);
    }

    #[test]
    fn progress_on_a_tracker_goes_along() {
        for (tracker, max_score) in [("co.anilist", 100.0), ("net.myanimelist", 10.0)] {
            let track = ExportedTrack { tracker: tracker.into(), series: "11".into(), status: TrackingStatus::Rereading, chapter: 12.5, score: 85.0 / max_score };
            let series = ExportedSeries {
                source: -7, source_name: "Some Scans".into(), manga: "/a".into(), title: "A".into(), cover: None, added_at: 0, categories: vec![], reader_mode: None,
                tracks: vec![track, ExportedTrack { tracker: "other".into(), series: "1".into(), status: TrackingStatus::Reading, chapter: 1.0, score: 0.0 }], chapters: vec![],
            };
            let mut file = GzEncoder::new(vec![], Compression::default());
            file.write_all(&mihon::write(vec![series], &[])).unwrap();
            let one = parse_import(&file.finish().unwrap()).unwrap().series.remove(0);
            assert_eq!((one.status, one.tracker_chapter, one.tracker_urls.len()), (Some(TrackingStatus::Rereading), Some(12.5), 1), "{tracker}");
            assert!((one.score.unwrap() - 85.0 / max_score).abs() < 0.001);
        }
    }

    /// Those apps refuse the whole file if one of these is missing or packed, which the import here wouldn't notice.
    #[test]
    fn required_fields_are_written_even_if_they_are_empty() {
        let chapter = ExportedChapter { id: "/c".into(), name: String::new(), group: None, released_at: None, number: None, is_read: false, is_bookmarked: false, page: 0, read_at: None, seconds: 0 };
        let track = ExportedTrack { tracker: "co.anilist".into(), series: "11".into(), status: TrackingStatus::Reading, chapter: 0.0, score: 0.0 };
        let series = ExportedSeries {
            source: 7, source_name: "S".into(), manga: "/a".into(), title: "A".into(), cover: None, added_at: 0, categories: vec!["X".into(), "Y".into()], reader_mode: None,
            tracks: vec![track], chapters: vec![chapter],
        };
        let data = mihon::write(vec![series], &["X".into(), "Y".into()]);
        let contains = |bytes: &[u8]| data.windows(bytes.len()).any(|w| w == bytes);
        assert!(contains(&[2 << 3 | 2, 2, b'/', b'c']), "the name of a chapter");
        assert!(contains(&[1 << 3, 2, 2 << 3, 0]), "the entry at a tracker");
        assert!(contains(&[0x88, 0x01, 0, 0x88, 0x01, 1]), "each category on its own");
    }
}
