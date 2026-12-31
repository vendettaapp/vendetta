//! Times of everyday calls with a huge library. The numbers are for comparing two versions of the core on the same computer.

use std::time::Instant;

use futures::executor::block_on;

use crate::all_sources::BUILT_IN;
use crate::library::history::HistoryFilter;
use crate::library::statistics::StatisticsPeriod;
use crate::reader::chapter_transitions::ChapterTransition;
use crate::reader::open_chapters::{OpenChapter, ReaderPart, ReaderTransition, ReturnPosition};
use crate::reader::session::{PageLocation, ReadingPosition, ReadingSession, SessionChapter};
use crate::series::chapter_actions::ChapterPicks;
use crate::series::chapter_list::ChapterListItem;
use crate::sources::extensions::ExtensionRuntime;
use crate::store::{ChapterListKey, now};
use super::*;

/// Series on the first tracker, of which some are also on the others, and series that only the library on the device has.
const ON_FIRST: usize = 9_000;
const ON_SECOND: usize = 4_000;
const ON_THIRD: usize = 2_000;
const ON_DEVICE: usize = 1_000;
const SERIES: usize = ON_FIRST + ON_DEVICE;
const READ_CHAPTERS: usize = 300_000;
const LINKED_TO_SOURCE: usize = 5_000;
const CACHED_CHAPTERS_PER_SERIES: usize = 40;
const CATEGORIES: usize = 40;
const DOWNLOADS: usize = 2_000;
const TRACKERS: [(&str, usize); 3] = [("one", ON_FIRST), ("two", ON_SECOND), ("three", ON_THIRD)];
const DAY: i64 = 86_400;

/// The library of a tracker, in pages of 500 series.
const HUGE_LIBRARY: &str = r#"
const genres = ["Action", "Adventure", "Comedy", "Drama", "Fantasy", "Historical", "Horror", "Mystery", "Romance", "Slice of Life", "Sports", "Thriller"];
const words = ["Paper", "Boat", "Lantern", "Winter", "Garden", "Letter", "Ember", "Harbor", "Silent", "Crown", "River", "Clock", "Tower", "Fox", "Glass", "Thread"];
const title = (i) => `The ${words[i % 16]} ${words[(i >> 4) % 16]} of the ${words[(i >> 8) % 16]} ${words[(i * 7) % 16]} ${i}`;
const date = (i) => new Date(Date.UTC(2020, 0, 1) + (i * 7919 % 2100) * 86400000 + i * 1000).toISOString().replace(".000", "");
const entry = (i) => ({
  item: {
    id: `s${i}`, title: title(i), originalTitle: `紙の舟 ${i}`, otherTitles: [`紙の舟 ${i}`, `Kami no Fune ${i}`, `Le bateau de papier numéro ${i}`, `Another Name for ${i}`],
    authors: [`Author ${i % 3000}`], cover: `https://covers.example/large/${i}.jpg`, genres: [0, 1, 2, 3, 4].map((g) => genres[(i + g * 5) % 12]),
    chapter: `${20 + i % 180}`, updatedAt: date(i), kind: "Manga", status: i % 3 ? "ongoing" : "completed", score: `${5 + i % 5}.${i % 10}`,
    facets: { Type: ["Manga", "Manhwa", "Manhua"][i % 3], Publication: i % 3 ? "Ongoing" : "Completed", Demographic: ["Shounen", "Seinen", "Josei"][i % 3] }, mature: i % 50 === 0,
  },
  tracking: { status: ["reading", "reading", "completed", "onHold", "dropped", "planned"][i % 6], chapter: `${i % 6 === 5 ? 0 : 20 + i % 180 - i % 7}`, score: i % 4 ? 1 + i % 10 : null },
  updatedAt: date(i * 3), readAt: date(i * 5), addedAt: date(i * 11),
});
export default {
  page: (ref) => ({ title: ref.id, sections: [] }),
  library: {
    async list(cursor) {
      const from = Number(cursor ?? 0), to = Math.min(from + 500, SERIES);
      const entries = [];
      for (let i = from; i < to; i++) entries.push(entry(i));
      return { entries, cursor: to < SERIES ? `${to}` : null };
    },
    get: async (id) => entry(Number(id.slice(1))).tracking,
    save: async () => null,
  },
};
"#;

