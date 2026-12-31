//! Changes a library at random through everything that writes to it, and compares what the core has in memory with what a newly opened one loads.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use futures::executor::block_on;

use crate::all_sources::{BUILT_IN, series_id};
use crate::dates::format_iso;
use crate::library::order::ShelfOrder;
use crate::model::LibraryRailKind;
use crate::reader::notices::ReaderNotice;
use crate::sources::migration::SeriesMigration;
use crate::store::now;
use super::*;

const DAY: i64 = 86_400;
const TRACKERS: [&str; 2] = ["one", "two"];
/// Enough to use every kind of change several times.
const STEPS: usize = 300;
/// Series on each tracker, and the difference between the numbers of the same series on the two.
const ON_TRACKER: usize = 9;
const SHIFT: usize = 4;

/// A tracker whose library is different at each refresh. It remembers what was saved.
const LIBRARY: &str = r#"
const saved = new Map();
let round = 0;
const mix = (i) => (i * 7919 + round * 104729) % 101;
const generated = (i) => ({ status: ["reading", "completed", "onHold", "reading"][mix(i) % 4], chapter: `${mix(i) % 30}`, score: mix(i) % 11 });
const tracking = (i) => saved.has(`s${i}`) ? saved.get(`s${i}`) : generated(i);
export default {
  page: (ref) => ({ title: ref.id, sections: [] }),
  library: {
    async list() {
      round++;
      const entries = [];
      for (let i = 0; i < 9; i++) if (tracking(i) && mix(i) % 5) entries.push({
        item: { id: `s${i}`, title: `Series ${i + SHIFT}`, authors: [`Author ${i % 3}`], chapter: `${20 + mix(i) % 20}`, score: `${mix(i) % 10}.5`, facets: { Type: i % 2 ? "Manga" : "Manhwa" }, genres: ["Drama"] },
        tracking: tracking(i),
      });
      return { entries, cursor: null };
    },
    get: async (id) => tracking(Number(id.slice(1))) ?? null,
    save: async (id, value) => { saved.set(id, value); return null; },
    remove: async (id) => { saved.set(id, null); },
  },
};
"#;

