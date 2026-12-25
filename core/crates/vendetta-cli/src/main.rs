//! Runs a tracker plugin on this computer and prints what the app would receive.
//!
//!     vendetta-cli REPOSITORY TRACKER page home
//!     vendetta-cli REPOSITORY TRACKER section home popular range=30
//!     vendetta-cli REPOSITORY TRACKER section "ranking?type=trending" ranking cursor=2
//!     vendetta-cli REPOSITORY TRACKER search "solo" '{"status":{"type":"select","value":"2"}}'
//!     vendetta-cli REPOSITORY TRACKER filters | series ID | covers ID | chapters ID LANGUAGE | check
//!     vendetta-cli REPOSITORY TRACKER demo FILE    writes a backup with a made-up library, to try the apps with
//!     vendetta-cli REPOSITORY TRACKER import backup.tachibk      what another app's series would become
//!     vendetta-cli read SERVER                     lists the server's reading sources
//!     vendetta-cli read SERVER SOURCE              lists the source's settings and saves each unchanged
//!     vendetta-cli read SERVER SOURCE "solo"       goes from searching to a page image
//!     vendetta-cli device INDEX EXTENSION [SOURCE ["solo"]]    the same without a server
//!     vendetta-cli device INDEX EXTENSION browse [TITLE]           the app without a tracker, from the first page to a chapter
//!
//! The last two need VENDETTA_HOST, a program that runs `vendetta.Host` from runtime/out in the folder it is given.
//! Extensions are other people's code, so let that program keep them away from your files.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use vendetta_core::*;

fn problem(e: impl std::fmt::Display) -> CoreError {
    CoreError::Plugin { reason: e.to_string() }
}

/// Runs extensions in a Java program beside this one, one request at a time.
struct Host(Mutex<(Child, ChildStdin, BufReader<ChildStdout>)>);