/// Publishes the three trackers.
fn publish_trackers(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let plugins: Vec<_> = TRACKERS.iter().map(|(id, count)| {
        let manifest = json!({
            "id": id, "name": id, "seriesAddresses": [format!("https://{id}.example/series/{{id}}")],
            "tracking": { "statuses": ["reading", "completed", "onHold", "dropped", "planned"], "score": { "min": 0, "max": 10, "step": 1 } },
        });
        let data = package_with("1.0.0", &format!("const SERIES = {count};\n{HUGE_LIBRARY}"), manifest);
        fs::write(dir.join(format!("{id}.vtracker")), &data).unwrap();
        json!({ "id": id, "name": id, "versions": [{ "version": "1.0.0", "minAppVersion": "0.1.0", "url": format!("{id}.vtracker"), "sha256": install::sha256(&data) }] })
    }).collect();
    fs::write(dir.join("index.json"), json!({ "formatVersion": 1, "name": "R", "plugins": plugins }).to_string()).unwrap();
}

fn source_link(i: usize) -> SourceLink {
    let source = i % 8;
    SourceLink {
        backend: SourceBackend::Device, source: source.to_string(), source_name: format!("Some Scans {source}"), manga: format!("/manga/{i}"), title: format!("Paper Boat {i}"),
        cover: Some(format!("https://site.example/{i}.jpg")), detail: Some(json!({ "url": format!("/manga/{i}"), "title": format!("Paper Boat {i}") }).to_string()),
    }
}

/// The tracker and id of a series.
fn series_key(i: usize) -> (&'static str, String) {
    if i < ON_FIRST { ("one", format!("s{i}")) } else { (BUILT_IN, crate::all_sources::series_id(SourceBackend::Device, "1", &format!("/manga/{i}"))) }
}