/// The same numbers in every run, so that a failure can be repeated.
pub(super) struct Random(Cell<u64>);
impl Random {
    pub(super) fn new(seed: u64) -> Self {
        Self(Cell::new(seed))
    }
    pub(super) fn below(&self, end: usize) -> usize {
        // SplitMix64.
        self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
        let mixed = (self.0.get() ^ (self.0.get() >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % end as u64) as usize
    }
    fn yes(&self) -> bool {
        self.below(2) == 0
    }
    pub(super) fn pick<T: Clone>(&self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }
}

struct World {
    fixture: Fixture,
    core: Arc<Vendetta>,
    random: Random,
    undos: RefCell<Vec<Arc<Undo>>>,
    backups: RefCell<Vec<Vec<u8>>>,
}

/// Never exactly at the limit after which a series counts as inactive, or the result would depend on the second.
fn days_ago(days: usize) -> i64 {
    now() - days as i64 * DAY - DAY / 2
}
fn chapter(number: usize) -> Chapter {
    Chapter { id: format!("c{number}"), number: Some(number.to_string()), name: format!("Chapter {number}"), ..Default::default() }
}
fn named(number: usize) -> NamedChapter {
    let Chapter { id, name, .. } = chapter(number);
    NamedChapter { id, name }
}
fn link(i: usize) -> SourceLink {
    SourceLink {
        backend: SourceBackend::Device, source: (i % 2).to_string(), source_name: format!("Some Scans {}", i % 2), manga: format!("/manga/{i}"), title: format!("Series {i}"),
        cover: None, detail: Some("{}".into()),
    }
}
fn category() -> LibraryShelf {
    LibraryShelf::Category { name: "A".into() }
}
fn include(id: &str, option: &str) -> HashMap<String, FilterValue> {
    HashMap::from([(id.to_owned(), FilterValue::MultiSelect { include: vec![option.to_owned()], exclude: vec![] })])
}

impl World {
    fn new(seed: u64) -> Self {
        let fixture = Fixture::new();
        let plugins: Vec<_> = TRACKERS.iter().enumerate().map(|(index, id)| {
            let manifest = json!({ "id": id, "name": id, "tracking": { "statuses": ["reading", "completed", "onHold", "dropped", "planned"], "score": { "min": 0, "max": 10, "step": 1 } } });
            let data = package_with("1.0.0", &format!("const SHIFT = {};\n{LIBRARY}", index * SHIFT), manifest);
            fs::write(fixture.repository().join(format!("{id}.vtracker")), &data).unwrap();
            json!({ "id": id, "name": id, "versions": [{ "version": "1.0.0", "minAppVersion": "0.1.0", "url": format!("{id}.vtracker"), "sha256": install::sha256(&data) }] })
        }).collect();
        fs::write(fixture.repository().join("index.json"), json!({ "formatVersion": 1, "name": "R", "plugins": plugins }).to_string()).unwrap();
        let core = fixture.open();
        let world = Self { fixture, core, random: Random::new(seed), undos: Default::default(), backups: Default::default() };
        for tracker in TRACKERS {
            world.install(tracker).unwrap();
            block_on(world.core.sync_tracker(tracker, true, true)).unwrap();
        }
        world
    }
    fn install(&self, tracker: &str) -> Result<()> {
        block_on(self.core.install_tracker(tracker.into(), None))?;
        self.core.store.save_account(tracker, &Account { id: "1".into(), name: "Me".into(), avatar: None })
    }
    /// The app after a restart, with a copy of all data.
    fn reopened(&self) -> (tempfile::TempDir, Arc<Vendetta>) {
        fn copy(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for file in fs::read_dir(from).unwrap().map(|f| f.unwrap()) {
                let name = file.file_name().into_string().unwrap();
                if file.file_type().unwrap().is_dir() {
                    if name != "backups" { copy(&file.path(), &to.join(name)) }
                } else if !name.starts_with("vendetta.db") {
                    fs::copy(file.path(), to.join(name)).unwrap();
                }
            }
        }
        let dir = tempfile::tempdir().unwrap();
        copy(Path::new(&self.fixture.data()), dir.path());
        self.core.store.db().execute("VACUUM INTO ?1", [dir.path().join("vendetta.db").to_str().unwrap()]).unwrap();
        let config = Config { data_dir: dir.path().to_string_lossy().into_owned(), bundled_repository: Some(self.fixture.repository().to_string_lossy().into_owned()), locale: "en".into(), demo: false };
        let core = Vendetta::new(self.fixture.server.clone(), config, None).unwrap();
        (dir, core)
    }