impl Host {
    fn start(folder: &std::path::Path) -> Result<Arc<dyn ExtensionRuntime>> {
        let program = std::env::var("VENDETTA_HOST").map_err(|_| problem("set VENDETTA_HOST first"))?;
        let mut child = Command::new(program).arg(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(problem)?;
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Ok(Arc::new(Self(Mutex::new((child, input, output)))))
    }
}

#[async_trait::async_trait]
impl ExtensionRuntime for Host {
    async fn call(&self, request: String) -> Result<Vec<u8>> {
        let t = Instant::now();
        let mut host = self.0.lock().unwrap();
        writeln!(host.1, "{request}").map_err(problem)?;
        let mut line = String::new();
        while !line.starts_with("BODY ") && !line.starts_with("FAILED ") {
            line.clear();
            if host.2.read_line(&mut line).map_err(problem)? == 0 {
                return Err(problem("the host ended"));
            }
        }
        eprintln!("{} {:?}", request.chars().take(160).collect::<String>(), t.elapsed());
        match line.trim_end().split_once(' ') {
            Some(("BODY", body)) => BASE64_STANDARD.decode(body).map_err(problem),
            _ => Err(problem(line)),
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.get_mut().unwrap().0.kill();
    }
}

struct Desktop;

#[async_trait::async_trait]
impl Platform for Desktop {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        let t = Instant::now();
        let failed = |e: &dyn std::fmt::Display| CoreError::Network { reason: e.to_string(), offline: false };
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(if r.allowed_hosts == ["*"] { 5 } else { 0 }).build().into();
        let mut request = ureq::http::Request::builder().method(r.method.as_str()).uri(&r.url);
        for (k, v) in &r.headers {
            request = request.header(k, v);
        }
        let request = request.header("user-agent", "Vendetta/0.1.0 (Linux)").body(r.body.unwrap_or_default()).map_err(|e| failed(&e))?;
        let mut response = agent.run(request).map_err(|e| failed(&e))?;
        let headers = response
            .headers()
            .iter()
            .map(|(k, v)| (k.as_str().to_lowercase(), v.to_str().unwrap_or_default().to_owned()))
            .collect();
        let body = response.body_mut().with_config().limit(50 << 20).read_to_vec().map_err(|e| failed(&e))?;
        eprintln!("{} {} {} KB {:?}", response.status(), r.url, body.len() / 1024, t.elapsed());
        Ok(HttpResponse { status: response.status().as_u16(), headers, body })
    }
    async fn authorize(&self, _: String, _: String) -> Result<String> {
        Err(CoreError::Internal { reason: "vendetta-cli can't sign in".into() })
    }
    fn secret(&self, key: String) -> Option<String> {
        SECRETS.lock().unwrap().get(&key).cloned()
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<()> {
        let mut all = SECRETS.lock().unwrap();
        match value {
            Some(v) => drop(all.insert(key, v)),
            None => drop(all.remove(&key)),
        }
        Ok(())
    }
    fn log(&self, message: String) {
        eprintln!("plugin: {message}");
    }
}

/// Only for as long as this runs.
static SECRETS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let data = std::env::temp_dir().join(format!("vendetta-cli-{}", std::process::id()));
    let result = futures::executor::block_on(async {
        match args.as_slice() {
            ["komga", server, user, password, rest @ ..] => {
                let core = open(None, &data, None)?;
                core.connect_source_server(SourcePlace::Komga, server.to_string(), user.to_string(), password.to_string()).await?;
                read(&core, SourcePlace::Komga, rest).await
            }
            ["read", server, rest @ ..] => {
                let core = open(None, &data, None)?;
                core.connect_source_server(SourcePlace::Server, server.to_string(), String::new(), String::new()).await?;
                read(&core, SourcePlace::Server, rest).await
            }
            ["device", index, extension, rest @ ..] => {
                std::fs::create_dir_all(&data).map_err(problem)?;
                let core = open(None, &data, Some(Host::start(&data)?))?;
                core.add_extension_repository(SourcePlace::Device, index.to_string()).await?;
                let all = core.extensions(SourcePlace::Device, false).await?;
                println!("{} extensions", all.len());
                let one = all.into_iter().find(|e| e.name.eq_ignore_ascii_case(extension)).ok_or_else(|| problem("no such extension"))?;
                core.change_extension(SourcePlace::Device, one.id, ExtensionChange::Install).await?;
                if let ["browse", rest @ ..] = rest { browse(&core, rest.first().copied().unwrap_or("a")).await } else { read(&core, SourcePlace::Device, rest).await }
            }
            [repository, tracker, command, rest @ ..] => run(&*open(Some(repository), &data, None)?, tracker, command, rest).await,
            _ => {
                eprintln!("usage: vendetta-cli REPOSITORY TRACKER page|section|search|filters|series|covers|chapters|comments|check|demo ...");
                eprintln!("       vendetta-cli read SERVER [SOURCE [TITLE]]");
                eprintln!("       vendetta-cli komga SERVER USER PASSWORD [SOURCE [TITLE]]");
                std::process::exit(2);
            }
        }
    });
    let _ = std::fs::remove_dir_all(&data);
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Reads `ranking?type=trending`, for pages that other pages open.
fn page_ref(page: &str) -> PageRef {
    let (id, params) = page.split_once('?').unwrap_or((page, ""));
    let params = params.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into()));
    PageRef { id: id.into(), title: None, params: params.collect() }
}

fn show(value: &impl std::fmt::Debug) {
    println!("{value:#?}");
}

fn open(repository: Option<&str>, data: &std::path::Path, host: Option<Arc<dyn ExtensionRuntime>>) -> Result<Arc<Vendetta>> {
    let config = Config {
        data_dir: data.to_string_lossy().into(),
        bundled_repository: repository.map(Into::into),
        locale: "en-US".into(),
        demo: std::env::var_os("DEMO").is_some(),
    };
    Vendetta::new(Arc::new(Desktop), config, host)
}

