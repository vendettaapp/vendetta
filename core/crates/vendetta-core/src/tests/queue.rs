//! The job queue, with several mock sources of which some fail.

use std::collections::HashSet;
use std::sync::Mutex;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::all_sources::BUILT_IN;
use crate::tests::extensions::{IDEAL_CONDITIONS, PACKAGE, REPOSITORY_URL, publish_extension, MockHost, run_all_jobs};
use crate::*;

/// Three mock sources with the same series. The chapters and errors of each can be set.
#[derive(Default)]
struct MockSources {
    chapters: Mutex<HashMap<String, Vec<f64>>>,
    errors: Mutex<HashMap<String, CoreError>>,
    /// Sources without search results.
    without_results: Mutex<HashSet<String>>,
    requests: Mutex<Vec<String>>,
    /// `is_awaited` of each of these requests.
    awaited_flags: Mutex<Vec<bool>>,
    /// The urls of series that aren't there anymore, with the error of the source. Without one, it lists no chapters.
    gone_pages: Mutex<HashMap<String, Option<CoreError>>>,
}
impl MockSources {
    fn set_chapters(&self, source: &str, numbers: &[f64]) {
        self.chapters.lock().unwrap().insert(source.into(), numbers.to_vec());
    }
    fn set_error(&self, source: &str, e: Option<CoreError>) {
        let mut all = self.errors.lock().unwrap();
        match e {
            Some(e) => drop(all.insert(source.into(), e)),
            None => drop(all.remove(source)),
        }
    }
    fn take_requests(&self) -> String {
        std::mem::take(&mut *self.requests.lock().unwrap()).join(" ")
    }
    /// The different requests in the order of the alphabet. Those that may show a site check have a "!".
    fn take_marked_requests(&self) -> String {
        let flags = std::mem::take(&mut *self.awaited_flags.lock().unwrap());
        let requests = std::mem::take(&mut *self.requests.lock().unwrap());
        assert_eq!(requests.len(), flags.len());
        let marked: std::collections::BTreeSet<_> = requests.into_iter().zip(flags).map(|(name, flag)| if flag { format!("{name}!") } else { name }).collect();
        marked.into_iter().collect::<Vec<_>>().join(" ")
    }
}

#[async_trait::async_trait]
impl ExtensionRuntime for MockSources {
    async fn call(&self, request: String, is_awaited: bool) -> Result<Vec<u8>> {
        let r: Value = serde_json::from_str(&request).unwrap();
        let (what, source) = (r["do"].as_str().unwrap(), r["source"].as_str().unwrap_or_default());
        let picture = r["page"]["image"].as_str().map(|i| i.trim_start_matches("https://x/").to_owned());
        if ["chapters", "pages", "page", "search", "popular", "cover"].contains(&what) {
            self.requests.lock().unwrap().push(format!("{what}{source}"));
            self.awaited_flags.lock().unwrap().push(is_awaited);
            if let Some(e) = self.errors.lock().unwrap().get(source) {
                return Err(e.clone());
            }
        }
        let gone_page = self.gone_pages.lock().unwrap().get(r["manga"]["url"].as_str().unwrap_or_default()).cloned();
        if let Some(Some(e)) = &gone_page {
            return Err(e.clone());
        }
        let answer = match what {
            "chapters" if gone_page.is_some() => json!([]),
            "inspect" => json!({ "package": PACKAGE, "class": "a.B" }),
            "sources" => json!((1..=3).map(|i| json!({ "id": i.to_string(), "name": format!("S{i}"), "language": "en", "settings": false })).collect::<Vec<_>>()),
            "search" if self.without_results.lock().unwrap().contains(source) => json!({ "more": false, "items": [] }),
            "search" | "popular" => json!({ "more": false, "items": [{ "url": "/m", "title": "The Tower", "cover": null }] }),
            "chapters" => {
                let all = self.chapters.lock().unwrap().get(source).cloned().unwrap_or_default();
                json!(all.iter().map(|n| json!({ "url": format!("/{n}"), "name": format!("Chapter {n}"), "number": n, "known": n, "group": null, "date": 0 })).collect::<Vec<_>>())
            }
            "pages" => json!((0..4).map(|i| json!({ "index": i, "url": "", "image": format!("https://x/{i}") })).collect::<Vec<_>>()),
            "page" => return Ok(format!("picture {}", picture.unwrap()).into_bytes()),
            "details" => json!({ "manga": { "url": "/m", "title": "The Tower" }, "description": "", "genres": [], "status": 1 }),
            _ => Value::Null,
        };
        Ok(answer.to_string().into_bytes())
    }
}

fn open(dir: &tempfile::TempDir) -> (Arc<Vendetta>, Arc<MockSources>) {
    let (core, mock, _) = open_with_host(dir);
    (core, mock)
}
fn open_with_host(dir: &tempfile::TempDir) -> (Arc<Vendetta>, Arc<MockSources>, Arc<MockHost>) {
    let (host, mock) = (Arc::new(MockHost::default()), Arc::new(MockSources::default()));
    publish_extension(&host, &"a".repeat(64), 1);
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(host.clone(), config, Some(mock.clone())).unwrap();
    block_on(async {
        core.add_extension_repository(SourceBackend::Device, REPOSITORY_URL.into()).await.unwrap();
        core.change_extension(SourceBackend::Device, PACKAGE.into(), ExtensionChange::Install).await.unwrap();
    });
    (core, mock, host)
}
fn item(id: &str) -> SeriesItem {
    SeriesItem { id: id.into(), title: "The Tower".into(), ..Default::default() }
}
fn link(source: &str) -> SourceLink {
    SourceLink { backend: SourceBackend::Device, source: source.into(), source_name: format!("S{source}"), manga: "/m".into(), title: "The Tower".into(), cover: None, detail: Some("{}".into()) }
}
fn chapter(n: u32) -> Chapter {
    Chapter { id: format!("c{n}"), number: Some(n.to_string()), name: format!("Chapter {n}"), ..Default::default() }
}
fn states(core: &Vendetta) -> Vec<String> {
    core.downloads().unwrap().into_iter().map(|d| {
        let state = match d.state {
            DownloadState::Completed => "here".to_owned(),
            DownloadState::Downloading { .. } => "loading".into(),
            DownloadState::Queued { reason: why } => why.map_or("waiting".into(), |w| format!("waiting: {}", w.summary)),
            DownloadState::Failed { reason: why } => format!("failed: {}", why.summary),
        };
        format!("{} {} {state}", d.item.id, d.chapter)
    }).collect()
}
const UNREACHABLE: CoreError = CoreError::Source { fault: SourceFault::Unreachable, failed_source: None, reason: None };
fn run_step(core: &Vendetta, with: &DeviceConditions) -> WorkResult {
    block_on(core.run_pending_work(with.clone())).unwrap()
}

