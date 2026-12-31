//! The numbers of chapters come from sites, servers and files, and can be dates, ids or mistakes. None may cost memory or time: nothing makes a list
//! with an entry for each number up to it.

use std::time::{Duration, Instant};

use futures::executor::block_on;
use serde_json::json;

use super::*;
use crate::library::history::ChapterProgress;
use crate::library::statistics::StatisticsPeriod;
use crate::library::volumes::released_volumes;
use crate::series::chapters::group_uploads;
use crate::sources::chapter_lists::missing_chapter_count;
use crate::sources::chapter_matching::SourceChapter;
use crate::store::{ChapterListKey, now};

const HUGE: [&str; 4] = ["20261224", "1000000000", "4294967296", "1e300"];
/// Each of these tests takes far less than a second. A loop up to one of the numbers takes minutes, or all memory.
const TIME_LIMIT: Duration = Duration::from_secs(20);

fn item(id: &str) -> SeriesItem {
    SeriesItem { id: id.into(), title: id.into(), ..Default::default() }
}
fn chapter(number: &str, volume: Option<&str>) -> SourceChapter {
    SourceChapter { id: number.into(), name: String::new(), number: Some(number.into()), volume: volume.map(str::to_owned), group: None, released_at: Some(now() - 1000), detail: None }
}

#[test]
fn a_tracker_can_jump_to_any_number() {
    let (fixture, started_at) = (Fixture::new(), Instant::now());
    let core = fixture.open();
    for (n, number) in HUGE.iter().enumerate() {
        let series = format!("s{n}");
        let report = |number: f64| core.store.record_tracker_releases("test", &[(series.clone(), number, Some(now()))]).unwrap();
        report(10.0);
        report(12.0);
        report(number.parse().unwrap());
        let list = core.store.chapter_list_ids().unwrap()[&ChapterListKey::for_tracker("test", &series)];
        assert_eq!(core.store.releases_since(list, 1).unwrap().len(), 4, "10, 11, 12 and {number}");
    }
    assert!(started_at.elapsed() < TIME_LIMIT);
}

#[test]
fn lists_with_huge_numbers_are_as_long_as_their_chapters() {
    let (fixture, started_at, t) = (Fixture::new(), Instant::now(), || "test".to_owned());
    let core = fixture.open();
    for number in HUGE {
        let numbers = [number, "4", "2", "1"];
        let uploads: Vec<_> = numbers.iter().map(|n| json!({ "id": n, "number": n, "groups": [] })).collect();
        let chapters = group_uploads(serde_json::from_value(json!({ "uploads": uploads })).unwrap());
        core.set_tracking(t(), item("a"), Some(Tracking { status: TrackingStatus::Reading, chapter: Some(number.into()), ..Default::default() })).unwrap();
        let content = core.chapter_list(t(), "a".into(), chapters.clone(), Default::default()).unwrap();
        assert_eq!(content.items.iter().map(|i| i.missing_above_count).sum::<u32>(), 1, "only 3 is missing");
        let session = ReadingSession::new(chapters.clone(), vec![], vec![], vec![], None, false);
        assert_eq!(session.missing_chapter_count(chapters[1].id.clone(), chapters[0].id.clone()), 0);

        let listed = |volume| numbers.map(|n| chapter(n, volume)).to_vec();
        assert_eq!(missing_chapter_count(&listed(None)), 1);
        let volumes = released_volumes(&[listed(Some("2")), listed(Some(number)), listed(Some("1"))].concat());
        assert!(volumes.len() <= 3 && volumes.iter().all(|v| v.chapter_count <= 4), "{number}");
    }
    assert!(started_at.elapsed() < TIME_LIMIT);
}

#[test]
fn imports_history_and_statistics_take_any_number() {
    let (fixture, started_at, t) = (Fixture::new(), Instant::now(), || "test".to_owned());
    let core = fixture.open();
    for (n, number) in HUGE.iter().enumerate() {
        let title = format!("s{n}");
        let file = core.open_import(format!("title,chapter,volume\n{title},{number},{number}").into_bytes()).unwrap();
        core.finish_import(t(), file, vec![ImportPick { index: 0, item: item(&title) }]).unwrap();
        let reading = ChapterProgress { chapter: format!("c{number}"), name: (*number).into(), page: u32::MAX - 1, page_offset: 0.0, page_count: u32::MAX, is_finished: true, read_at: now() };
        core.record_reading(t(), item(&title), reading, 60).unwrap();
    }
    assert_eq!(core.library(t()).unwrap().len(), HUGE.len());
    let statistics = core.reading_statistics(t(), StatisticsPeriod::All, 0, vec![]).unwrap();
    assert!(statistics.bars.len() < 100, "{}", statistics.bars.len());
    // The same from a backup.
    let backup = core.export_backup(None).unwrap();
    let other = Fixture::new();
    let other = other.open();
    block_on(other.restore_backup(backup, None)).unwrap();
    assert_eq!(other.library(t()).unwrap().len(), HUGE.len());
    assert!(started_at.elapsed() < TIME_LIMIT);
}