/// Goes through what the app does without a tracker, from the first page to a chapter.
async fn browse(core: &Vendetta, query: &str) -> Result<()> {
    let tracker = || "app.sources".to_owned();
    let home = page_ref("home");
    let page = core.page(tracker(), home.clone()).await?;
    println!("home: {:?}", page.sections.iter().map(|s| s.title.as_deref().unwrap_or(&s.id)).collect::<Vec<_>>());
    let rail = page.sections.into_iter().next_back().ok_or_else(|| problem("no sections"))?;
    let items = |c: Component| match c {
        Component::Series(s) => s.items,
        _ => vec![],
    };
    println!("rail: {} series", items(core.section(tracker(), home, rail.id, HashMap::new(), None).await?.component).len());
    let Some(Action::OpenPage { page: own }) = rail.see_all else { return Err(problem("the rail leads nowhere")) };
    for list in ["popular", "latest"] {
        let selected = HashMap::from([("list".to_owned(), list.to_owned())]);
        match core.section(tracker(), own.clone(), "list".into(), selected, None).await {
            Ok(c) => println!("{list}: {:?}, more: {:?}", items(c.component).iter().take(4).map(|i| i.title.clone()).collect::<Vec<_>>(), c.cursor),
            Err(e) => println!("{list}: {e}"),
        }
    }
    let chosen = HashMap::from([("source".to_owned(), FilterValue::Select { value: own.params["source"].clone() })]);
    for f in core.search_filters(tracker(), chosen).await? {
        println!("filter: {}", format!("{f:?}").chars().take(170).collect::<String>());
    }
    let found = core.search(tracker(), query.into(), HashMap::new(), None).await?.items;
    println!("search: {:?}", found.iter().take(5).map(|i| (&i.title, &i.subtitle)).collect::<Vec<_>>());
    let one = found.into_iter().next().ok_or_else(|| problem("nothing found"))?;
    let series = core.series(tracker(), one.id.clone()).await?;
    println!("series: {:#?}", series.info);
    for s in &series.page.sections {
        println!("  {}: {}", s.id, format!("{:?}", s.component).chars().take(400).collect::<String>());
    }
    let chapters = core.chapters(tracker(), one.id.clone(), "en".into()).await?;
    println!("chapters: {}, {:?}", chapters.len(), chapters.iter().take(4).map(|c| (&c.name, &c.subtitle, &c.released_at)).collect::<Vec<_>>());
    let next = core.continue_reading(tracker(), one.id).await?.ok_or_else(|| problem("nothing to read"))?;
    let OpenedChapter::Found { pages, .. } = core.open_chapter(tracker(), next.info.id, next.chapter.clone(), next.links, None, true).await? else { return Err(problem("the chapter wasn't found")) };
    println!("{}: {} pages", next.chapter.name, pages.len());
    Ok(())
}

/// Does what the app does between "Link Source" and the first page.
async fn read(core: &Vendetta, place: SourcePlace, rest: &[&str]) -> Result<()> {
    let sources = core.reading_sources(place).await?;
    let find = |id: &str| {
        let found = sources.iter().find(|s| s.id == id || s.name.eq_ignore_ascii_case(id));
        found.cloned().ok_or_else(|| CoreError::Plugin { reason: format!("there is no source {id}") })
    };
    match rest {
        [] => show(&sources),
        [source] => {
            let id = find(source)?.id;
            for s in core.source_settings(place, id.clone()).await? {
                show(&s);
                // Saves what is there already.
                let value = match s.kind {
                    SettingKind::Toggle { on } => SettingValue::Toggle { on },
                    SettingKind::Text { value, .. } => SettingValue::Text { value },
                    SettingKind::Choice { value, .. } => SettingValue::Text { value: value.unwrap_or_default() },
                    SettingKind::Choices { values, .. } => SettingValue::Choices { values },
                };
                core.change_source_setting(place, id.clone(), s.position, value).await?;
            }
        }
        [source, title, ..] => {
            let source = find(source)?;
            let found = core.suggest_source_manga(place, source.id.clone(), vec![title.to_string()]).await?;
            for m in found.iter().take(5) {
                println!("{} {}", m.id, m.title);
            }
            let manga = found.into_iter().next().ok_or(CoreError::Plugin { reason: "nothing found".into() })?;
            let link = SourceLink {
                place,
                source: source.id,
                source_name: source.name,
                manga: manga.id,
                title: manga.title,
                cover: manga.cover,
                detail: manga.detail,
            };
            let chapters = core.source_chapters(link.clone(), false).await?;
            println!("{} chapters", chapters.len());
            let Some(first) = chapters.last() else { return Ok(()) };
            println!("{first:?}");
            let pages = core.chapter_pages(link.clone(), first.clone()).await?;
            println!("{} pages, first {}", pages.len(), pages[0]);
            for address in [Some(&pages[0]), link.cover.as_ref()].into_iter().flatten().filter(|a| a.starts_with("extension:")) {
                println!("an image of {} KB", core.extension_image(address.clone()).await?.len() / 1024);
            }
        }
    }
    Ok(())
}