#[test]
fn unreachable_source_only_delays_its_own_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    for (series, source) in [("a", "1"), ("b", "2")] {
        mock.set_chapters(source, &[2.0, 1.0]);
        core.link_source("t".into(), series.into(), link(source)).unwrap();
        core.download_chapters("t".into(), item(series), vec![chapter(1), chapter(2)]).unwrap();
    }
    mock.set_error("1", Some(UNREACHABLE));
    run_all_jobs(&core);
    let down = "waiting: S1 isn't answering";
    assert_eq!(states(&core), ["b c1 here", "b c2 here", &format!("a c1 {down}"), &format!("a c2 {down}")]);
    assert_eq!(mock.take_requests().matches("chapters1").count(), 1, "the source isn't asked for the other chapters");

    // Once the backoff is over, the other chapter goes first. The queue is still there after a restart.
    let rest = |core: &Vendetta, minutes: i64| {
        let (lane, rest) = core.store.source_backoffs().unwrap().into_iter().next().unwrap();
        core.store.back_off(&lane, &store::SourceBackoff { until: rest.until.map(|u| u - minutes * 60), ..rest }).unwrap();
        rest.attempts
    };
    rest(&core, 1);
    drop(core);
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(Arc::new(MockHost::default()), config, Some(mock.clone())).unwrap();
    run_step(&core, &IDEAL_CONDITIONS);
    let waits = run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!((waits.has_more_work, waits.waiting_reason.as_deref()), (false, Some("S1 isn't answering")));
    assert!((280..=300).contains(&waits.retry_after_seconds.unwrap()), "{waits:?}");
    assert_eq!(core.store.jobs(None).unwrap().iter().map(|j| j.attempts).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(rest(&core, 5), 2);
    mock.set_error("1", None);
    run_all_jobs(&core);
    assert!(states(&core).iter().all(|s| s.ends_with("here")) && core.store.source_backoffs().unwrap().is_empty());
}

#[test]
fn triggers_of_test_builds_do_not_block_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (core, _) = open(&dir);
    core.store.db().execute_batch("CREATE TRIGGER sync_library_insert AFTER INSERT ON library BEGIN SELECT is_local_change(); END").unwrap();
    let add = |core: &Vendetta, id: &str| core.set_tracking("t".into(), item(id), Some(serde_json::from_value(json!({ "status": "reading" })).unwrap()));
    assert!(add(&core, "a").is_err());
    drop(core);
    let (core, _) = open(&dir);
    add(&core, "a").unwrap();
    assert_eq!(core.library("t".into()).unwrap().len(), 1);
}

#[test]
fn a_clock_that_was_wrong_does_not_block_a_source() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    // The source failed while the clock was a year ahead.
    let backoff = store::SourceBackoff { attempts: 2, until: Some(store::now() + 365 * 86_400), error: UNREACHABLE };
    core.store.back_off("device 1", &backoff).unwrap();
    assert_eq!(core.store.source_backoffs().unwrap().len(), 1);
    run_all_jobs(&core);
    assert_eq!(states(&core), ["a c1 here"]);

    // A chapter list and a page from that time are fetched again.
    let fetch = || block_on(core.fetch_chapter_lists_of("t", "a", &core.source_links("t".into(), "a".into()).unwrap())).unwrap()[0].1.len();
    core.store.cache_page("t", "page", "{}").unwrap();
    core.store.cache_response("t", "https://site.example", b"{}", u32::MAX).unwrap();
    assert_eq!(fetch(), 1);
    mock.set_chapters("1", &[2.0, 1.0]);
    assert_eq!(fetch(), 1, "the list is new");
    core.store.backdate_cache(-365 * 86_400);
    assert_eq!(fetch(), 2);
    assert!(core.store.cached_page("t", "page").unwrap().unwrap().1 >= 86_400, "it counts as old");
}

#[test]
fn a_source_cannot_ask_for_a_break_of_days() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    mock.set_error("1", Some(CoreError::RateLimited { retry_after: 30 * 86_400 }));
    run_all_jobs(&core);
    let waits = run_step(&core, &IDEAL_CONDITIONS).retry_after_seconds.unwrap();
    assert!((86_000..=86_400).contains(&waits), "{waits}");
}

#[test]
fn failing_chapter_does_not_stop_others() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1), chapter(2)]).unwrap();
    run_all_jobs(&core);
    assert_eq!(states(&core), ["a c2 here", "a c1 failed: The sources don't have this chapter, or it isn't clear which one it is"]);
    // Linking another source queues the failed chapter again.
    mock.set_chapters("2", &[1.0]);
    core.link_source("t".into(), "a".into(), link("2")).unwrap();
    run_all_jobs(&core);
    assert_eq!(states(&core), ["a c2 here", "a c1 here"]);
}

#[test]
fn jobs_wait_when_the_user_must_act() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[3.0, 2.0, 1.0]);
    mock.set_chapters("2", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1), chapter(2), chapter(3)]).unwrap();
    mock.set_error("1", Some(CoreError::Challenge { url: "https://site.example".into() }));
    run_all_jobs(&core);
    let check = "waiting: Verification needed";
    assert_eq!(states(&core), [1, 2, 3].map(|n| format!("a c{n} {check}")));
    let idle = run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!((idle.has_more_work, idle.retry_after_seconds), (false, None));
    // Another source continues meanwhile with the chapters that it has.
    core.link_source("t".into(), "b".into(), link("2")).unwrap();
    core.link_source("t".into(), "b".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("b"), vec![chapter(1)]).unwrap();
    run_all_jobs(&core);
    assert_eq!(states(&core)[0], "b c1 here");
    mock.set_error("1", None);
    core.retry_downloads().unwrap();
    run_all_jobs(&core);
    assert!(states(&core).iter().all(|s| s.ends_with("here")));
}

#[test]
fn the_log_says_why_work_begins_and_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock, host) = open_with_host(&dir);
    let new_lines = || host.log_lines.lock().unwrap().drain(..).filter(|line| line.starts_with("Work ") || line.starts_with("No work ")).collect::<Vec<_>>();
    core.begin_work("the app was opened".into());
    run_step(&core, &IDEAL_CONDITIONS);
    assert!(new_lines().is_empty(), "nothing was pending");
    mock.set_chapters("1", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    let conditions = DeviceConditions { is_metered: true, free_bytes: Some(12_340_000_000), ..IDEAL_CONDITIONS };
    core.begin_work("the user added chapters".into());
    // Several calls run at the same time.
    run_step(&core, &conditions);
    run_step(&core, &conditions);
    assert_eq!(new_lines(), ["No work can begin: Waiting for Wi-Fi. Device: metered connection, not hot, charging, 12.3 GB free"]);
    mock.set_error("1", Some(CoreError::StorageFull));
    run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!(new_lines(), [
        "Work began (the user added chapters): 1 downloads and 0 other jobs. Device: connection without a limit, not hot, charging, unknown free",
        "Work ended: no job can run after this error: the storage is full. Device: connection without a limit, not hot, charging, unknown free",
    ]);
    mock.set_error("1", None);
    core.set_downloads_paused(true).unwrap();
    run_step(&core, &IDEAL_CONDITIONS);
    core.set_downloads_paused(false).unwrap();
    run_all_jobs(&core);
    let lines = new_lines();
    assert!(lines[0].starts_with("No work can begin: the user paused them.") && lines[1].starts_with("Work began (the user added chapters)"), "{lines:?}");
    assert!(lines[2].starts_with("Work ended: everything is done.") && lines.len() == 3, "{lines:?}");
}

