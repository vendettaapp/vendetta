//! Joining and linking series, and the ids that trackers replace. Nothing that belongs to the user may get lost or stay behind.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;
use sha2::{Digest, Sha256};

use crate::all_sources::{BUILT_IN, listed_id, series_id};
use crate::backup::import::merge_tracking;
use crate::downloads::DownloadRecord;
use crate::library::text_search::parse_number;
use crate::library::volumes::KnownChapter;
use crate::sources::SourceBackend;
use crate::store::{JobKind, NewJob};
use super::*;

fn here() -> String {
    BUILT_IN.to_owned()
}
fn item(id: &str, title: &str) -> SeriesItem {
    SeriesItem { id: id.into(), title: title.into(), ..Default::default() }
}
fn local(source: &str, title: &str) -> SeriesItem {
    item(&series_id(SourceBackend::Device, source, "/series"), title)
}
fn at(chapter: &str) -> Tracking {
    Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() }
}
fn core_with_trackers(fixture: &Fixture, trackers: &[&str]) -> Arc<Vendetta> {
    let core = fixture.open();
    for tracker in trackers {
        core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
        core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
    }
    core
}
fn chapter_on(core: &Vendetta, tracker: &str, id: &str) -> Option<String> {
    core.store.entry(tracker, id).unwrap().and_then(|e| e.tracking.chapter)
}
/// The id under which the built-in library lists a series, which is that of the tracker with the most progress.
fn listed_as(core: &Vendetta, id: &str) -> String {
    core.library(here()).unwrap().into_iter().find(|e| e.item.id == id || e.other_ids.iter().any(|other| other == id)).unwrap().item.id
}
fn linked(core: &Vendetta, tracker: &str, id: &str) -> Vec<String> {
    core.store.linked_series(tracker, id).unwrap().into_iter().map(|t| format!("{}/{}", t.tracker, t.item.id)).collect()
}
fn reading(chapter: &str, at: i64) -> ChapterProgress {
    ChapterProgress { chapter: chapter.into(), name: chapter.into(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: at }
}
fn count(core: &Vendetta, sql: &str) -> i64 {
    core.store.db().query_row(sql, [], |r| r.get(0)).unwrap()
}
fn download(tracker: &str, item: &SeriesItem, chapter: &str) -> DownloadRecord {
    let chapter = crate::series::chapters::group_uploads(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": chapter }] })).unwrap()).remove(0);
    DownloadRecord { tracker: tracker.into(), item: item.clone(), chapter, source: None, page_count: 1, total_bytes: 5, is_automatic: false }
}

#[test]
fn merging_never_lowers_chapter_or_volume() {
    let at = |volume: Option<&str>, chapter: Option<&str>| Tracking { volume: volume.map(Into::into), chapter: chapter.map(Into::into), ..Default::default() };
    for (current, imported, merged) in [
        (at(Some("2"), Some("5")), at(None, Some("10")), at(Some("2"), Some("10"))),
        (at(Some("5"), None), at(None, Some("10")), at(Some("5"), Some("10"))),
        (at(None, Some("10")), at(Some("5"), None), at(Some("5"), Some("10"))),
        (at(None, Some("5")), at(None, Some("41-43")), at(None, Some("41-43"))),
        (at(None, Some("41-43")), at(None, Some("42")), at(None, Some("41-43"))),
        (at(None, Some("5")), at(None, Some("inf")), at(None, Some("5"))),
        (at(None, Some("Extra")), at(None, Some("3")), at(None, Some("Extra"))),
        (at(Some("2"), Some("30")), at(Some("3"), Some("28")), at(Some("2"), Some("30"))),
        (at(Some("2"), Some("5")), at(Some("1"), Some("10")), at(Some("2"), Some("5"))),
        (at(None, Some("30")), at(Some("1"), Some("3")), at(None, Some("30"))),
        (at(None, None), at(Some("1"), Some("3")), at(Some("1"), Some("3"))),
    ] {
        assert_eq!(merge_tracking(Some(&current), imported.clone()), merged, "{current:?} with {imported:?}");
    }
}

#[test]
fn linking_the_built_in_library_leaves_nothing_pending() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &["one"]);
    let own = local("1", "A");
    core.set_tracking(here(), own.clone(), Some(at("5"))).unwrap();
    core.set_tracking("one".into(), item("a", "A"), Some(at("20"))).unwrap();
    core.link_tracker_series("one".into(), item("a", "A"), here(), own.clone()).unwrap();
    assert_eq!(chapter_on(&core, BUILT_IN, &own.id).as_deref(), Some("20"));
    assert!(core.store.pending_edits(BUILT_IN).unwrap().is_empty());

    // Earlier versions left such a change.
    core.store.db().execute("INSERT OR REPLACE INTO outbox VALUES (?1, ?2, NULL, NULL)", [BUILT_IN, &own.id]).unwrap();
    drop(core);
    let core = fixture.open();
    assert!(core.store.pending_edits(BUILT_IN).unwrap().is_empty());
    assert_eq!(core.store.pending_edits("one").unwrap().len(), 1, "changes for a tracker stay");
}