/// Fills an empty app with a library as somebody has it after many years. Nothing in it is random, so that all runs are the same.
fn fill(core: &Vendetta) {
    for (id, _) in TRACKERS {
        block_on(core.install_tracker(id.into(), None)).unwrap();
        core.store.save_account(id, &Account { id: "1".into(), name: "Me".into(), avatar: None }).unwrap();
        block_on(core.sync_tracker(id, true, true)).unwrap();
    }
    let on_device = |i: usize| -> LibraryEntry {
        let item = json!({ "id": series_key(i).1, "title": format!("Lighthouse {i}"), "chapter": "50", "updatedAt": "2026-01-01T00:00:00Z", "genres": ["Drama"] });
        serde_json::from_value(json!({ "item": item, "tracking": { "status": "reading", "chapter": "40" }, "updatedAt": "2026-01-01T00:00:00Z" })).unwrap()
    };
    core.store.replace_library(BUILT_IN, &(ON_FIRST..SERIES).map(on_device).collect::<Vec<_>>()).unwrap();

    let mut db = core.store.db();
    let tx = db.transaction().unwrap();
    let run = |sql: &str, values: &[&dyn rusqlite::ToSql]| { tx.prepare_cached(sql).unwrap().execute(values).unwrap(); };
    let time = now();
    let start_of_history = time - 5 * 365 * DAY;
    // The numbers of series are spread over the whole range, like the random ones of the app.
    let number = |i: usize| (i as i64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D) & i64::MAX;
    for i in 0..SERIES {
        let (owner, id) = series_key(i);
        for tracker in std::iter::once(owner).chain((i < ON_SECOND).then_some("two")).chain((i < ON_THIRD).then_some("three")) {
            run("INSERT INTO members SELECT ?1, ?2, ?3, json_extract(entry, '$.item'), 0 FROM library WHERE tracker = ?1 AND series = ?2", &[&tracker, &id, &number(i)]);
        }
        if !(LINKED_TO_SOURCE..ON_FIRST).contains(&i) {
            let link = source_link(i);
            run("INSERT INTO links VALUES (?1, ?2, ?3, ?4, 1)", &[&number(i), &link.source, &link.manga, &serde_json::to_string(&link).unwrap()]);
        }
        run("INSERT OR IGNORE INTO category_series VALUES (?1, ?2, ?3)", &[&owner, &format!("Category {}", i % CATEGORIES), &id]);
        if i % 10 == 0 {
            run("INSERT OR IGNORE INTO category_series VALUES (?1, ?2, ?3)", &[&owner, &format!("Category {}", i / 10 % CATEGORIES), &id]);
        }
        if i % 20 == 0 {
            run("INSERT INTO series_options VALUES (?1, ?2)", &[&number(i), &json!({ "note": format!("Recommended by a friend, number {i}") }).to_string()]);
        }
    }
    for i in 0..CATEGORIES {
        for tracker in ["one", BUILT_IN] {
            run("INSERT INTO categories VALUES (?1, ?2, ?3, '\"shown\"', '{}')", &[&tracker, &format!("Category {i}"), &(i as i64)]);
        }
    }
    let step = 5 * 365 * DAY / READ_CHAPTERS as i64;
    for i in 0..READ_CHAPTERS {
        // Later chapters are read later, and a few series at a time.
        let (series, chapter) = (i / 3000 * 100 % SERIES + i % 100, i % 3000 / 100 + 1 + i / READ_CHAPTERS);
        let (chapter, name, at) = (format!("c{chapter}"), format!("Chapter {chapter}"), start_of_history + i as i64 * step);
        run("INSERT INTO marks VALUES (?1, ?2, ?3, 19, 0, 20, 1, 0, ?4) ON CONFLICT DO UPDATE SET read_at = ?4", &[&number(series), &chapter, &name, &at]);
        run("INSERT INTO readings VALUES (?1, ?2, ?3, ?4, ?5, 19, 0, 20, 1, 0, 1, 240, ?6, ?7)", &[&number(i + 1_000_000), &number(series), &series_key(series).0, &chapter, &name, &(at - 240), &at]);
    }
    let place = ChapterListKey::from(&source_link(0)).place;
    for i in 0..LINKED_TO_SOURCE {
        let link = source_link(i);
        run("INSERT INTO release_lists (id, place, source, manga, checked_at) VALUES (?1, ?2, ?3, ?4, ?5)", &[&(i as i64 + 1_000_000), &place, &link.source, &link.manga, &time]);
        for n in 1..=CACHED_CHAPTERS_PER_SERIES {
            let released_at = time - (CACHED_CHAPTERS_PER_SERIES - n) as i64 * 7 * DAY - i as i64 % 7 * DAY;
            let chapter = json!({ "id": format!("/chapter/{i}/{n}"), "name": format!("Chapter {n}"), "number": n.to_string(), "volume": null, "group": "Some Scans", "released_at": released_at, "detail": "{\"url\":\"x\"}" });
            run("INSERT INTO releases VALUES (?1, ?2, ?3, 0, ?4, ?5)", &[&(i as i64 + 1_000_000), &format!("/chapter/{i}/{n}"), &((CACHED_CHAPTERS_PER_SERIES - n) as i64), &released_at, &chapter.to_string()]);
        }
    }
    tx.commit().unwrap();
}

/// Every source has the same 40 chapters of every series.
struct SameChapters;
#[async_trait::async_trait]
impl ExtensionRuntime for SameChapters {
    async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
        let request: serde_json::Value = serde_json::from_str(&request).unwrap();
        let manga = request["manga"]["url"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
        let chapter = |n: usize| json!({ "url": format!("/chapter/{manga}/{n}"), "name": format!("Chapter {n}"), "known": n, "group": "Some Scans", "date": 1_700_000_000_000_i64 + n as i64 * 1000 * DAY });
        Ok(serde_json::Value::from((1..=CACHED_CHAPTERS_PER_SERIES).rev().map(chapter).collect::<Vec<_>>()).to_string().into_bytes())
    }
}

/// Like `Fixture::open`, with sources.
fn open(fixture: &Fixture) -> Arc<Vendetta> {
    let config = Config { data_dir: fixture.data(), bundled_repository: Some(fixture.repository().to_string_lossy().into()), locale: "en".into(), demo: false };
    Vendetta::new(fixture.server.clone(), config, Some(Arc::new(SameChapters))).unwrap()
}

/// The core as the apps have it, with a huge library.
fn huge_library() -> (Fixture, Arc<Vendetta>) {
    let fixture = Fixture::new();
    publish_trackers(&fixture.repository());
    let core = fixture.open();
    fill(&core);
    (fixture, core)
}