#[test]
fn downloads_wait_for_wifi_space_and_power() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1), chapter(2)]).unwrap();
    let options = |change: fn(&mut AppOptions)| {
        let mut o = core.app_options().unwrap();
        change(&mut o);
        core.set_app_options(o).unwrap();
    };
    let why = |with: DeviceConditions| { let s = run_step(&core, &with); (!s.has_more_work).then_some(s.waiting_reason.unwrap_or_default()) };
    let says = |text: &str| Some(text.to_owned());
    assert_eq!(why(DeviceConditions { is_offline: true, ..IDEAL_CONDITIONS }), says("You're offline"));
    assert_eq!(why(DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS }), says("Waiting for Wi-Fi"));
    assert_eq!(why(DeviceConditions { is_hot: true, ..IDEAL_CONDITIONS }), says("Waiting for the phone to cool down"));
    assert_eq!(why(DeviceConditions { free_bytes: Some(1 << 20), ..IDEAL_CONDITIONS }), says("No space left"));
    options(|o| (o.downloads_on_mobile_data, o.downloads_only_while_charging) = (true, true));
    assert_eq!(why(DeviceConditions { is_charging: false, ..IDEAL_CONDITIONS }), says("Waiting until this device charges"));
    mock.set_error("1", Some(CoreError::StorageFull));
    assert_eq!(why(IDEAL_CONDITIONS), says("No space left"));
    assert_eq!(states(&core), ["a c1 waiting", "a c2 waiting"], "these conditions don't fail the downloads");
    mock.set_error("1", None);
    assert_eq!(why(DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS }), None);
    run_all_jobs(&core);
    options(|o| o.download_limit_gigabytes = 1);
    core.download_chapters("t".into(), item("a"), vec![chapter(3)]).unwrap();
    core.store.db().execute("UPDATE downloads SET download = json_set(download, '$.size', 1 << 30)", []).unwrap();
    assert_eq!(why(IDEAL_CONDITIONS), says("Your downloads have reached the limit of 1 GB"));
}

#[test]
fn sources_run_in_parallel_and_removed_downloads_stay_removed() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    for (series, source) in [("a", "1"), ("b", "2")] {
        mock.set_chapters(source, &[1.0]);
        core.link_source("t".into(), series.into(), link(source)).unwrap();
        core.download_chapters("t".into(), item(series), vec![chapter(1)]).unwrap();
    }
    run_step(&core, &IDEAL_CONDITIONS);
    run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!(states(&core), ["a c1 here", "b c1 waiting"], "each source downloads one chapter at a time, in order");
    let both = block_on(async { futures_util::future::join(core.run_pending_work(IDEAL_CONDITIONS), core.run_pending_work(IDEAL_CONDITIONS)).await });
    assert!(both.0.unwrap().has_more_work && both.1.unwrap().has_more_work);
    core.remove_downloads(None, None, vec![]).unwrap();
    run_all_jobs(&core);
    assert!(states(&core).is_empty());
    assert_eq!(fs::read_dir(dir.path().join("downloads")).unwrap().count(), 0);
}

#[test]
fn chapter_list_merges_all_sources() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[5.0, 4.0, 2.0]);
    mock.set_chapters("2", &[7.0, 6.0, 5.0, 3.0]);
    let id = core.search_source(SourceBackend::Device, "1".into(), "a".into(), 1);
    block_on(id).unwrap();
    let series = "d:1:/m".to_owned();
    core.set_tracking(BUILT_IN.into(), item(&series), Some(serde_json::from_value(json!({ "status": "reading", "chapter": "2" })).unwrap())).unwrap();
    core.link_source(BUILT_IN.into(), series.clone(), link("2")).unwrap();
    core.link_source(BUILT_IN.into(), series.clone(), link("1")).unwrap();
    let list = |core: &Vendetta| {
        let all = block_on(core.fetch_chapters(BUILT_IN.into(), series.clone(), "en".into())).unwrap();
        all.into_iter().map(|c| format!("{}{}{}", c.number.unwrap(), c.uploads.iter().filter_map(|u| u.source.clone()).collect::<String>(), if c.is_unavailable { "!" } else { "" })).collect::<Vec<_>>()
    };
    assert_eq!(list(&core), ["7S2", "6S2", "5", "4", "3S2", "2"]);
    let entry = core.library(BUILT_IN.into()).unwrap().remove(0);
    assert_eq!(entry.item.chapter.as_deref(), Some("7"), "the second source adds the newer chapters");

    // A downloaded chapter stays in the list when its source removes it.
    core.download_chapters(BUILT_IN.into(), item(&series), vec![chapter(4)]).unwrap();
    run_all_jobs(&core);
    mock.set_chapters("1", &[5.0, 2.0]);
    core.store.db().execute("UPDATE release_lists SET checked_at = 0", []).unwrap();
    assert_eq!(list(&core), ["7S2", "6S2", "5", "4!", "3S2", "2"]);
    let all = block_on(core.fetch_chapters(BUILT_IN.into(), series.clone(), "en".into())).unwrap();
    let origins = core.chapter_list(BUILT_IN.into(), series.clone(), all, ChapterListOptions::default()).unwrap().items.into_iter().map(|c| c.groups.unwrap_or_default());
    assert_eq!(origins.collect::<Vec<_>>(), ["S2", "S2", "", "Only on this device", "S2", ""]);
    core.clear_cache().unwrap();
    let kept = core.cached_chapters(BUILT_IN.into(), series.clone(), "en".into()).unwrap();
    assert_eq!(kept.value.len(), 6, "chapter lists are kept longer than cached pages");
}