#[test]
fn joining_on_this_device_leaves_no_rows_behind() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &["one", "two"]);
    let (kept, gone) = (local("1", "The Series"), local("2", "The Series"));
    core.set_tracking(here(), kept.clone(), Some(at("12"))).unwrap();
    core.set_tracking(here(), gone.clone(), Some(Tracking { score: Some(8.0), ..at("3") })).unwrap();
    for (tracker, id, twin, chapter) in [("one", "a", &kept, "12"), ("two", "x", &gone, "3")] {
        core.set_tracking(tracker.into(), item(id, "The Series"), Some(at(chapter))).unwrap();
        core.link_tracker_series(here(), twin.clone(), tracker.into(), item(id, "The Series")).unwrap();
    }
    core.add_category(here(), "Best".into()).unwrap();
    core.set_category_membership(here(), "Best".into(), vec![kept.id.clone(), gone.id.clone()], true).unwrap();
    for (series, newest, note) in [(&kept, 12.0, "Mine"), (&gone, 13.0, "Theirs")] {
        core.store.save_last_seen_chapter(BUILT_IN, &series.id, KnownChapter::Number(newest)).unwrap();
        core.set_series_options(here(), series.id.clone(), SeriesOptions { note: note.into(), ..Default::default() }).unwrap();
    }

    core.join_duplicates(listed_as(&core, &kept.id), listed_as(&core, &gone.id), false).unwrap();
    let progress = [(BUILT_IN, kept.id.as_str()), ("one", "a"), ("two", "x")].map(|(tracker, id)| chapter_on(&core, tracker, id));
    assert_eq!(progress, [(); 3].map(|()| Some("12".to_owned())), "all of them have the higher progress");
    assert_eq!(linked(&core, BUILT_IN, &kept.id), ["one/a", "two/x"]);
    assert!(core.store.entry(BUILT_IN, &gone.id).unwrap().is_none());
    assert_eq!(core.store.categories(BUILT_IN).unwrap()[0].series, [kept.id.clone()]);
    for table in ["category_series", "visits", "outbox", "library"] {
        assert_eq!(count(&core, &format!("SELECT count(*) FROM {table} WHERE series = '{}'", gone.id)), 0, "{table}");
    }
    let note = core.store.series_options(BUILT_IN, &kept.id).unwrap().note;
    assert!(note.contains("Mine") && note.contains("Theirs"), "{note}");
}

#[test]
fn a_join_that_fails_changes_nothing() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &["one"]);
    let (kept, gone) = (local("1", "The Series"), local("2", "The Series"));
    core.set_tracking(here(), kept.clone(), Some(at("12"))).unwrap();
    core.set_tracking(here(), gone.clone(), Some(Tracking { score: Some(8.0), ..at("3") })).unwrap();
    core.record_reading(here(), gone.clone(), reading("c3", 1_700_000_000), 5).unwrap();
    core.store.db().execute_batch("CREATE TEMP TRIGGER full BEFORE DELETE ON main.library BEGIN SELECT raise(ABORT, 'the disk is full'); END").unwrap();
    assert!(core.join_duplicates(kept.id.clone(), gone.id.clone(), false).is_err());
    assert_eq!(core.library(here()).unwrap().len(), 2);
    assert_eq!(count(&core, "SELECT count(*) FROM members WHERE former"), 0);
    assert_eq!(core.store.entry(BUILT_IN, &kept.id).unwrap().unwrap().tracking, at("12"));
    assert!(core.store.chapter_marks(BUILT_IN, &kept.id).unwrap().0.is_empty());
    core.store.db().execute_batch("DROP TRIGGER full").unwrap();
    core.join_duplicates(kept.id.clone(), gone.id, false).unwrap();
    assert_eq!(core.store.chapter_marks(BUILT_IN, &kept.id).unwrap().0.len(), 1);
}