    fn tracker(&self) -> String {
        self.random.pick(&[TRACKERS[0], TRACKERS[1], BUILT_IN]).to_owned()
    }
    /// A series that is usually in the library.
    fn item(&self, tracker: &str) -> SeriesItem {
        let library = self.core.library(tracker.to_owned()).unwrap();
        if !library.is_empty() && self.random.below(5) > 0 {
            return self.random.pick(&library).item;
        }
        let i = self.random.below(ON_TRACKER);
        let (id, title) = match TRACKERS.iter().position(|t| *t == tracker) {
            Some(index) => (format!("s{i}"), i + index * SHIFT),
            None => (series_id(SourceBackend::Device, &(i % 2).to_string(), &format!("/manga/{i}")), i + 2 * SHIFT),
        };
        SeriesItem { id, title: format!("Series {title}"), chapter: Some("25".into()), ..Default::default() }
    }
    fn series(&self) -> (String, SeriesItem) {
        let tracker = self.tracker();
        let item = self.item(&tracker);
        (tracker, item)
    }
    fn tracking(&self) -> Tracking {
        let status = self.random.pick(&[TrackingStatus::Reading, TrackingStatus::Reading, TrackingStatus::Completed, TrackingStatus::OnHold, TrackingStatus::Rereading]);
        Tracking { status, chapter: self.random.yes().then(|| self.random.below(25).to_string()), score: self.random.yes().then(|| self.random.below(11) as f64), ..Default::default() }
    }
    fn progress(&self) -> ChapterProgress {
        let c = chapter(self.random.below(30));
        ChapterProgress { chapter: c.id, name: c.name, page: 3, page_offset: 0.0, page_count: 9, is_finished: self.random.yes(), read_at: days_ago(self.random.below(300)) }
    }
    fn can_undo(&self, undo: Option<Arc<Undo>>) -> Result<()> {
        self.undos.borrow_mut().extend(undo);
        Ok(())
    }
    /// Does one thing that a user, a tracker or the app itself does.
    fn change(&self, kind: &str) -> Result<()> {
        let (core, random) = (&self.core, &self.random);
        let (tracker, item) = self.series();
        let (t, id) = (|| tracker.clone(), || item.id.clone());
        let skipped = || Err(CoreError::internal("nothing to change"));
        match kind {
            // Tracking
            "set tracking" => core.set_tracking(t(), item, Some(self.tracking())),
            "remove from the library" => core.set_tracking(t(), item, None),
            "change several series" => {
                let changes = (0..3).map(|_| TrackingChange { item: self.item(&tracker), tracking: (random.below(4) > 0).then(|| self.tracking()) }).collect();
                self.can_undo(core.change_tracking(t(), changes)?)
            }
            "undo" => {
                let undo = self.undos.borrow_mut().pop();
                undo.map_or_else(skipped, |undo| core.undo(undo))
            }
            "undo a recent change" => {
                let changes: Vec<_> = core.recent_changes()?.into_iter().filter(|c| c.can_undo).take(5).collect();
                if changes.is_empty() { skipped() } else { core.undo_change(random.pick(&changes).id) }
            }
            "stop rereading" => core.stop_rereading(t(), id()).and_then(|undo| self.can_undo(undo)),
            "discard a pending change" => match core.pending_changes(t())?.first() {
                Some(change) => core.discard_pending_change(change.tracker.clone(), change.series.clone()),
                None => skipped(),
            },
            "send changes" => block_on(core.sync_tracker(random.pick(&TRACKERS), false, true)).map(drop),
            "refresh" => block_on(core.sync_tracker(random.pick(&TRACKERS), true, random.yes())).map(drop),
            "sync all trackers" => block_on(core.sync(BUILT_IN.into(), true)),
            "decide about removed series" => {
                let removed: Vec<_> = core.removed_series(t())?.into_iter().map(|e| e.item.id).collect();
                if removed.is_empty() { skipped() } else { core.resolve_removed_series(t(), removed, random.below(3) > 0).and_then(|undo| self.can_undo(undo)) }
            }
            "grow old" => {
                let (owner, series) = core.resolve_series(t(), id());
                let Some(e) = core.store.entry(&owner, &series)? else { return skipped() };
                let long_ago = Some(format_iso(days_ago(200)));
                let tracking = Tracking { status: TrackingStatus::Reading, chapter: Some("5".into()), ..e.tracking.clone() };
                core.store.restore_entry(&owner, &LibraryEntry { read_at: long_ago.clone(), updated_at: long_ago, tracking, ..e })
            }
            // Reading
            "read" => core.record_reading(t(), item, self.progress(), 60),
            "mark chapters read" => core.mark_chapters_read(t(), item, [random.below(25), random.below(25)].map(named).to_vec()).and_then(|undo| self.can_undo(Some(undo))),
            "bookmark" => core.set_bookmarks(t(), item, [random.below(25), random.below(25)].map(named).to_vec(), random.yes()),
            "mark chapters unread" => core.mark_chapters_unread(t(), id(), vec![self.progress().chapter]).and_then(|undo| self.can_undo(Some(undo))),
            "mark read up to" => core.mark_read_up_to(t(), item, chapter(random.below(25))),
            "clear history" => core.clear_history(t(), Some(id()), vec![]).and_then(|undo| self.can_undo(Some(undo))),
            "finish a chapter" => {
                let c = chapter(random.below(30));
                let completion = core.finish_chapter(t(), item.clone(), c.clone(), random.yes())?;
                self.can_undo(completion.undo)?;
                match completion.prompt {
                    Some(ReaderNotice::Prompt { kind, .. }) => core.answer_library_prompt(t(), item, c, kind, true).and_then(|undo| self.can_undo(undo)),
                    _ => Ok(()),
                }
            }
            "take off Continue Reading" => core.set_series_aside(t(), id()).and_then(|undo| self.can_undo(Some(undo))),
            "open the series" => core.mark_series_visited(t(), id()),
            "round chapter numbers" => {
                // As version 0.1.1 stored them.
                let old = format!("{}.300000190734863", random.below(20));
                let new = old[..old.find('.').unwrap() + 2].to_owned();
                let library = core.store.library(BUILT_IN)?;
                if library.is_empty() { return skipped() }
                let entry = random.pick(&library);
                core.set_tracking(BUILT_IN.into(), entry.item.clone(), Some(Tracking { status: TrackingStatus::Reading, chapter: Some(old.clone()), ..Default::default() }))?;
                core.record_reading(BUILT_IN.into(), entry.item.clone(), ChapterProgress { chapter: format!("c{old}"), ..self.progress() }, 60)?;
                core.store.cached_library(BUILT_IN)?;
                core.store.rename_chapters(BUILT_IN, &entry.item.id, &[(format!("c{old}"), format!("c{new}"))])?;
                assert_eq!(core.store.entry(BUILT_IN, &entry.item.id)?.unwrap().tracking.chapter, Some(new));
                Ok(())
            }
            // Organization
            "add a category" => core.add_category(t(), random.pick(&["A", "B", "C"]).into()).or_else(|_| skipped()),
            "put into a category" => core.set_category_membership(t(), "A".into(), vec![id(), self.item(&tracker).id], random.below(4) > 0),
            "rename a category" => core.rename_category(t(), "B".into(), "A".into()).and_then(|()| core.rename_category(t(), "A".into(), "B".into())).or_else(|_| skipped()),
            "remove a category" => core.remove_category(t(), random.pick(&["A", "B"]).into()).and_then(|undo| self.can_undo(Some(undo))),
            "hide or lock a category" => core.set_category_rule(t(), random.pick(&["B", "C"]).into(), random.pick(&[CategoryRule::Shown, CategoryRule::Hidden, CategoryRule::Locked])),
            "pin" => core.set_series_pinned(t(), id(), random.yes()),
            "reorder" => {
                let mut ids: Vec<_> = core.library(t())?.into_iter().map(|e| e.item.id).collect();
                ids.sort_by_key(|_| random.below(100));
                core.reorder_library(t(), ids)
            }
            "sort" => core.set_library_order(t(), random.pick(&[LibraryShelf::All, category()]), ShelfOrder { sort: random.pick(&library_sorts()), is_reversed: random.yes(), ..Default::default() }),
            "save a filter" => {
                let filters = random.pick(&[include("progress", "new"), include("progress", "caughtUp"), include("category", "A")]);
                core.save_library_filter(t(), "F".into(), filters.clone(), LibraryShelf::All).or_else(|_| core.change_library_filter(t(), "F".into(), filters))
            }
            "change the display" => {
                let options = core.app_options()?;
                core.set_app_options(AppOptions {
                    library_grouping: random.pick(LibraryGrouping::ALL), library_priority: random.pick(LibraryPriority::ALL), shows_continue_reading: random.yes(), ..options
                })
            }
            // Series
            "change the options of a series" => {
                let options = core.series_options(t(), id())?;
                let title = random.pick(&["", "", "Lantern", "Another Name"]).to_owned();
                core.set_series_options(t(), id(), SeriesOptions { title, note: random.pick(&["", "borrowed"]).into(), first_chapter: random.below(4) as u32, ..options })
            }
            "shift the chapters" => core.set_chapter_offset(t(), id(), random.below(5) as u32, random.below(5) as i32),
            "choose a cover" => core.set_custom_cover(t(), id(), random.yes().then(|| "https://site.example/cover.jpg".into())),
            "ignore a series" => core.set_series_ignored(t(), item, random.yes()).and_then(|undo| self.can_undo(Some(undo))),
            "link a source" => core.link_source(t(), id(), link(random.below(ON_TRACKER))),
            "unlink a source" => match core.source_links(t(), id())?.first() {
                Some(link) => core.unlink_source(t(), id(), link.clone()),
                None => skipped(),
            },
            "move to another source" => core.migrate_series(t(), SourceBackend::Device, "0".into(), vec![SeriesMigration { series: id(), link: link(1) }], random.yes()).and_then(|undo| self.can_undo(Some(undo))),
            "find chapters on the source" => {
                let (owner, series) = core.resolve_series(t(), id());
                match random.below(3) {
                    0 => core.store.clear_latest_source_chapter(&owner, &series),
                    1 => core.store.save_latest_source_chapter(&owner, &series, None),
                    _ => core.store.save_latest_source_chapter(&owner, &series, Some(((25 + random.below(30)).to_string(), format_iso(now())))),
                }
            }
            "release chapters" => {
                let (owner, series) = core.resolve_series(t(), id());
                core.store.record_tracker_releases(&owner, &[(series, (4 + random.below(4)) as f64, Some(days_ago(20 + random.below(100))))])
            }
            "track on both trackers" => core.link_tracker_series("one".into(), self.item("one"), "two".into(), self.item("two")),
            "track on one tracker" => core.unlink_tracker_series("one".into(), self.item("one").id, "two".into()),
            "accept a tracker" => {
                let ids: Vec<_> = core.tracker_differences(None)?.into_iter().map(|d| d.id).collect();
                if ids.is_empty() { skipped() } else { core.resolve_tracker_differences(None, ids).and_then(|undo| self.can_undo(undo)) }
            }
            "join duplicates" => core.join_duplicates(self.item(BUILT_IN).id, self.item(BUILT_IN).id, false),
            // Everything
            "back up" => {
                self.backups.borrow_mut().push(core.create_backup()?);
                Ok(())
            }
            "restore" | "restore some series" => {
                let backups = self.backups.borrow().clone();
                if backups.is_empty() { return skipped() }
                let backup = random.pick(&backups);
                if kind == "restore" { return block_on(core.restore_backup(backup, None)).map(drop) }
                let changed: Vec<_> = core.series_changed_since(backup)?.into_iter().take(2).collect();
                if changed.is_empty() { skipped() } else { core.restore_series(changed) }
            }
            "import" => {
                let list = format!("title,status,chapter,score\n{0},reading,{1},7\nSomething,completed,3,8\n", item.title, random.below(40));
                let file = core.open_import(list.into_bytes())?;
                let picks = vec![ImportPick { index: 0, item }, ImportPick { index: 1, item: self.item(&tracker) }];
                core.finish_import(t(), file, picks).map(drop)
            }
            "delete downloads outside the library" => {
                for i in 0..ON_TRACKER {
                    let download = json!({ "tracker": "one", "item": { "id": format!("s{i}"), "title": "A" }, "chapter": chapter(1), "pages": 3, "size": 9 });
                    core.store.db().execute("INSERT OR IGNORE INTO downloads (tracker, series, chapter, download) VALUES ('one', ?1, 'c1', ?2)", [format!("s{i}"), download.to_string()])?;
                }
                core.remove_downloads_not_in_library()
            }
            "sign out" => {
                let tracker = random.pick(&TRACKERS);
                core.store.clear_library(tracker)?;
                block_on(core.sync_tracker(tracker, true, true)).map(drop)
            }
            "remove a tracker" => {
                let tracker = random.pick(&TRACKERS);
                block_on(core.remove_tracker(tracker.into()))?;
                self.install(tracker)
            }
            "clear the cache" => core.clear_cache(),
            other => panic!("{other} isn't known"),
        }
    }
}

/// Rare ones are listed once, and those that the library consists of more often.
const CHANGES: &[&str] = &[
    "set tracking", "set tracking", "set tracking", "remove from the library", "change several series", "change several series", "undo", "undo", "undo a recent change", "stop rereading",
    "discard a pending change", "send changes", "refresh", "refresh", "sync all trackers", "decide about removed series", "grow old", "grow old", "grow old", "read", "read", "mark chapters read", "bookmark",
    "mark chapters unread", "mark read up to", "clear history", "finish a chapter", "finish a chapter", "take off Continue Reading", "open the series", "round chapter numbers", "add a category",
    "put into a category", "put into a category", "rename a category", "remove a category", "hide or lock a category", "pin", "reorder", "sort", "sort", "save a filter",
    "change the display", "change the options of a series", "shift the chapters", "choose a cover", "ignore a series", "link a source", "unlink a source",
    "move to another source", "find chapters on the source", "find chapters on the source", "release chapters", "release chapters", "release chapters", "track on both trackers", "track on both trackers", "track on one tracker",
    "accept a tracker", "join duplicates", "join duplicates", "back up", "restore", "restore some series", "import", "import", "delete downloads outside the library", "sign out", "remove a tracker", "clear the cache",
];

/// Compares everything that is made of the library.
fn compare(core: &Vendetta, fresh: &Vendetta, visit: u32, context: &str) {
    macro_rules! same {
        ($what:expr, $load:expr) => {{
            let load = $load;
            let (cached, loaded) = (load(core).unwrap(), load(fresh).unwrap());
            assert!(cached == loaded, "{} is different after {context}\nin memory: {cached:#?}\nstored: {loaded:#?}", $what);
        }};
    }
    for tracker in [BUILT_IN, "one", "two"] {
        let view = |shelf: LibraryShelf, text: &'static str, filter: HashMap<String, FilterValue>| {
            move |core: &Vendetta| core.library_view(tracker.into(), shelf.clone(), text.into(), filter.clone(), visit, 0)
        };
        same!(format!("the library of {tracker}"), |core: &Vendetta| core.library(tracker.into()));
        same!(format!("the library page of {tracker}"), view(LibraryShelf::All, "", HashMap::new()));
        same!(format!("the category of {tracker}"), view(category(), "", HashMap::new()));
        same!(format!("the saved filter of {tracker}"), view(LibraryShelf::SavedFilter { name: "F".into() }, "", HashMap::new()));
        same!(format!("the status of {tracker}"), view(LibraryShelf::Status { status: TrackingStatus::Reading }, "", HashMap::new()));
        for text in ["series", "author 1 -manga", "lantren", "borrowed"] {
            same!(format!("the search for {text} in {tracker}"), view(LibraryShelf::All, text, HashMap::new()));
        }
        for (id, option) in [("progress", "new"), ("progress", "caughtUp"), ("category", "A"), ("more", "source"), ("facet Type", "Manga")] {
            same!(format!("the filter {id} {option} of {tracker}"), view(LibraryShelf::All, "", include(id, option)));
        }
        for kind in [LibraryRailKind::NewChapters, LibraryRailKind::History, LibraryRailKind::Inactive] {
            same!(format!("the row {kind:?} of {tracker}"), |core: &Vendetta| core.library_rail(tracker.into(), kind));
        }
        same!(format!("the number of unread series of {tracker}"), |core: &Vendetta| core.unread_series_count(tracker.into()));
        same!(format!("the removed series of {tracker}"), |core: &Vendetta| core.removed_series(tracker.into()));
        for in_category in [None, Some("A".to_owned())] {
            same!(format!("Updates of {tracker} in {in_category:?}"), |core: &Vendetta| core.new_releases(tracker.into(), in_category.clone(), 0));
            same!(format!("expected chapters of {tracker} in {in_category:?}"), |core: &Vendetta| core.expected_releases(tracker.into(), in_category.clone(), 0));
        }
    }
    same!("the differences between trackers", |core: &Vendetta| core.tracker_differences(None));
    same!("the suggestions for tidying", |core: &Vendetta| core.tidying_suggestions(BUILT_IN.into()));
    same!("the downloads outside the library", |core: &Vendetta| core.downloads_not_in_library());
}