#[test]
fn library_update_continues_when_a_source_fails() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    for source in ["1", "2"] {
        mock.set_chapters(source, &[3.0]);
        for n in 0..5 {
            let series = format!("d:{source}:/m{n}");
            core.set_tracking(BUILT_IN.into(), item(&series), Some(serde_json::from_value(json!({ "status": "reading", "chapter": "2" })).unwrap())).unwrap();
        }
    }
    mock.set_error("1", Some(UNREACHABLE));
    block_on(core.update_chapters_of_series(true)).unwrap();
    let asked = mock.take_requests();
    assert_eq!(asked.matches("chapters2").count(), 5);
    assert!(asked.matches("chapters1").count() <= 3, "only requests that were already running: {asked}");
    let new = core.library(BUILT_IN.into()).unwrap().into_iter().filter(|e| e.item.chapter.as_deref() == Some("3")).count();
    assert_eq!(new, 5);

    let problems = || core.refresh_problems(BUILT_IN.into()).unwrap();
    let named: Vec<_> = problems().into_iter().map(|p| (p.source_name, p.series.len())).collect();
    assert_eq!(named, [("1".to_owned(), 5)], "also those that weren't asked after it failed");
    assert!(!problems()[0].reason.is_empty());
    // Only the series of the first source are due again.
    block_on(core.update_chapters_of_series(true)).expect("the list says it, not an alert whenever the app opens");
    assert_eq!(problems().len(), 1);
    mock.set_error("1", None);
    block_on(core.update_chapters_of_series(true)).unwrap();
    assert!(problems().is_empty());
}

#[test]
fn certain_matches_are_linked_automatically() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let reading = |id: &str, chapter: &str| {
        core.set_tracking("t".into(), item(id), Some(serde_json::from_value(json!({ "status": "reading", "chapter": chapter })).unwrap())).unwrap();
    };
    mock.set_chapters("1", &[3.0, 1.0]);
    mock.set_chapters("2", &[12.0, 11.0]);
    mock.set_error("3", Some(UNREACHABLE));
    reading("a", "5");
    let links = |id: &str| core.source_links("t".into(), id.into()).unwrap().into_iter().map(|l| l.source_name).collect::<String>();
    let undo = block_on(core.link_matching_source("t".into(), "a".into(), vec!["The Tower".into()])).unwrap().unwrap();
    assert_eq!((undo.label().as_str(), links("a").as_str()), ("Linked to S2", "S2"));
    core.undo(undo).unwrap();
    assert_eq!(links("a"), "");

    let facts = |source: &str| block_on(core.fetch_source_summary("t".into(), "a".into(), link(source))).unwrap();
    assert_eq!((facts("1").text.as_str(), facts("1").is_missing_chapters, facts("2").is_missing_chapters), ("Has up to chapter 3 · 1 missing", true, false));

    reading("far", "99");
    assert_eq!(core.source_search_status("t".into()).unwrap().unsearched_count, 2);
    assert_eq!(core.start_source_search("t".into()).unwrap(), 2);
    assert_eq!(core.source_search_status("t".into()).unwrap().pending_count, 2);
    block_on(async { while core.run_pending_work(DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS }).await.unwrap().has_more_work {} });
    let found = core.source_search_status("t".into()).unwrap();
    let rows = |all: &[SearchedSeries]| all.iter().map(|s| format!("{} {}", s.item.id, s.text)).collect::<Vec<_>>();
    assert_eq!((rows(&found.found), rows(&found.ambiguous), found.unsearched_count, found.pending_count), (vec!["a S2".to_owned()], vec!["far Read up to chapter 99".to_owned()], 0, 0));
    core.end_source_search("t".into()).unwrap();
    assert_eq!((core.source_search_status("t".into()).unwrap().unsearched_count, links("a").as_str()), (1, "S2"));

    let turned_off = AppOptions { links_sources_automatically: false, ..core.app_options().unwrap() };
    core.set_app_options(turned_off).unwrap();
    assert!(block_on(core.link_matching_source("t".into(), "far".into(), vec![])).unwrap().is_none());
}

#[test]
fn gone_pages_are_replaced_at_the_same_source() {
    const NOT_FOUND: CoreError = CoreError::Source { fault: SourceFault::NotFound, failed_source: None, reason: None };
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    for source in ["1", "2", "3"] {
        mock.set_chapters(source, &[12.0, 11.0]);
    }
    let at = |source: &str, page: &str| SourceLink { manga: page.into(), detail: Some(json!({ "url": page }).to_string()), ..link(source) };
    let links = |tracker: &str, id: &str| core.source_links(tracker.into(), id.into()).unwrap().into_iter().map(|l| format!("{}{}", l.source, l.manga)).collect::<Vec<_>>();
    let fetch = |id: &str| block_on(core.fetch_chapter_lists_of("t", id, &core.source_links("t".into(), id.into()).unwrap()));
    let reading = |tracker: &str, id: &str, chapter: &str| {
        core.set_tracking(tracker.into(), item(id), Some(serde_json::from_value(json!({ "status": "reading", "chapter": chapter })).unwrap())).unwrap();
    };
    mock.gone_pages.lock().unwrap().insert("/old".into(), Some(NOT_FOUND));
    reading("t", "a", "5");
    core.link_source("t".into(), "a".into(), link("2")).unwrap();
    core.link_source("t".into(), "a".into(), at("1", "/old")).unwrap();
    assert_eq!(fetch("a").unwrap()[0].1.len(), 2);
    assert_eq!(links("t", "a"), ["1/m", "2/m"]);
    // The user knows better.
    core.undo_change(core.recent_changes().unwrap()[0].id).unwrap();
    assert_eq!(links("t", "a"), ["1/old", "2/m"]);
    assert_eq!(fetch("a").unwrap().iter().map(|l| l.1.len()).collect::<Vec<_>>(), [0, 2]);
    assert_eq!(links("t", "a"), ["1/old", "2/m"], "what was undone isn't done again");

    // The result has fewer chapters than were read, so it is another series.
    reading("t", "b", "40");
    core.link_source("t".into(), "b".into(), at("2", "/old")).unwrap();
    assert!(fetch("b").is_err());
    assert_eq!(links("t", "b"), ["2/old"]);

    // Some sites show an empty page instead.
    core.link_source("t".into(), "c".into(), at("3", "/other")).unwrap();
    assert_eq!(fetch("c").unwrap()[0].1.len(), 2);
    mock.gone_pages.lock().unwrap().insert("/other".into(), None);
    core.store.backdate_cache(86_400);
    assert_eq!(fetch("c").unwrap()[0].1.len(), 2);
    assert_eq!(links("t", "c"), ["3/m"]);

    // A series from a source keeps its id. The page and the downloads work again as well.
    let id = "d:3:/old";
    assert!(block_on(core.fetch_series(BUILT_IN.into(), id.into())).is_err(), "it isn't in the library");
    reading(BUILT_IN, id, "5");
    assert_eq!(block_on(core.fetch_series(BUILT_IN.into(), id.into())).unwrap().info.id, id);
    assert_eq!(links(BUILT_IN, id), ["3/m"]);
    core.link_source("t".into(), "d".into(), at("2", "/old")).unwrap();
    core.download_chapters("t".into(), item("d"), vec![chapter(11)]).unwrap();
    run_all_jobs(&core);
    assert_eq!((states(&core), links("t", "d")), (vec!["d c11 here".to_owned()], vec!["2/m".to_owned()]));
}