#[test]
fn downloads_move_with_a_joined_series() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &[]);
    let (kept, gone) = (local("1", "The Series"), local("2", "The Series"));
    core.set_tracking(here(), kept.clone(), Some(at("12"))).unwrap();
    core.set_tracking(here(), gone.clone(), Some(at("3"))).unwrap();
    let folder = |series: &SeriesItem, chapter: &str| {
        let key = Sha256::digest([BUILT_IN, &series.id, chapter].join("\n"));
        core.downloads_dir.join(key[..16].iter().map(|b| format!("{b:02x}")).collect::<String>())
    };
    // Chapter 1 is on both, and the one of chapter 2 replaces a download that hasn't finished.
    for (series, chapter, page) in [(&kept, "1", "kept"), (&gone, "1", "gone"), (&gone, "2", "gone")] {
        let record = download(BUILT_IN, series, chapter);
        core.store.db().execute(
            "INSERT INTO downloads (tracker, series, chapter, download) VALUES (?1, ?2, ?3, ?4)",
            params![BUILT_IN, series.id, record.chapter.id, serde_json::to_string(&record).unwrap()],
        ).unwrap();
        fs::create_dir_all(folder(series, &record.chapter.id)).unwrap();
        fs::write(folder(series, &record.chapter.id).join("0000"), page).unwrap();
    }
    let pending = |series: &SeriesItem, chapter: &str| {
        let record = download(BUILT_IN, series, chapter);
        core.store.add_jobs(JobKind::Download, &[NewJob::new(BUILT_IN, &series.id, &record.chapter.id, &record).unwrap()]).unwrap();
    };
    [(&kept, "2"), (&kept, "4"), (&gone, "4"), (&gone, "5")].into_iter().for_each(|(series, chapter)| pending(series, chapter));

    core.join_duplicates(kept.id.clone(), gone.id.clone(), false).unwrap();
    let page = |chapter: &str| fs::read_to_string(folder(&kept, chapter).join("0000")).unwrap();
    assert_eq!((page("c1"), page("c2")), ("kept".to_owned(), "gone".to_owned()));
    assert_eq!(fs::read_dir(&core.downloads_dir).unwrap().count(), 2, "no folder stays behind");
    let downloads = core.store.downloads(None).unwrap();
    assert!(downloads.iter().all(|d| d.item.id == kept.id));
    let mut jobs: Vec<_> = core.store.jobs(None).unwrap().into_iter().map(|j| (j.series.clone(), j.key.clone(), j.parse_data::<DownloadRecord>().unwrap().item.id)).collect();
    jobs.sort();
    assert_eq!((downloads.len(), jobs), (2, ["c4", "c5"].map(|key| (kept.id.clone(), key.to_owned(), kept.id.clone())).to_vec()));
}

#[test]
fn progress_is_converted_when_the_numbers_differ() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &[]);
    let (kept, gone) = (local("1", "The Series"), local("2", "The Series"));
    core.set_tracking(here(), kept.clone(), Some(at("12"))).unwrap();
    core.set_tracking(here(), gone.clone(), Some(at("105"))).unwrap();
    core.set_chapter_offset(here(), gone.id.clone(), 0, 100).unwrap();
    core.join_duplicates(kept.id.clone(), gone.id, false).unwrap();
    assert_eq!(chapter_on(&core, BUILT_IN, &kept.id).as_deref(), Some("12"), "105 there is only 5 here");
    assert_eq!(core.store.series_options(BUILT_IN, &kept.id).unwrap().chapter_offset, 0);
}

#[test]
fn joining_two_linked_groups_keeps_every_tracker() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &["one", "two", "three", "four"]);
    let titled = |tracker: &str| item(&format!("{tracker}-1"), "The Series");
    for (a, b, chapter) in [("one", "two", "20"), ("three", "four", "5")] {
        core.set_tracking(a.into(), titled(a), Some(at(chapter))).unwrap();
        core.link_tracker_series(a.into(), titled(a), b.into(), titled(b)).unwrap();
    }
    let ids = |a: &str| listed_id(a, &titled(a).id);
    // With the same titles, the library would list all four as one series.
    for (tracker, title) in [("three", "Another Name"), ("four", "Another Name")] {
        core.store.update_item(tracker, item(&titled(tracker).id, title)).unwrap();
    }
    assert_eq!(core.library(here()).unwrap().len(), 2);
    core.join_duplicates(listed_as(&core, &ids("one")), listed_as(&core, &ids("three")), false).unwrap();
    assert_eq!(linked(&core, "one", "one-1"), ["four/four-1", "three/three-1", "two/two-1"]);
    assert!(["one", "two", "three", "four"].iter().all(|t| chapter_on(&core, t, &titled(t).id).as_deref() == Some("20")));
}