async fn run(core: &Vendetta, tracker: &str, command: &str, rest: &[&str]) -> Result<()> {
    core.set_mature_content(std::env::var("MATURE").is_ok())?;
    let installed = core.install_tracker(tracker.into(), None).await?;
    let id = || tracker.to_owned();
    match (command, rest) {
        ("page", [page]) => show(&core.page(id(), page_ref(page)).await?),
        ("section", [page, section, selected @ ..]) => {
            let mut selected: HashMap<String, String> =
                selected.iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
            let cursor = selected.remove("cursor");
            show(&core.section(id(), page_ref(page), section.to_string(), selected, cursor).await?)
        }
        ("filters", []) => show(&core.search_filters(id(), HashMap::new()).await?),
        ("series", [series]) => show(&core.series(id(), series.to_string()).await?),
        ("covers", [series]) => show(&core.covers(id(), series.to_string()).await?),
        ("chapters", [series, language]) => {
            for c in core.chapters(id(), series.to_string(), language.to_string()).await? {
                let groups: Vec<_> = c.uploads.iter().map(|u| u.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(" & ")).collect();
                println!("{:?} {:?} {:?} {:?} {groups:?} {:?}", c.volume, c.number, c.title, c.released_at, c.uploads[0].url);
            }
        }
        ("search", [query, filters @ ..]) => {
            let filters = filters.first().map_or(Ok(HashMap::new()), |f| serde_json::from_str(f));
            let filters = filters.map_err(|e| CoreError::Plugin { reason: e.to_string() })?;
            show(&core.search(id(), query.to_string(), filters, None).await?)
        }
        ("demo", [file]) => demo(core, tracker, file).await?,
        ("import", [backup]) => {
            let file = core.open_import(std::fs::read(backup).map_err(|e| CoreError::Plugin { reason: e.to_string() })?)?;
            println!("{:?}", file.summary());
            for row in file.series() {
                let m = core.match_import(id(), file.clone(), row.index).await?;
                let names: Vec<_> = m.candidates.iter().take(3).map(|c| c.title.as_str()).collect();
                println!("{} {} ({}) -> {names:?}", if m.is_certain { "=" } else { "?" }, row.title, row.detail);
            }
        }
        ("comments", [series, rest @ ..]) => {
            if core.comments_providers()?.is_empty() && let Some(p) = core.available_comments_providers()?.into_iter().next() {
                core.install_comments_provider(p.id, p.repository).await?;
            }
            let provider = core.comments_providers()?.into_iter().next().ok_or_else(|| problem("no plugin for comments"))?.id;
            let (page, section) = match rest.first() {
                Some(number) => {
                    let chapters = core.chapters(id(), series.to_string(), "en".into()).await?;
                    let chapter = chapters.iter().find(|c| c.number.as_deref() == Some(*number)).ok_or_else(|| problem("no such chapter"))?;
                    (chapter_comments(provider, series.to_string(), chapter), "app.comments".to_owned())
                }
                None => (page_ref("series"), format!("app.comments {series}")),
            };
            let SectionContent { component, cursor } = core.section(id(), page, section, HashMap::new(), rest.get(1).map(|c| c.to_string())).await?;
            let Component::Comments(CommentSet { items, heading, note, buttons, .. }) = component else { return Err(problem("no comments")) };
            println!("{heading:?} {note:?} {:?}, {} here, more: {cursor:?}", buttons.iter().map(|b| (&b.title, &b.action)).collect::<Vec<_>>(), items.len());
            for c in items.iter().take(5) {
                println!("{}{} ({:?}): {}", "  ".repeat(c.depth as usize), c.author, c.likes, c.text.chars().take(80).collect::<String>());
            }
        }
        ("check", []) => check(core, installed).await?,
        _ => return Err(CoreError::Plugin { reason: format!("don't know how to {command} {rest:?}") }),
    }
    Ok(())
}