#[test]
fn pending_downloads_survive_the_jobs_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vendetta.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    let before = store::MIGRATIONS.iter().position(|m| m.contains("CREATE TABLE jobs")).unwrap();
    store::MIGRATIONS[..before].iter().for_each(|m| db.execute_batch(m).unwrap());
    db.pragma_update(None, "user_version", before as i64).unwrap();
    let old = |n: u32, more: Value| {
        let mut all = json!({ "tracker": "t", "item": { "id": "a", "title": "A" }, "chapter": { "id": format!("c{n}"), "name": n.to_string(), "number": n.to_string(), "uploads": [] }, "pages": 3, "size": 9, "is_done": false, "failure": null });
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        db.execute("INSERT INTO downloads (tracker, series, chapter, waits, download) VALUES ('t', 'a', ?1, ?2, ?3)", rusqlite::params![format!("c{n}"), all["is_done"] == false, all.to_string()]).unwrap();
    };
    old(1, json!({ "is_done": true }));
    old(2, json!({}));
    old(3, json!({ "failure": "No space left on device (os error 28)" }));
    drop(db);
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(Arc::new(MockHost::default()), config, None).unwrap();
    assert_eq!(states(&core), ["a c1 here", "a c2 waiting", "a c3 waiting"]);
}

#[test]
fn auto_downloads_keep_next_chapters_available() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let series = |source: &str| format!("d:{source}:/m");
    for source in ["1", "2", "3"] {
        mock.set_chapters(source, &[5.0, 4.0, 3.0, 2.0, 1.0]);
        let newest = SeriesItem { chapter: Some("5".into()), ..item(&series(source)) };
        core.set_tracking(BUILT_IN.into(), newest, Some(Tracking { status: TrackingStatus::Reading, chapter: Some("1".into()), ..Default::default() })).unwrap();
    }
    let ready = || core.queue_auto_downloads(BUILT_IN.into()).unwrap();
    core.set_app_options(AppOptions { shows_badge: true, ..core.app_options().unwrap() }).unwrap();
    assert!(core.should_check_in_background().unwrap(), "the badge needs it");
    core.set_app_options(AppOptions { shows_badge: false, ..core.app_options().unwrap() }).unwrap();
    let is_idle = || core.store.jobs(None).unwrap().is_empty();
    ready();
    assert!(is_idle() && !core.should_check_in_background().unwrap(), "no option needs it");
    core.set_app_options(AppOptions { auto_download: AutoDownload::Next3, ..core.app_options().unwrap() }).unwrap();
    core.set_series_options(BUILT_IN.into(), series("2"), SeriesOptions { auto_download: AutoDownload::Off, ..Default::default() }).unwrap();
    core.set_series_options(BUILT_IN.into(), series("3"), SeriesOptions { auto_download: AutoDownload::All, ..Default::default() }).unwrap();
    mock.set_error("3", Some(UNREACHABLE));
    ready();
    assert!(!is_idle() && core.should_check_in_background().unwrap());
    run_all_jobs(&core);
    let here = |source: &str| core.download_states(BUILT_IN.into(), series(source)).unwrap().len();
    assert_eq!((here("1"), here("2"), here("3")), (3, 0, 0), "an unreachable source doesn't block the others");
    mock.set_error("3", None);
    core.retry_sources().unwrap();
    run_all_jobs(&core);
    assert_eq!(here("3"), 4);
    mock.take_requests();
    ready();
    assert!(is_idle(), "all chapters are downloaded");
    assert_eq!(mock.take_requests(), "");

    core.download_series(BUILT_IN.into(), vec![series("2"), series("1")], AutoDownload::Next5).unwrap();
    run_all_jobs(&core);
    assert_eq!((here("2"), here("1")), (4, 4));
    let own = |source: &str| core.store.downloads(Some((BUILT_IN, &series(source)))).unwrap().into_iter().filter(|download| !download.is_automatic).count();
    assert_eq!((own("1"), own("3")), (4, 0), "automatic downloads now count as requested");
}

#[test]
fn missing_chapters_are_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[7.0, 6.0]);
    let (t, id) = (|| "t".to_owned(), || "a".to_owned());
    core.link_source(t(), id(), link("1")).unwrap();
    let says = |latest: &str| {
        let page: SeriesPage = serde_json::from_value(json!({ "info": { "id": "a", "title": "A", "latestChapter": latest }, "page": { "sections": [] } })).unwrap();
        core.cache_response("t", "series", ("a",), &json!(page)).unwrap();
        core.missing_in_sources_count(t(), id()).unwrap()
    };
    assert_eq!(says("10"), None, "the source has no chapter list yet");
    block_on(core.fetch_source_chapters(link("1"), true)).unwrap();
    assert_eq!((says("9"), says("10"), says("11.5")), (None, Some(3), Some(4)));
    core.set_series_options(t(), id(), SeriesOptions { acknowledged_missing_count: 4, ..Default::default() }).unwrap();
    // Changing another option doesn't reset the acknowledged count.
    core.set_series_options(t(), id(), SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
    assert_eq!((says("12"), says("14")), (None, Some(7)));
}

#[test]
fn parallel_workers_never_repeat_a_job() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &(1..=8).map(f64::from).collect::<Vec<_>>());
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), (1..=8).map(chapter).collect()).unwrap();
    assert!(run_step(&core, &IDEAL_CONDITIONS).did_work);
    let mut stale = core.store.jobs(None).unwrap().remove(0);
    let steps: usize = std::thread::scope(|s| {
        let workers = [(); 3].map(|_| s.spawn(|| std::iter::from_fn(|| Some(run_step(&core, &IDEAL_CONDITIONS)).filter(|s| s.has_more_work)).filter(|s| s.did_work).count()));
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    });
    assert_eq!(steps, 15, "waiting for other jobs doesn't count as a step");
    assert!(states(&core).len() == 8 && states(&core).iter().all(|s| s.ends_with("here")));
    assert_eq!(mock.take_requests().split(' ').filter(|a| *a == "page1").count(), 8 * 4);

    // Running an outdated copy of the job doesn't delete the finished download.
    block_on(core.fetch_next_pages(&mut stale, 3, &mut None)).unwrap();
    assert!(core.downloaded_chapter("t".into(), "a".into(), stale.key).unwrap().is_some());
}