/// The core only loads again what a change touched. This finds a change that it doesn't notice.
#[test]
fn the_library_in_memory_is_the_stored_one_after_any_change() {
    let threads: Vec<_> = (0..4).map(|seed| std::thread::spawn(move || {
        let world = World::new(seed);
        let (mut done, mut last): (BTreeMap<&str, usize>, Vec<&str>) = (BTreeMap::new(), vec![]);
        for step in 0..STEPS / 4 {
            // Several changes at once are common, and few enough to find the guilty one.
            for _ in 0..=world.random.below(3) {
                let kind = world.random.pick(CHANGES);
                *done.entry(kind).or_default() += usize::from(world.change(kind).is_ok());
                last.push(kind);
            }
            let (_dir, fresh) = world.reopened();
            let context = format!("step {step} of seed {seed}, {}", last.join(", "));
            compare(&world.core, &fresh, step as u32, &context);
            last.clear();
        }
        done
    })).collect();
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    for thread in threads {
        thread.join().unwrap().into_iter().for_each(|(kind, count)| *done.entry(kind).or_default() += count);
    }
    let never: Vec<_> = CHANGES.iter().filter(|kind| done.get(*kind).copied().unwrap_or_default() == 0).collect();
    assert!(never.is_empty(), "these changes never succeeded: {never:?}");
}