#[test]
fn linking_two_groups_keeps_all_links() {
    let core = Fixture::new().open();
    let link = |a: (&str, &str), b: (&str, &str)| core.store.link_series((a.0, &item(a.1, a.1)), (b.0, &item(b.1, b.1))).unwrap();
    link(("a", "a1"), ("b", "b1"));
    link(("c", "c1"), ("d", "d1"));
    link(("a", "a1"), ("c", "c1"));
    assert_eq!(linked(&core, "a", "a1"), ["b/b1", "c/c1", "d/d1"]);
}

#[test]
fn two_series_of_one_tracker_are_not_joined() {
    let fixture = Fixture::new();
    let core = core_with_trackers(&fixture, &["one", "two", "three"]);
    let (a, b) = (item("a", "The Series"), item("b", "The Other"));
    core.set_tracking("one".into(), a.clone(), Some(at("9"))).unwrap();
    core.set_tracking("two".into(), b.clone(), Some(at("3"))).unwrap();
    // The third tracker has both, but neither is in its library.
    core.store.link_series(("one", &a), ("three", &item("x", "X"))).unwrap();
    core.store.link_series(("two", &b), ("three", &item("y", "Y"))).unwrap();
    let error = core.join_duplicates("@one/a".into(), "@two/b".into(), true).unwrap_err();
    assert!(matches!(error, CoreError::Plugin { .. }), "{error:?}");
    assert!(core.local_backups().is_empty(), "nothing was joined");
    assert_eq!((linked(&core, "one", "a"), linked(&core, "two", "b")), (vec!["three/x".to_owned()], vec!["three/y".to_owned()]));

    core.store.update_item("two", SeriesItem { other_titles: vec!["The Series".into()], ..b }).unwrap();
    core.store.update_item("one", SeriesItem { other_titles: vec!["The Other".into()], ..a }).unwrap();
    assert!(core.tidying_suggestions(here()).unwrap().duplicates.is_empty(), "it isn't suggested either");
}

#[test]
fn a_replaced_id_takes_its_data_along_although_both_are_linked() {
    let core = Fixture::new().open();
    let entry = |id: &str| LibraryEntry {
        item: item(id, "The Series"), tracking: at("3"), updated_at: None, read_at: None, added_at: None, previous_tracking: None,
        is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
    };
    for (id, twin) in [("old", "x"), ("new", "y")] {
        core.store.record_reading("one", &item(id, "The Series"), &reading(id, 1_700_000_000), 10).unwrap();
        core.store.link_series(("one", &item(id, "The Series")), ("two", &item(twin, twin))).unwrap();
    }
    core.store.add_bookmark("one", &Bookmark { item: item("old", "The Series"), chapter: "c1".into(), name: "1".into(), added_at: 1 }).unwrap();
    let pages = serde_json::from_value(json!({ "images": 4, "is_by_hand": true, "heights": [], "pages": [], "next": [0, 0] })).unwrap();
    core.store.save_rebuilt_pages("one", "old", "c1", &pages).unwrap();
    core.store.replace_library("one", &[entry("old")]).unwrap();
    core.store.replace_library("one", &[entry("new")]).unwrap();
    let chapters = |tracker: &str, id: &str| core.store.chapter_marks(tracker, id).unwrap().0.into_iter().map(|r| r.chapter).collect::<BTreeSet<_>>();
    let both: BTreeSet<_> = ["new".to_owned(), "old".to_owned()].into();
    assert_eq!((chapters("one", "new"), chapters("one", "old")), (both.clone(), both));
    assert_eq!(core.store.bookmarks(&["one".into()], Some("new")).unwrap().len(), 1);
    assert_eq!(core.store.rebuilt_pages("one", "new", "c1").unwrap().len(), 1);
    assert_eq!(chapters("two", "x"), ["old".to_owned()].into(), "the other tracker's series keeps its own");
    assert_eq!((linked(&core, "one", "new"), linked(&core, "two", "x")), (vec!["two/y".to_owned()], vec![]));
    let own_history = core.store.history(&["one".into()], &Default::default(), 0, 10).unwrap();
    assert_eq!(own_history.iter().filter(|r| r.item.id == "new").count(), 2);
}