#[test]
fn chapter_waits_for_its_only_source() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0, 1.0]);
    mock.set_chapters("2", &[1.0]);
    core.link_source("t".into(), "a".into(), link("2")).unwrap();
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1), chapter(2)]).unwrap();
    mock.set_error("1", Some(CoreError::Challenge { url: "https://site.example".into() }));
    run_all_jobs(&core);
    let waits = "a c2 waiting: Verification needed".to_owned();
    assert_eq!(states(&core), ["a c1 here".to_owned(), waits.clone()]);
    assert_eq!(mock.take_requests().matches("chapters1").count(), 1, "the source isn't asked again");
    let idle = run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!((idle.has_more_work, idle.waiting_reason.as_deref()), (false, Some("Verification needed")));
    assert_eq!(mock.take_requests(), "");
    // Without this source, no other one has the chapter.
    core.unlink_source("t".into(), "a".into(), link("1")).unwrap();
    run_all_jobs(&core);
    assert!(states(&core)[1].starts_with("a c2 failed: The sources don't have this chapter"));
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    mock.set_error("1", None);
    core.retry_sources().unwrap();
    run_all_jobs(&core);
    assert_eq!(states(&core)[1], "a c2 here");
}

#[test]
fn endless_rate_limits_end_in_failure() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    mock.set_error("1", Some(CoreError::RateLimited { retry_after: 1 }));
    let mut rests = vec![];
    while core.store.jobs(None).unwrap()[0].is_pending() {
        let (lane, rest) = match core.store.source_backoffs().unwrap().into_iter().next() {
            Some((lane, rest)) => (lane, Some(rest)),
            None => (String::new(), None),
        };
        if let Some(rest) = rest {
            rests.push(rest.until.unwrap() - store::now());
            core.store.back_off(&lane, &store::SourceBackoff { until: Some(0), ..rest }).unwrap();
        }
        run_step(&core, &IDEAL_CONDITIONS);
    }
    assert!(rests.len() == 7 && rests[0] <= 5 && rests[2] <= 15 && rests[6] > 3600, "{rests:?}");
    assert!(states(&core)[0].starts_with("a c1 failed"));
}

#[test]
fn auto_downloads_respect_download_conditions() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let series = || "d:1:/m".to_owned();
    mock.set_chapters("1", &[3.0, 2.0, 1.0]);
    core.set_tracking(BUILT_IN.into(), item(&series()), Some(Tracking { status: TrackingStatus::Reading, chapter: Some("1".into()), ..Default::default() })).unwrap();
    core.download_series(BUILT_IN.into(), vec![series()], AutoDownload::Next5).unwrap();
    core.set_downloads_paused(true).unwrap();
    assert!(!run_step(&core, &IDEAL_CONDITIONS).has_more_work);
    core.set_downloads_paused(false).unwrap();
    assert_eq!(run_step(&core, &DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS }).waiting_reason.as_deref(), Some("Waiting for Wi-Fi"));
    assert_eq!(mock.take_requests(), "");
    let rows = |core: &Vendetta| core.downloads().unwrap().into_iter().map(|d| format!("{} {}", d.item.title, d.name)).collect::<Vec<_>>();
    assert_eq!(rows(&core), ["The Tower Next 5"], "one entry until the chapters are known");
    run_all_jobs(&core);
    assert_eq!(rows(&core), ["The Tower Chapter 2", "The Tower Chapter 3"]);
    core.remove_downloads(None, None, vec![]).unwrap();
    core.download_series(BUILT_IN.into(), vec![series()], AutoDownload::Next5).unwrap();
    let key = core.downloads().unwrap().remove(0).chapter;
    core.remove_downloads(Some(BUILT_IN.into()), Some(series()), vec![key]).unwrap();
    assert!(core.store.jobs(None).unwrap().is_empty());

    // Changing the setting adds the jobs at once.
    core.change_setting("downloadsReady".into(), FormValue::Text { text: "next3".into() }, None).unwrap();
    assert_eq!(core.store.jobs(None).unwrap().len(), 1);
}

#[test]
fn requested_downloads_show_tracker_errors() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[3.0]);
    // This tracker doesn't exist, so its page can't be loaded.
    core.set_tracking("t".into(), item("a"), Some(Tracking { status: TrackingStatus::Reading, ..Default::default() })).unwrap();
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_series("t".into(), vec!["a".into()], AutoDownload::Next3).unwrap();
    core.set_app_options(AppOptions { auto_download: AutoDownload::Next3, ..core.app_options().unwrap() }).unwrap();
    core.queue_auto_downloads("t".into()).unwrap();
    assert_eq!((core.store.jobs(None).unwrap().len(), states(&core).len()), (2, 1), "only the requested one is listed");
    run_all_jobs(&core);
    assert!(states(&core)[0].contains(" failed: "), "{:?}", states(&core));
    assert_eq!(core.store.jobs(None).unwrap().len(), 1);
    assert!(core.store.source_backoffs().unwrap().keys().all(|lane| lane == "tracker t"), "only the tracker failed");
}

#[test]
fn exported_chapters_can_be_imported() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    let named = Chapter { title: Some("Rain & <Wind>".into()), ..chapter(2) };
    core.download_chapters("t".into(), item("a"), vec![named, chapter(1)]).unwrap();
    run_all_jobs(&core);
    let out = tempfile::tempdir().unwrap();
    let save = |chapter: &str| core.save_chapter("t".into(), "a".into(), chapter.into(), out.path().to_string_lossy().into());
    assert_eq!((save("c2").unwrap().as_str(), save("c2").unwrap().as_str()), ("The Tower c002 - Rain & Wind.cbz", "The Tower c002 - Rain & Wind.cbz"));
    assert!(save("c3").is_err());
    let others = tempfile::tempdir().unwrap();
    let twin = Chapter { id: "c2b".into(), title: Some("Rain & <Wind>".into()), ..chapter(2) };
    core.download_chapters("t".into(), item("a"), vec![twin]).unwrap();
    run_all_jobs(&core);
    assert_eq!(core.save_chapter("t".into(), "a".into(), "c2b".into(), others.path().to_string_lossy().into()).unwrap(), "The Tower c002 - Rain & Wind (2).cbz");
    let files: Vec<_> = fs::read_dir(out.path()).unwrap().flatten().map(|f| f.path().to_string_lossy().into_owned()).collect();
    assert_eq!(files.len(), 1);
    assert_eq!(core.add_file(PickedFile { path: files[0].clone(), name: "a.cbz".into(), folders: vec![], is_temporary_copy: false }).unwrap().added_chapter_count, 1);
    let own = core.local_files().unwrap().remove(0);
    assert_eq!((own.title.as_str(), own.chapters[0].name.as_str()), ("The Tower", "Ch.2 - Rain & <Wind>"));
    let own = SourceLink { backend: SourceBackend::LocalFiles, source: "files".into(), manga: own.id, ..link("1") };
    let chapter = block_on(core.fetch_source_chapters(own.clone(), false)).unwrap().remove(0);
    let pages = block_on(core.fetch_chapter_pages(own, chapter)).unwrap();
    assert_eq!((pages.len(), block_on(core.fetch_extension_image(pages[3].clone(), true)).unwrap()), (4, b"picture 3".to_vec()));
}