/// The tracker's best known series with invented progress, so that the apps can be tried and compared without anyone's login.
async fn demo(core: &Vendetta, tracker: &str, file: &str) -> Result<()> {
    let id = || tracker.to_owned();
    let options = core.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking).ok_or_else(|| problem("it keeps no library"))?;
    let items = core.search(id(), String::new(), HashMap::new(), None).await?.items;
    let mut reading = vec![];
    for (i, item) in items.into_iter().take(30).enumerate() {
        let info = core.series(id(), item.id.clone()).await?.info;
        let latest = info.latest_chapter.and_then(|c| c.parse::<f64>().ok()).unwrap_or(0.0);
        let status = if i < 12 { TrackingStatus::Reading } else { options.statuses[i % options.statuses.len()] };
        let chapter = match status {
            TrackingStatus::Planned => None,
            TrackingStatus::Completed => Some(latest),
            _ => Some((latest * (i % 5) as f64 / 4.0).floor()),
        };
        let score = options.score.as_ref().filter(|_| i % 3 != 0).map(|s| s.min + ((i * 7 % 10) as f64 / 9.0 * (s.max - s.min) / s.step).round() * s.step);
        let tracking = Tracking { status, chapter: chapter.map(|c| c.to_string()), volume: None, score };
        let item = SeriesItem { chapter: Some(latest.to_string()), genres: info.genres, ..item };
        core.change_tracking(id(), vec![TrackingChange { item: item.clone(), tracking: Some(tracking) }])?;
        reading.push(item);
    }
    for (name, every) in [("Favourites", 3), ("Weekend", 7)] {
        core.add_category(id(), name.into())?;
        core.categorize(id(), name.into(), reading.iter().step_by(every).map(|i| i.id.clone()).collect(), true)?;
    }
    for item in reading.iter().take(6) {
        let chapters = core.chapters(id(), item.id.clone(), "en".into()).await?;
        for (n, c) in chapters.iter().rev().take(3).enumerate() {
            let place = Reading { chapter: c.id.clone(), name: c.name.clone(), page: if n == 2 { 4 } else { 19 }, offset: 0.0, pages: 20, finished: n < 2, read_at: 0 };
            core.record_reading(id(), item.clone(), place, 300)?;
        }
        if let Some(c) = chapters.first() {
            core.add_bookmark(id(), Bookmark { item: item.clone(), chapter: c.id.clone(), name: c.name.clone(), added_at: 0 })?;
        }
    }
    std::fs::write(file, core.make_backup()?).map_err(problem)
}

/// Loads every section of every tab, with every option, and reports empty ones and how long each took.
async fn check(core: &Vendetta, tracker: Tracker) -> Result<()> {
    for tab in &tracker.tabs {
        let opened = core.page(tracker.id.clone(), tab.page.clone()).await?;
        // Those that readers have to add first, too.
        let all = core.page_parts(tracker.id.clone(), tab.page.clone())?.into_iter().map(|p| p.id).collect();
        core.set_page_parts(tracker.id.clone(), tab.page.clone(), all)?;
        let page = core.cached_page(tracker.id.clone(), tab.page.clone()).map_or(opened, |p| p.value);
        core.reset_page(tracker.id.clone(), tab.page.clone())?;
        for section in &page.sections {
            let mut choices = vec![HashMap::new()];
            for s in &section.selectors {
                choices.extend(s.options.iter().map(|o| HashMap::from([(s.id.clone(), o.id.clone())])));
            }
            for selected in choices {
                let t = Instant::now();
                let content = match &section.component {
                    Some(c) => SectionContent { component: c.clone(), cursor: None },
                    None => {
                        core.section(tracker.id.clone(), tab.page.clone(), section.id.clone(), selected.clone(), None)
                            .await?
                    }
                };
                println!("{}/{} {selected:?}: {} in {:?}", tab.id, section.id, summary(&content), t.elapsed());
            }
        }
    }
    Ok(())
}

fn summary(content: &SectionContent) -> String {
    let more = if content.cursor.is_some() { ", more available" } else { "" };
    let series = |name: &str, items: &[SeriesItem]| {
        let covers = items.iter().filter(|i| i.cover.is_some()).count();
        let first = items.first().map_or("NOTHING", |i| i.title.as_str());
        format!("{name} of {}, {covers} covers, first: {first}{more}", items.len())
    };
    match &content.component {
        Component::Series(s) => series(&format!("{:?}", s.layout), &s.items),
        Component::Collections(c) => format!("{} collections{more}, first: {:?}", c.items.len(), c.items.first().map(|i| (&i.title, i.covers.len()))),
        Component::Comments(c) => format!("{} {:?}{more}", c.items.len(), c.layout),
        other => format!("{other:?}").chars().take(100).collect(),
    }
}