/// Numbers that are the same in each run.
struct Random(u64);
impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

type Entries = BTreeMap<(String, String), Tracking>;

fn all_entries(core: &Vendetta, trackers: &[&str]) -> Entries {
    trackers.iter().flat_map(|t| core.store.library(t).unwrap().into_iter().map(|e| ((t.to_string(), e.item.id), e.tracking))).collect()
}
/// Rows about series that don't exist, and more than one active id of a tracker.
fn assert_consistent(core: &Vendetta, when: &str) {
    for table in ["marks", "readings", "bookmarks", "links", "series_options", "covers", "choices", "comment_series", "favorite_pages", "page_marks", "rebuilt_pages"] {
        assert_eq!(count(core, &format!("SELECT count(*) FROM {table} WHERE series NOT IN (SELECT series FROM members)")), 0, "{table} {when}");
    }
    assert_eq!(count(core, "SELECT count(*) FROM settings WHERE scope LIKE 'series:%' AND substr(scope, 8) NOT IN (SELECT series FROM members)"), 0, "settings {when}");
    for table in ["category_series", "visits", "counting"] {
        let former = format!("SELECT count(*) FROM {table} t JOIN members m ON m.tracker = t.tracker AND m.id = t.series WHERE m.former");
        assert_eq!(count(core, &former), 0, "{table} {when}");
    }
    assert_eq!(count(core, "SELECT count(*) FROM library l JOIN members m ON m.tracker = l.tracker AND m.id = l.series WHERE m.former"), 0, "library {when}");
    assert_eq!(count(core, &format!("SELECT count(*) FROM outbox WHERE tracker = '{BUILT_IN}'")), 0, "outbox {when}");
    assert!(core.store.pending_edits("one").unwrap().iter().all(|e| e.base.as_ref().zip(e.desired.as_ref()).is_none_or(|(base, desired)| !base.is_ahead_of(desired))), "sent {when}");
}