#[test]
fn interrupted_downloads_return_to_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    let add = |n: u32| core.download_chapters("t".into(), item("a"), vec![chapter(n)]).unwrap();
    add(1);
    run_step(&core, &IDEAL_CONDITIONS);
    assert_eq!(states(&core), ["a c1 loading"], "between two steps");
    run_step(&core, &DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS });
    assert_eq!(states(&core), ["a c1 waiting"]);
    core.cancel_downloads().unwrap();
    add(2);
    run_step(&core, &IDEAL_CONDITIONS);
    core.cancel_downloads().unwrap();
    add(2);
    core.set_downloads_paused(true).unwrap();
    assert_eq!(states(&core), ["a c2 waiting"], "this is a new download");
}

#[test]
fn source_search_retries_when_no_source_responded() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    for id in ["a", "b"] {
        core.set_tracking("t".into(), item(id), Some(serde_json::from_value(json!({ "status": "reading", "chapter": "1" })).unwrap())).unwrap();
    }
    ["1", "2", "3"].into_iter().for_each(|s| mock.set_error(s, Some(UNREACHABLE)));
    core.start_source_search("t".into()).unwrap();
    run_all_jobs(&core);
    let search = |core: &Vendetta| { let s = core.source_search_status("t".into()).unwrap(); (s.pending_count, s.found.len(), s.ambiguous.len(), s.unsearched_count) };
    assert_eq!(search(&core), (2, 0, 0, 0), "not searched yet");
    assert_eq!(mock.take_requests().matches("search").count(), 3, "unreachable sources aren't asked again for the second series");
    ["1", "2", "3"].into_iter().for_each(|s| mock.set_error(s, None));
    core.retry_sources().unwrap();
    run_all_jobs(&core);
    assert_eq!(search(&core), (0, 0, 2, 0));
    // The search can be started again by hand once there are results.
    mock.set_chapters("2", &[5.0]);
    core.store.db().execute("UPDATE release_lists SET checked_at = 0", []).unwrap();
    assert_eq!(core.start_source_search("t".into()).unwrap(), 2);
    let linked = std::iter::from_fn(|| Some(run_step(&core, &IDEAL_CONDITIONS)).filter(|s| s.has_more_work)).filter(|s| s.has_linked_source).count();
    assert_eq!((search(&core), linked), ((0, 2, 0, 0), 2));
}

#[test]
fn mobile_data_is_allowed_once() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    let metered = DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS };
    let add = |n: u32| core.download_chapters("t".into(), item("a"), vec![chapter(n)]).unwrap();
    let finish = || std::iter::from_fn(|| Some(run_step(&core, &metered)).filter(|s| s.has_more_work)).count();
    add(1);
    let waits = run_step(&core, &metered);
    assert!(waits.needs_mobile_data_permission && !waits.has_more_work);
    core.allow_mobile_data_once().unwrap();
    assert!(finish() > 0);
    assert_eq!(states(&core), ["a c1 here"]);
    add(2);
    assert!(run_step(&core, &metered).needs_mobile_data_permission, "the permission was only for the earlier downloads");
    core.set_downloads_paused(true).unwrap();
    assert!(!run_step(&core, &metered).needs_mobile_data_permission);
    core.set_downloads_paused(false).unwrap();
    core.allow_mobile_data_once().unwrap();
    core.cancel_downloads().unwrap();
    add(2);
    assert!(run_step(&core, &metered).needs_mobile_data_permission);
}

#[test]
fn partial_downloads_open_offline() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    let opens = |links| block_on(core.open_chapter("t".into(), "a".into(), chapter(1), links, None, false));
    // The source fails after the first page.
    run_step(&core, &DeviceConditions { is_reading: true, ..IDEAL_CONDITIONS });
    mock.set_error("1", Some(CoreError::Network { reason: "x".into(), is_offline: true }));
    let Ok(OpenedChapter::Partial { files, .. }) = opens(vec![link("1")]) else { panic!() };
    assert_eq!(files.iter().map(|f| std::path::Path::new(f).exists()).collect::<Vec<_>>(), [true, false, false, false], "one page at a time while a chapter is open");
    mock.set_error("1", None);
    assert!(matches!(opens(vec![link("1")]), Ok(OpenedChapter::Found { .. })));
}

#[test]
fn requesting_a_running_auto_download_makes_it_permanent() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[3.0, 2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.set_app_options(AppOptions { download_ahead_count: 3, ..core.app_options().unwrap() }).unwrap();
    core.download_ahead("t".into(), item("a"), (1..=3).rev().map(chapter).collect(), "c1".into()).unwrap();
    let known = core.store.jobs(None).unwrap();
    assert!(known.len() == 2 && known.iter().all(|j| j.parse_data::<crate::downloads::DownloadRecord>().unwrap().is_automatic));
    core.download_chapters("t".into(), item("a"), vec![chapter(2), chapter(3)]).unwrap();
    // Saving an outdated copy of the job doesn't undo this.
    core.store.save_job(&known[0]).unwrap();
    assert!(!core.store.jobs(None).unwrap()[0].parse_data::<crate::downloads::DownloadRecord>().unwrap().is_automatic);
    core.store.finish_download(known[1].id, &known[1].parse_data().unwrap()).unwrap();
    assert!(core.store.downloads(None).unwrap().iter().all(|download| !download.is_automatic));
}

#[test]
fn unreachable_server_does_not_hide_download_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (core, _) = open(&dir);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    let place = json!({ "page": 1, "pages": 2, "finished": false, "at": 1 });
    let told = json!({ "link": SourceLink { backend: SourceBackend::MediaServer, source: "kavita".into(), ..link("1") }, "source": { "id": "c1", "name": "", "number": null, "volume": null, "group": null, "released_at": null }, "place": place });
    core.store.replace_job(store::JobKind::ReportProgress, &store::NewJob::new("t", "b", "c1", &told).unwrap()).unwrap();
    core.store.back_off("komga kavita", &store::SourceBackoff { attempts: 1, until: Some(store::now() + 600), error: UNREACHABLE }).unwrap();
    let metered = DeviceConditions { is_metered: true, ..IDEAL_CONDITIONS };
    assert_eq!((run_step(&core, &metered).waiting_reason, run_step(&core, &metered).retry_after_seconds.is_some()), (None, true));
    core.download_chapters("t".into(), item("a"), vec![chapter(1)]).unwrap();
    let waits = run_step(&core, &metered);
    assert_eq!((waits.waiting_reason.as_deref(), waits.needs_mobile_data_permission, waits.retry_after_seconds.is_some()), (Some("Waiting for Wi-Fi"), true, true));
}