/// `cargo test --release -p vendetta-core --lib speed -- --ignored --nocapture`
#[test]
#[ignore = "prints times and takes minutes"]
fn times_with_a_huge_library() {
    let start = Instant::now();
    let (fixture, mut core) = huge_library();
    println!("filled in {:.1} s", start.elapsed().as_secs_f64());
    // The median of several runs. The first is printed too, as it can include filling a cache.
    let measure = |what: &str, times: usize, work: &mut dyn FnMut()| {
        let mut durations: Vec<_> = (0..times).map(|_| { let start = Instant::now(); work(); start.elapsed().as_secs_f64() * 1000.0 }).collect();
        let first = durations[0];
        durations.sort_by(f64::total_cmp);
        println!("{what:<48}{:>9.1} ms{first:>9.1} ms first", durations[times / 2]);
    };
    measure("open the core", 3, &mut || core = open(&fixture));
    let (one, all) = (|| "one".to_owned(), || BUILT_IN.to_owned());
    let key = |i: usize| { let (tracker, id) = series_key(i); (tracker.to_owned(), id) };
    let item = |i: usize| core.store.entry(&key(i).0, &key(i).1).unwrap().unwrap().item;
    let view = |tracker: String, shelf, text: &str, filter| core.library_view(tracker, shelf, text.into(), filter, 0, 0).unwrap();
    let whole = |tracker: String| view(tracker, LibraryShelf::All, "", HashMap::new());

    let mut n = 0;
    measure("after the start: library of one", 1, &mut || assert_eq!(whole(one()).series_ids.len(), ON_FIRST));
    measure("library of one", 5, &mut || assert_eq!(whole(one()).series_ids.len(), ON_FIRST));
    measure("library of all trackers", 5, &mut || assert_eq!(whole(all()).series_ids.len(), SERIES));
    measure("trackers()", 5, &mut || drop(core.trackers().unwrap()));
    for sort in library_sorts() {
        core.set_library_order(one(), LibraryShelf::All, ShelfOrder { sort, ..Default::default() }).unwrap();
        measure(&format!("library of one, sorted by {sort:?}"), 5, &mut || drop(whole(one())));
    }
    core.set_library_order(one(), LibraryShelf::All, ShelfOrder::default()).unwrap();
    let options = || core.app_options().unwrap();
    for library_grouping in [LibraryGrouping::Status, LibraryGrouping::Category, LibraryGrouping::Type, LibraryGrouping::Source] {
        core.set_app_options(AppOptions { library_grouping, ..options() }).unwrap();
        measure(&format!("library of one, by {library_grouping:?}"), 5, &mut || drop(whole(one())));
    }
    core.set_app_options(AppOptions { library_grouping: LibraryGrouping::Off, library_priority: LibraryPriority::NewChapters, ..options() }).unwrap();
    measure("library of one, new chapters first", 5, &mut || drop(whole(one())));
    core.set_app_options(AppOptions { library_priority: LibraryPriority::Off, ..options() }).unwrap();
    let include = |id: &str, option: &str| HashMap::from([(id.to_owned(), FilterValue::MultiSelect { include: vec![option.to_owned()], exclude: vec![] })]);
    for (id, option) in [("genre", "Drama"), ("category", "Category 7"), ("more", "source"), ("progress", "new")] {
        measure(&format!("library of one, filtered by {id}"), 5, &mut || assert!(!view(one(), LibraryShelf::All, "", include(id, option)).series_ids.is_empty()));
    }
    let long_ago = HashMap::from([("read".to_owned(), FilterValue::Select { value: "over 90".into() })]);
    measure("library of one, filtered by last reading", 5, &mut || assert!(!view(one(), LibraryShelf::All, "", long_ago.clone()).series_ids.is_empty()));
    measure("shelf of a category", 5, &mut || assert!(!view(one(), LibraryShelf::Category { name: "Category 7".into() }, "", HashMap::new()).series_ids.is_empty()));
    measure("search: a common word", 5, &mut || assert!(view(one(), LibraryShelf::All, "lantern", HashMap::new()).series_ids.len() > 500));
    measure("search: one series", 5, &mut || assert!(!view(one(), LibraryShelf::All, "winter 8123", HashMap::new()).series_ids.is_empty()));
    measure("search: with a typo", 5, &mut || assert!(!view(one(), LibraryShelf::All, "lantren wintre", HashMap::new()).series_ids.is_empty()));
    measure("search: nothing found", 5, &mut || assert!(view(one(), LibraryShelf::All, "xylophone quartet", HashMap::new()).series_ids.is_empty()));
    measure("search: an author", 5, &mut || assert!(!view(one(), LibraryShelf::All, "author 2123", HashMap::new()).series_ids.is_empty()));
    measure("search: all trackers", 5, &mut || assert!(!view(all(), LibraryShelf::All, "lantern", HashMap::new()).series_ids.is_empty()));
    let mut edits = 0;
    measure("library after an edit, in the order before", 5, &mut || { edits += 1; drop(core.library_view(one(), LibraryShelf::All, String::new(), HashMap::new(), 0, edits)) });
    measure("library() for the apps", 5, &mut || drop(core.library(one()).unwrap()));
    measure("library() of all for the apps", 5, &mut || drop(core.library(all()).unwrap()));

    for kind in [LibraryRailKind::NewChapters, LibraryRailKind::History, LibraryRailKind::Inactive] {
        measure(&format!("Home: library rail {kind:?}"), 5, &mut || drop(core.library_rail(one(), kind).unwrap()));
        measure(&format!("Home: library rail {kind:?}, all"), 5, &mut || drop(core.library_rail(all(), kind).unwrap()));
    }
    measure("widget", 5, &mut || drop(core.widget(all(), WidgetKind::Reading).unwrap()));
    measure("app shortcuts", 5, &mut || drop(core.app_shortcuts(all()).unwrap()));
    core.set_app_options(AppOptions { shows_badge: true, ..options() }).unwrap();
    measure("badge", 5, &mut || { core.unread_series_count(all()).unwrap(); });
    measure("suggestion of a series", 5, &mut || drop(core.suggest_series(one(), vec![], vec![], 0.5).unwrap()));
    measure("Updates", 5, &mut || assert!(!core.new_releases(one(), None, 0).unwrap().is_empty()));
    measure("Updates of all trackers", 5, &mut || assert!(!core.new_releases(all(), None, 0).unwrap().is_empty()));
    measure("expected releases", 5, &mut || drop(core.expected_releases(one(), None, 0).unwrap()));
    let in_category = || Some("Category 7".to_owned());
    measure("Updates of a category", 5, &mut || assert!(!core.new_releases(one(), in_category(), 0).unwrap().is_empty()));
    measure("expected releases of a category", 5, &mut || drop(core.expected_releases(one(), in_category(), 0).unwrap()));
    measure("categories for Updates", 5, &mut || assert_eq!(core.release_categories(one()).unwrap().len(), CATEGORIES));

    let history = |tracker: String, title: &str, filter, skip| core.history(tracker, title.into(), filter, skip, 100).unwrap().len();
    core.set_app_options(AppOptions { groups_history: false, ..options() }).unwrap();
    measure("history", 5, &mut || assert_eq!(history(one(), "", HistoryFilter::All, 0), 100));
    measure("history of all trackers", 5, &mut || assert_eq!(history(all(), "", HistoryFilter::All, 0), 100));
    measure("history, a page far down", 5, &mut || assert_eq!(history(one(), "", HistoryFilter::All, 50_000), 100));
    measure("history, unfinished", 3, &mut || { history(one(), "", HistoryFilter::Unfinished, 0); });
    measure("history, not in the library", 3, &mut || { history(one(), "", HistoryFilter::NotInLibrary, 0); });
    measure("history, searched", 3, &mut || { history(one(), "lantern", HistoryFilter::All, 0); });
    measure("history, search without a result", 3, &mut || assert_eq!(history(one(), "xylophone", HistoryFilter::All, 0), 0));
    core.set_app_options(AppOptions { groups_history: true, ..options() }).unwrap();
    measure("history, each series once", 3, &mut || assert_eq!(history(one(), "", HistoryFilter::All, 0), 100));
    measure("reading totals", 3, &mut || { core.reading_totals(all()).unwrap(); });

    for period in [StatisticsPeriod::Week, StatisticsPeriod::Year, StatisticsPeriod::All] {
        measure(&format!("statistics, {period:?}"), 3, &mut || drop(core.reading_statistics(one(), period, 0, vec![]).unwrap()));
    }
    measure("statistics of all trackers, All", 3, &mut || drop(core.reading_statistics(all(), StatisticsPeriod::All, 0, vec![]).unwrap()));
    measure("year in review", 3, &mut || drop(core.year_in_review(one(), None, vec![]).unwrap()));
    measure("reading month", 3, &mut || drop(core.reading_month(one(), 0, 0, vec![]).unwrap()));

    let chapter = |n: usize| ChapterProgress { chapter: format!("c{n}"), name: format!("Chapter {n}"), page: 0, page_offset: 0.0, page_count: 0, is_finished: true, read_at: 0 };
    measure("mark 100 chapters read", 5, &mut || { n += 1; drop(core.mark_chapters_read(one(), item(n), (0..100).map(|c| NamedChapter { id: format!("c{}", 1000 * n + c), name: format!("Chapter {c}") }).collect()).unwrap()) });
    measure("mark 500 chapters read", 5, &mut || { n += 1; drop(core.mark_chapters_read(one(), item(n), (0..500).map(|c| NamedChapter { id: format!("c{}", 1000 * n + c), name: format!("Chapter {c}") }).collect()).unwrap()) });
    measure("save a page", 5, &mut || core.record_reading(one(), item(5), ChapterProgress { page_count: 9, is_finished: false, ..chapter(3) }, 5).unwrap());
    let tracked = |i: usize, n: usize| (item(i), Some(Tracking { chapter: Some(n.to_string()), ..Default::default() }));
    measure("change the tracking of a series", 5, &mut || { n += 1; let (item, tracking) = tracked(8000, n); core.set_tracking(one(), item, tracking).unwrap() });
    measure("library after such a change", 5, &mut || { n += 1; let (item, tracking) = tracked(8000, n); core.set_tracking(one(), item, tracking).unwrap(); drop(whole(one())) });
    measure("library of all after such a change", 5, &mut || { n += 1; let (item, tracking) = tracked(8000, n); core.set_tracking(one(), item, tracking).unwrap(); drop(whole(all())) });
    let changes = |n: usize| (0..500).map(|i| { let (item, tracking) = tracked(8000 + i, n); TrackingChange { item, tracking } }).collect::<Vec<_>>();
    measure("change 500 series, and undo", 2, &mut || { n += 1; let undo = core.change_tracking(one(), changes(n)).unwrap().unwrap(); core.undo(undo).unwrap() });
    measure("recent changes", 3, &mut || drop(core.recent_changes().unwrap()));
    measure("series page: other trackers", 5, &mut || drop(core.other_trackers(one(), "s5".into()).unwrap()));
    measure("series page: details of the tracking", 5, &mut || drop(core.tracking_details(one(), "s5".into()).unwrap()));

    core.store.db().execute("DELETE FROM outbox", []).unwrap();
    measure("sync one tracker, nothing new", 3, &mut || drop(block_on(core.sync_tracker("one", true, true)).unwrap()));
    // The sources answer with the chapters that are cached.
    let extension = json!({ "package": "a", "name": "A", "version": "1", "code": 1, "language": "en", "icon": null, "mature": false, "file": "a.jar", "class": "A",
        "sources": (0..8).map(|i| json!({ "id": i.to_string(), "name": format!("Some Scans {i}"), "language": "en", "settings": false })).collect::<Vec<_>>() });
    core.store.db().execute("INSERT INTO extensions VALUES ('a', ?1)", [extension.to_string()]).unwrap();
    measure("check in the background, nothing new", 3, &mut || {
        core.store.db().execute_batch("UPDATE release_lists SET checked_at = 0; UPDATE source_chapters SET checked_at = 0").unwrap();
        for tracker in ["one", "two", "three", BUILT_IN] {
            let news = block_on(core.fetch_new_chapters(tracker.into(), vec![])).unwrap();
            core.mark_new_chapters_notified(tracker.into()).unwrap();
            assert!(news.chapters.is_empty() || tracker == BUILT_IN);
        }
    });
    measure("chapters for the next series", 5, &mut || drop(core.suggest_next_series(one(), "s5".into()).unwrap()));
    measure("differences between trackers", 3, &mut || drop(core.tracker_differences(None).unwrap()));
    measure("series that aren't linked", 3, &mut || drop(core.unlinked_series(one(), "two".into()).unwrap()));
    measure("suggestions for tidying", 3, &mut || drop(core.tidying_suggestions(all()).unwrap()));
    measure("recognize a link", 5, &mut || assert!(matches!(core.resolve_link("https://two.example/series/s5".into(), None).unwrap(), DeepLink::Series { .. })));
    measure("open a link to read", 5, &mut || drop(core.resolve_link("vendetta://read?tracker=one&id=s5".into(), None).unwrap()));

    let new_chapter = |n: usize| Chapter { id: format!("c{n}"), number: Some(n.to_string()), name: format!("Chapter {n}"), ..Default::default() };
    measure("queue 40 downloads of a series", 5, &mut || { n += 1; core.download_chapters(one(), item(n), (1000..1040).map(new_chapter).collect()).unwrap() });
    core.cancel_downloads().unwrap();
    for i in 0..DOWNLOADS / 20 {
        core.download_chapters(one(), item(i), (1000..1020).map(new_chapter).collect()).unwrap();
    }
    core.store.db().execute_batch(&format!("INSERT INTO downloads (tracker, series, chapter, download) SELECT tracker, 's' || (substr(series, 2) + 1000), key, json_set(data, '$.item.id', 's' || (substr(series, 2) + 1000), '$.size', 1000000, '$.pages', 20) FROM jobs WHERE kind = 'download' LIMIT {DOWNLOADS}")).unwrap();
    measure("list of 2,000 downloads and 2,000 in the queue", 3, &mut || assert_eq!(core.downloads().unwrap().len(), 2 * DOWNLOADS));
    measure("downloads of one series", 5, &mut || drop(core.download_states(one(), "s5".into()).unwrap()));
    measure("downloads that were read", 3, &mut || assert!(core.finished_downloads().is_ok()));
    measure("downloads outside the library", 3, &mut || assert!(core.downloads_not_in_library().is_ok()));
    measure("move a download to the front", 5, &mut || core.prioritize_download(one(), "s5".into(), "c1010".into()).unwrap());
    measure("look for chapters to download by itself", 3, &mut || core.queue_auto_downloads(one()).unwrap());

    let mut backup = vec![];
    measure("backup", 3, &mut || backup = core.create_backup().unwrap());
    measure("export for Mihon", 3, &mut || drop(core.export_for_mihon(one()).unwrap()));
    measure("describe the backup", 3, &mut || drop(core.describe_backup(backup.clone()).unwrap()));
    let other = Fixture::new();
    publish_trackers(&other.repository());
    let restored = other.open();
    measure("restore the backup", 1, &mut || drop(block_on(restored.restore_backup(backup.clone(), None)).unwrap()));
    assert_eq!(restored.library(one()).unwrap().len(), ON_FIRST);
    let size = fs::metadata(Path::new(&fixture.data()).join("vendetta.db")).unwrap().len();
    println!("backup {:.1} MB, database {:.1} MB", backup.len() as f64 / 1e6, size as f64 / 1e6);
}