#[test]
fn random_joins_and_links_lose_nothing() {
    const TRACKERS: [&str; 4] = ["one", "two", "three", BUILT_IN];
    let mut join_count = 0;
    for seed in 1..=60 {
        let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let fixture = Fixture::new();
        let core = core_with_trackers(&fixture, &TRACKERS[..3]);
        core.add_category(here(), "Best".into()).unwrap();
        let is_former = |tracker: &str, id: &str| core.store.db().prepare("SELECT 1 FROM members WHERE tracker = ?1 AND id = ?2 AND former").unwrap().exists([tracker, id]).unwrap();
        let mut history: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for step in 0..40 {
            let tracker = TRACKERS[random.below(4)];
            let title = format!("Title {}", random.below(5));
            let id = random.below(4).to_string();
            let series = if tracker == BUILT_IN { local(&id, &title) } else { item(&id, &title) };
            let before = all_entries(&core, &TRACKERS);
            let links_before: Vec<_> = before.keys().map(|(tracker, id)| (tracker.clone(), id.clone(), linked(&core, tracker, id))).collect();
            let action = random.below(6);
            let when = format!("with seed {seed} in step {step}, action {action}");
            let mut joined = None;
            match action {
                0 | 1 => {
                    let number = 1 + random.below(60);
                    let chapter = [number.to_string(), format!("{number}-{}", number + 3), format!("{number}.5")][random.below(3)].clone();
                    let volume = (random.below(3) == 0).then(|| (1 + random.below(9)).to_string());
                    // Only new entries, because lowering an existing one is allowed by hand.
                    if !before.contains_key(&(tracker.to_owned(), series.id.clone())) && !is_former(tracker, &series.id) {
                        core.store.save_edit(tracker, series.clone(), Some(Tracking { volume, ..at(&chapter) })).unwrap();
                    }
                }
                2 => {
                    let chapter = format!("c{}", random.below(9));
                    core.record_reading(tracker.into(), series.clone(), reading(&chapter, 1_700_000_000 + step), 5).unwrap();
                    history.entry((tracker.into(), series.id.clone())).or_default().insert(chapter);
                    if !is_former(tracker, &series.id) {
                        core.store.save_last_seen_chapter(tracker, &series.id, KnownChapter::Number(3.0)).unwrap();
                    }
                }
                3 => {
                    let other = TRACKERS[random.below(4)];
                    let twin = if other == BUILT_IN { local(&id, &title) } else { item(&id, &title) };
                    if other != tracker && !is_former(tracker, &series.id) && !is_former(other, &twin.id) {
                        core.link_tracker_series(tracker.into(), series, other.into(), twin).unwrap();
                    }
                }
                _ => {
                    let library = core.library(here()).unwrap();
                    if library.len() > 1 {
                        let first = random.below(library.len());
                        let second = (first + 1 + random.below(library.len() - 1)) % library.len();
                        let ids = [first, second].map(|i| library[i].item.id.clone());
                        if let Some(id) = ids.iter().find(|id| !id.starts_with('@')) {
                            core.set_category_membership(here(), "Best".into(), vec![id.clone()], true).unwrap();
                        }
                        joined = Some(core.join_duplicates(ids[0].clone(), ids[1].clone(), false).is_ok());
                    }
                }
            }
            assert_consistent(&core, &when);
            let after = all_entries(&core, &TRACKERS);
            for ((tracker, id), old) in &before {
                // The id of a series on this device that was joined belongs to the one that stayed.
                let number = core.store.series_number(tracker, id).unwrap();
                let new = after.get(&(tracker.clone(), id.clone())).or_else(|| {
                    after.iter().find(|((t, other), _)| t == tracker && number.is_some() && core.store.series_number(t, other).unwrap() == number).map(|(_, tracking)| tracking)
                });
                let new = new.unwrap_or_else(|| panic!("{tracker}/{id} is gone {when}"));
                let is_kept = |half: fn(&Tracking) -> &Option<String>| parse_number(half(new).as_deref()) >= parse_number(half(old).as_deref());
                assert!(is_kept(|t| &t.chapter) && is_kept(|t| &t.volume), "{tracker}/{id}: {old:?} became {new:?} {when}");
            }
            if joined == Some(false) {
                assert_eq!(before, after, "a join that isn't possible changes nothing {when}");
            }
            join_count += usize::from(joined == Some(true));
            if joined.is_some() {
                for (tracker, id, links) in links_before.iter().filter(|(tracker, _, _)| tracker != BUILT_IN) {
                    let now = linked(&core, tracker, id);
                    assert!(links.iter().filter(|l| !l.starts_with(BUILT_IN)).all(|l| now.contains(l)), "{tracker}/{id} lost a link: {links:?} became {now:?} {when}");
                }
            }
            for ((tracker, id), chapters) in &history {
                let now: BTreeSet<_> = core.store.chapter_marks(tracker, id).unwrap().0.into_iter().map(|r| r.chapter).collect();
                assert!(chapters.is_subset(&now), "{tracker}/{id} lost history {when}");
            }
        }
    }
    assert!(join_count > 100, "only {join_count} joins were possible");
}

#[test]
fn a_series_on_two_trackers_moves_to_another_source_once() {
    let core = core_with_trackers(&Fixture::new(), &["one", "two"]);
    let link = |source: &str| crate::SourceLink { backend: SourceBackend::Device, source: source.into(), source_name: source.into(), manga: "m".into(), title: "A".into(), cover: None, detail: None };
    for (tracker, id, chapter) in [("one", "1", "5"), ("two", "2", "223")] {
        core.store.save_edit(tracker, item(id, "A"), Some(at(chapter))).unwrap();
        core.link_source(tracker.into(), id.into(), link("old")).unwrap();
    }
    let listed = core.library(here()).unwrap().remove(0);
    assert_eq!(listed.other_ids.len(), 1, "both are one series here");
    let used = core.sources_in_use(here(), vec![]).unwrap();
    assert_eq!((used.len(), used[0].series_count), (1, 1));
    let on_old = |among: Vec<String>| core.series_on_source(here(), SourceBackend::Device, "old".into(), among).unwrap();
    for among in [vec![], vec![listed.item.id.clone()]] {
        assert_eq!(on_old(among).into_iter().map(|s| (s.series, s.chapter)).collect::<Vec<_>>(), [(listed.item.id.clone(), Some("223".to_owned()))]);
    }

    let moves = vec![crate::sources::migration::SeriesMigration { series: listed.item.id, link: link("new") }];
    core.migrate_series(here(), SourceBackend::Device, "old".into(), moves, false).unwrap();
    assert_eq!(on_old(vec![]), [], "neither of them is left behind");
    for (tracker, id) in [("one", "1"), ("two", "2")] {
        assert_eq!(core.source_links(tracker.into(), id.into()).unwrap(), [link("new")]);
    }
}