#[test]
fn automatic_downloads_are_removed_after_reading() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[5.0, 4.0, 3.0, 2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.set_app_options(AppOptions { download_ahead_count: 3, ..core.app_options().unwrap() }).unwrap();
    core.download_ahead("t".into(), item("a"), (1..=5).rev().map(chapter).collect(), "c1".into()).unwrap();
    // Requesting an automatic download that is already queued makes it permanent.
    core.download_chapters("t".into(), item("a"), vec![chapter(3), chapter(1)]).unwrap();
    run_all_jobs(&core);
    let here = || core.downloads().unwrap().into_iter().map(|d| d.chapter).collect::<Vec<_>>();
    let read = |n: u32| {
        core.store.record_reading("t", &item("a"), &ChapterProgress { chapter: format!("c{n}"), name: String::new(), page: 3, page_offset: 0.0, page_count: 4, is_finished: true, read_at: n.into() }, 1).unwrap();
        core.clean_up_after_reading("t".into(), "a".into()).unwrap();
    };
    [1, 2].into_iter().for_each(read);
    assert_eq!(here(), ["c2", "c3", "c4", "c1"], "the last chapter read stays");
    [3, 4].into_iter().for_each(read);
    assert_eq!(here(), ["c3", "c4", "c1"]);
}

/// Nobody looks at a queue while it runs. Downloads shows the checks that it waits for.
#[test]
fn jobs_never_show_site_checks() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[3.0, 2.0, 1.0]);
    core.link_source("t".into(), "a".into(), link("1")).unwrap();
    core.set_app_options(AppOptions { download_ahead_count: 1, ..core.app_options().unwrap() }).unwrap();
    core.download_ahead("t".into(), item("a"), (1..=3).rev().map(chapter).collect(), "c1".into()).unwrap();
    core.download_chapters("t".into(), item("a"), vec![chapter(3)]).unwrap();
    run_all_jobs(&core);
    assert_eq!(core.downloads().unwrap().len(), 2);
    assert_eq!(mock.take_marked_requests(), "chapters1 page1 pages1");
}

#[test]
fn only_what_the_user_waits_for_may_show_site_checks() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let t = || BUILT_IN.to_owned();
    let series = || "d:1:/m".to_owned();
    for source in ["1", "2"] {
        mock.set_chapters(source, &[3.0, 2.0, 1.0]);
    }
    let reading = Some(serde_json::from_value(json!({ "status": "reading", "chapter": "1" })).unwrap());
    core.set_tracking(t(), item(&series()), reading).unwrap();
    core.link_source(t(), series(), link("2")).unwrap();
    let source = |id: &str| HashMap::from([("source".to_owned(), FilterValue::Select { value: id.into() })]);
    let page = |id: &str, params: &[(&str, &str)]| PageRef { id: id.into(), title: None, params: params.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() };
    block_on(async {
        // What starts by itself.
        core.fetch_section(t(), page("home", &[]), "d:1".into(), HashMap::new(), None).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "popular1", "a row of the first page");
        core.sync(t(), true).await.unwrap();
        core.update_chapters_of_series(true).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "chapters1 chapters2", "a refresh");
        core.search(t(), String::new(), HashMap::new(), None).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "popular1 popular2 popular3", "what the search lists before anything is typed");
        core.link_matching_source("t".into(), "b".into(), vec!["The Tower".into()]).await.unwrap();
        assert!(!mock.take_marked_requests().contains('!'), "looks for a source by itself");
        core.preload_chapter(t(), series(), chapter(2), vec![link("1")], false).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "pages1", "nobody has opened it yet");

        // What the user opens.
        core.fetch_section(t(), page("source", &[("source", "d:1")]), "list".into(), HashMap::new(), None).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "popular1!", "the page of a source");
        core.search(t(), "tower".into(), source("d:1"), None).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "search1!", "one source");
        core.search(t(), "tower".into(), HashMap::new(), None).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "search1 search2 search3", "goes on without a source that wants a check");
        core.open_chapter(t(), series(), chapter(2), vec![link("1")], None, false).await.unwrap();
        assert_eq!(mock.take_marked_requests(), "pages1!");
        for (path, expected) in [("page", "page1"), ("cover", "cover1")] {
            let details = if path == "page" { json!({ "image": "https://x/1" }).to_string() } else { "/a".into() };
            let address = url::Url::parse_with_params(&format!("extension://1/{path}"), [("of", details)]).unwrap();
            for is_awaited in [true, false] {
                core.fetch_extension_image(address.to_string(), is_awaited).await.unwrap();
                assert_eq!(mock.take_marked_requests(), if is_awaited { format!("{expected}!") } else { expected.into() });
            }
        }
    });

    // Nothing is stored here yet.
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    mock.set_chapters("1", &[3.0, 2.0, 1.0]);
    core.link_source(t(), series(), link("2")).unwrap();
    block_on(core.fetch_chapters(t(), series(), "en".into())).unwrap();
    assert_eq!(mock.take_marked_requests(), "chapters1 chapters2!", "the other source only fills gaps of the one that was linked last");
}

#[test]
fn a_search_names_the_sources_that_want_a_check() {
    let dir = tempfile::tempdir().unwrap();
    let (core, mock) = open(&dir);
    let check = |source: &str| CoreError::Challenge { url: format!("https://{source}.example/") };
    let search = || block_on(core.search(BUILT_IN.into(), "tower".into(), HashMap::new(), None));
    assert_eq!(search().unwrap().wanted_check, None);
    mock.set_error("1", Some(check("1")));
    mock.set_error("3", Some(UNREACHABLE));
    let found = search().unwrap();
    assert_eq!((found.items.len(), found.note.as_deref()), (1, Some("Couldn't search S3")));
    assert_eq!(found.wanted_check, Some(WantedCheck { sources: vec!["S1".into()], url: "https://1.example/".into() }));
    mock.set_error("2", Some(check("2")));
    assert_eq!(search(), Err(check("1")), "without any results, the check is what helps, whatever else failed");

    let one = |name: &str| Some(WantedCheck { sources: vec![name.into()], url: name.to_lowercase() });
    let both = WantedCheck::join(WantedCheck::join(one("A"), one("B")), one("A")).unwrap();
    assert_eq!((both.sources, both.url.as_str()), (vec!["A".to_owned(), "B".into()], "a"));
    assert_eq!((WantedCheck::join(None, one("A")), WantedCheck::join(one("A"), None)), (one("A"), one("A")));
}