/// A value on its way between an app and the core, without the part that the app has in it.
fn crossed<T: uniffi::Lower<crate::UniFfiTag> + uniffi::Lift<crate::UniFfiTag>>(value: T) -> T {
    let bytes = <T as uniffi::Lower<crate::UniFfiTag>>::lower_into_rust_buffer(value);
    <T as uniffi::Lift<crate::UniFfiTag>>::try_lift_from_rust_buffer(bytes).unwrap()
}

/// Calls that happen while the user scrolls, turns pages or picks chapters, so that they have to fit into a frame of 8 ms together with everything else.
/// `cargo test --release -p vendetta-core --lib speed::times_between_two_frames -- --ignored --nocapture`
#[test]
#[ignore = "prints times"]
fn times_between_two_frames() {
    let measure = |what: &str, work: &mut dyn FnMut()| {
        let mut durations: Vec<_> = (0..200).map(|_| { let start = Instant::now(); work(); start.elapsed().as_secs_f64() * 1e6 }).collect();
        durations.sort_by(f64::total_cmp);
        println!("{what:<64}{:>9.1} µs{:>9.1} µs at worst", durations[100], durations[199]);
    };
    let chapter = |n: usize| Chapter { id: format!("c{n}"), number: Some(n.to_string()), name: format!("Chapter {n}"), ..Default::default() };
    let pages = |n: usize| SessionChapter { id: format!("c{n}"), visible_pages: (0..60).collect(), page_count: 60, was_entered_from_end: false, rebuilder: None };
    let read = |n: usize| ChapterProgress { chapter: format!("c{n}"), name: format!("Chapter {n}"), page: 59, page_offset: 1.0, page_count: 60, is_finished: true, read_at: 1 };
    for open_count in [3, 300] {
        let session = ReadingSession::new((1..=1000).rev().map(chapter).collect(), (1..=300).map(read).collect(), vec![], vec![], None, false);
        session.start(pages(1), None, 0.0);
        (2..=open_count).for_each(|n| { session.add_chapter(pages(n)); });
        session.stop_skimming();
        let open = || (1..=open_count).map(|n| OpenChapter { id: format!("c{n}"), is_ready: true }).collect::<Vec<_>>();
        let location = |page: usize| PageLocation { chapter: format!("c{}", open_count - 1), page: page as u32 % 60 };
        let (mut page, options) = (0, ReaderOptions::default());
        measure(&format!("{open_count} chapters open: another page"), &mut || { page += 1; drop(session.page_reached(crossed(location(page)), 0.5, Some(1.5), page as f64)) });
        measure(&format!("{open_count} chapters open: the visible point of a page"), &mut || { session.visible_center(crossed(location(7)), 0.5); });
        measure(&format!("{open_count} chapters open: the next one to open"), &mut || { session.chapter_to_open(crossed(open().into_iter().map(|c| c.id).collect()), format!("c{open_count}"), true); });
        let mut parts = vec![];
        measure(&format!("{open_count} chapters open: all parts"), &mut || parts = crossed(session.parts(crossed(open()), crossed(options.clone()), ReaderMode::LongStrip, None)));
        let last = ReaderTransition { before: Some(format!("c{open_count}")), after: Some("new".into()), shows: ChapterTransition::Card };
        let transitions: Vec<_> = parts.iter().filter_map(|p| if let ReaderPart::Transition { transition } = p { Some(transition.clone()) } else { None }).collect();
        measure(&format!("{open_count} chapters open: find a transition again"), &mut || assert!(crossed(last.clone()).index_among(crossed(transitions.clone())).is_some()));
        let back = || ReturnPosition { chapter: chapter(1), page: 3, position: ReadingPosition { page: 3, page_count: 60, page_offset: 0.0 } };
        measure(&format!("{open_count} chapters open: whether the way back is needed"), &mut || assert!(!crossed(back()).is_at("c2".into(), 3)));
    }

    let row = |n: usize| ChapterListItem {
        id: format!("c{n}"), is_read: n < 500, is_next: n == 500, is_bookmarked: false, has_history: n < 500, is_locked: false, tile_label: n.to_string(), progress_text: None,
        groups: Some("Some Scans".into()), subtitle: Some("The title of a chapter".into()), missing_above_count: 0, older_unread_count: 0, volume_heading: None,
    };
    let rows: Vec<_> = (1..=1000).map(row).collect();
    measure("1,000 chapters: begin to pick", &mut || drop(ChapterPicks::new(crossed(rows.clone()), vec!["c1".into()])));
    let picks = ChapterPicks::new(rows, vec!["c1".into()]);
    measure("1,000 chapters: pick one", &mut || drop(crossed(picks.toggle("c500".into()))));
    measure("1,000 chapters: pick all or none", &mut || drop(crossed(picks.toggle_all())));
    if picks.state().ids.is_empty() { picks.toggle_all(); }
    measure("1,000 chapters: pick one more, with all others picked", &mut || drop(crossed(picks.toggle("c500".into()))));

    let fixture = Fixture::new();
    let core = fixture.open();
    let item = || serde_json::from_value(json!({ "id": "s1", "title": "Paper Boat" })).unwrap();
    core.download_chapters("one".into(), item(), (1..=500).map(chapter).collect()).unwrap();
    measure("500 downloads wait: the list, as the apps took it before", &mut || assert_eq!(crossed(core.downloads().unwrap()).len(), 500));
    measure("500 downloads wait: the progress", &mut || assert_eq!(crossed(core.download_progress(500).unwrap()).unwrap().total, 500));
}
