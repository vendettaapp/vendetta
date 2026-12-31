//! Runs a tracker plugin on this computer and prints what the app would receive.
//!
//!     vendetta-cli REPOSITORY TRACKER page home
//!     vendetta-cli REPOSITORY TRACKER section home popular range=30
//!     vendetta-cli REPOSITORY TRACKER section "ranking?type=trending" ranking cursor=2
//!     vendetta-cli REPOSITORY TRACKER search "solo" '{"status":{"type":"select","value":"2"}}'
//!     vendetta-cli REPOSITORY TRACKER filters | series ID | covers ID | chapters ID LANGUAGE | check
//!     vendetta-cli REPOSITORY TRACKER demo FILE    writes a backup with a made-up library, to try the apps with
//!     vendetta-cli REPOSITORY TRACKER news "solo" ID      what notifications would say about a saved search and the sequels of a series
//!     vendetta-cli REPOSITORY TRACKER import backup.tachibk      what another app's series would become
//!     vendetta-cli read SERVER                     lists the server's reading sources
//!     vendetta-cli read SERVER SOURCE              lists the source's settings and saves each unchanged
//!     vendetta-cli read SERVER SOURCE "solo"       goes from searching to a page image
//!     vendetta-cli komga SERVER USER PASSWORD | kavita SERVER KEY [SOURCE ["solo"]]    the same for a server with own comics
//!     vendetta-cli komga SERVER USER PASSWORD every [images] [TITLE]    tries all lists and filters, lists the chapters of every or one series, and measures both
//!     vendetta-cli device INDEX EXTENSION [SOURCE ["solo"]]    the same without a server
//!     vendetta-cli device INDEX EXTENSION browse [TITLE]           the app without a tracker, from the first page to a chapter
//!
//! With VENDETTA_DATA, the data stays in that folder for the next run. Otherwise each run starts anew.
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
    async fn call(&self, request: String, _: bool) -> Result<Vec<u8>> {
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
        let failed = |e: &dyn std::fmt::Display| CoreError::Network { reason: e.to_string(), is_offline: false };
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
        let body = response.body_mut().with_config().limit(r.max_bytes).read_to_vec().map_err(|e| failed(&e))?;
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
    fn log(&self, level: LogLevel, area: LogArea, message: String) {
        // The core puts invisible marks around titles and private parts.
        eprintln!("{level:?} {area:?}: {}", message.replace(|c: char| c.is_control() && c != '\n' && c != '\t', ""));
    }
}

/// Only for as long as this runs.
static SECRETS: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let kept_data = std::env::var_os("VENDETTA_DATA").map(std::path::PathBuf::from);
    let data = kept_data.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("vendetta-cli-{}", std::process::id())));
    let result = futures::executor::block_on(async {
        match args.as_slice() {
            ["komga", server, user, password, rest @ ..] => {
                let core = open(None, &data, None)?;
                connect(&core, ServerKind::Komga, server, user, password).await?;
                read(&core, SourceBackend::MediaServer, rest).await
            }
            ["kavita", server, key, rest @ ..] => {
                let core = open(None, &data, None)?;
                connect(&core, ServerKind::Kavita, server, "", key).await?;
                read(&core, SourceBackend::MediaServer, rest).await
            }
            ["read", server, rest @ ..] => {
                let core = open(None, &data, None)?;
                connect(&core, ServerKind::Suwayomi, server, "", "").await?;
                read(&core, SourceBackend::Server, rest).await
            }
            ["device", index, extension, rest @ ..] => {
                std::fs::create_dir_all(&data).map_err(problem)?;
                let core = open(None, &data, Some(Host::start(&data)?))?;
                core.add_extension_repository(SourceBackend::Device, index.to_string()).await?;
                let all = core.extensions(SourceBackend::Device, false).await?;
                println!("{} extensions", all.len());
                let one = all.into_iter().find(|e| e.name.eq_ignore_ascii_case(extension)).ok_or_else(|| problem("no such extension"))?;
                core.change_extension(SourceBackend::Device, one.id, ExtensionChange::Install).await?;
                if let ["browse", rest @ ..] = rest { browse(&core, rest.first().copied().unwrap_or("a")).await } else { read(&core, SourceBackend::Device, rest).await }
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
    if kept_data.is_none() {
        let _ = std::fs::remove_dir_all(&data);
    }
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
    let core = Vendetta::new(Arc::new(Desktop), config, host)?;
    let in_a_day = std::time::UNIX_EPOCH.elapsed().map_or(0, |now| now.as_secs() as i64) + 24 * 3600;
    // Whoever writes a plugin wants to see what it prints.
    core.set_app_options(AppOptions { log_options: vec![LogOption::Sources], log_options_until: in_a_day, ..core.app_options()? })?;
    Ok(core)
}

/// Goes through what the app does without a tracker, from the first page to a chapter.
async fn browse(core: &Vendetta, query: &str) -> Result<()> {
    let tracker = || "app.sources".to_owned();
    let home = page_ref("home");
    let page = core.fetch_page(tracker(), home.clone()).await?;
    println!("home: {:?}", page.sections.iter().map(|s| s.title.as_deref().unwrap_or(&s.id)).collect::<Vec<_>>());
    let rail = page.sections.into_iter().next_back().ok_or_else(|| problem("no sections"))?;
    let items = |c: Component| match c {
        Component::Series(s) => s.items,
        _ => vec![],
    };
    println!("rail: {} series", items(core.fetch_section(tracker(), home, rail.id, HashMap::new(), None).await?.component).len());
    let Some(Action::OpenPage { page: own }) = rail.see_all else { return Err(problem("the rail leads nowhere")) };
    for list in ["popular", "latest"] {
        let selected = HashMap::from([("list".to_owned(), list.to_owned())]);
        match core.fetch_section(tracker(), own.clone(), "list".into(), selected, None).await {
            Ok(c) => println!("{list}: {:?}, more: {:?}", items(c.component).iter().take(4).map(|i| i.title.clone()).collect::<Vec<_>>(), c.cursor),
            Err(e) => println!("{list}: {e}"),
        }
    }
    let chosen = HashMap::from([("source".to_owned(), FilterValue::Select { value: own.params["source"].clone() })]);
    for f in core.fetch_search_filters(tracker(), chosen).await? {
        println!("filter: {}", format!("{f:?}").chars().take(170).collect::<String>());
    }
    let found = core.search(tracker(), query.into(), HashMap::new(), None).await?.items;
    println!("search: {:?}", found.iter().take(5).map(|i| (&i.title, &i.subtitle)).collect::<Vec<_>>());
    let one = found.into_iter().next().ok_or_else(|| problem("nothing found"))?;
    let series = core.fetch_series(tracker(), one.id.clone()).await?;
    println!("series: {:#?}", series.info);
    for s in &series.page.sections {
        println!("  {}: {}", s.id, format!("{:?}", s.component).chars().take(400).collect::<String>());
    }
    let chapters = core.fetch_chapters(tracker(), one.id.clone(), "en".into()).await?;
    println!("chapters: {}, {:?}", chapters.len(), chapters.iter().take(4).map(|c| (&c.name, &c.subtitle, &c.released_at)).collect::<Vec<_>>());
    let next = core.continue_reading(tracker(), one.id, None, false).await?.ok_or_else(|| problem("nothing to read"))?;
    let OpenedChapter::Found { pages, .. } = core.open_chapter(tracker(), next.info.id, next.chapter.clone(), next.links, None, false).await? else { return Err(problem("the chapter wasn't found")) };
    println!("{}: {} pages", next.chapter.name, pages.len());
    Ok(())
}

/// Goes through a whole server the way the app does: all lists to their end, all filters, all series, and with `images` every page of every chapter.
async fn every_series(core: &Vendetta, with_images: bool, title: Option<&str>) -> Result<()> {
    let tracker = || "app.sources".to_owned();
    let home = core.fetch_page(tracker(), page_ref("home")).await?;
    let rail = home.sections.into_iter().next_back().ok_or_else(|| problem("no sections"))?;
    let Some(Action::OpenPage { page }) = rail.see_all else { return Err(problem("the rail leads nowhere")) };
    let source = FilterValue::Select { value: page.params["source"].clone() };
    let mut every: Vec<SeriesItem> = vec![];
    for list in ["latest", "popular"] {
        let (start, mut cursor, mut found, mut requests) = (Instant::now(), None, vec![], 0);
        loop {
            let selected = HashMap::from([("list".to_owned(), list.to_owned())]);
            let content = core.fetch_section(tracker(), page.clone(), "list".into(), selected, cursor).await?;
            if let Component::Series(s) = content.component { found.extend(s.items) }
            (cursor, requests) = (content.cursor, requests + 1);
            if cursor.is_none() { break }
        }
        println!("{list}: {} series in {requests} requests, {:?}, first {:?}", found.len(), start.elapsed(), found.iter().take(3).map(|s| &s.title).collect::<Vec<_>>());
        every = found;
    }
    let chosen = HashMap::from([("source".to_owned(), source.clone())]);
    let count = |values: HashMap<String, FilterValue>| async move {
        let (mut cursor, mut found) = (None, vec![]);
        loop {
            let results = core.search(tracker(), String::new(), values.clone(), cursor).await?;
            found.extend(results.items.into_iter().map(|i| i.title));
            cursor = results.cursor;
            if cursor.is_none() || found.len() >= 200 { return Ok::<_, CoreError>(found) }
        }
    };
    for filter in core.fetch_search_filters(tracker(), chosen.clone()).await? {
        let choices = match filter {
            Filter::Select { id, title, options } if id != "source" => options.into_iter().map(|o| (id.clone(), format!("{title} = {}", o.title), FilterValue::Select { value: o.id })).collect(),
            Filter::MultiSelect { id, title, options, .. } => options.into_iter().take(12).flat_map(|o| [
                (id.clone(), format!("{title} = {}", o.title), FilterValue::MultiSelect { include: vec![o.id.clone()], exclude: vec![] }),
                (id.clone(), format!("{title} without {}", o.title), FilterValue::MultiSelect { include: vec![], exclude: vec![o.id] }),
            ]).collect(),
            _ => vec![],
        };
        for (id, name, value) in choices {
            let start = Instant::now();
            match count(chosen.clone().into_iter().chain([(id, value)]).collect()).await {
                Ok(found) => println!("{name}: {}, {:?}, first {:?}", found.len(), start.elapsed(), found.iter().take(2).collect::<Vec<_>>()),
                Err(e) => println!("{name}: {e}"),
            }
        }
    }
    for item in every.into_iter().filter(|i| title.is_none_or(|t| i.title == t)) {
        let start = Instant::now();
        println!("\n{}", item.title);
        match core.fetch_series(tracker(), item.id.clone()).await {
            Ok(s) => println!("  {:?} {:?} {:?} {:?}", s.info.status, s.info.authors, s.info.genres, s.info.reading),
            Err(e) => println!("  {e}"),
        }
        for link in core.source_links(tracker(), item.id.clone())? {
            let chapters = core.fetch_source_chapters(link.clone(), false).await?;
            println!("  {} chapters in {:?}", chapters.len(), start.elapsed());
            for chapter in chapters.iter().take(60) {
                let pages = if with_images { core.fetch_chapter_pages(link.clone(), chapter.clone()).await } else { Ok(vec![]) };
                let mut sizes = vec![];
                for page in pages.iter().flatten() {
                    sizes.push(core.fetch_extension_image(page.clone(), true).await.map(|image| (image.len(), image[..image.len().min(4)].to_vec())));
                }
                let failed: Vec<_> = sizes.iter().filter_map(|s| s.as_ref().err()).collect();
                println!("    {:40} volume {:?} number {:?} {:?}: {} pages {:?} {failed:?} {}", chapter.name, chapter.volume, chapter.number, chapter.released_at, sizes.len(), sizes.iter().flatten().next(), pages.err().map_or(String::new(), |e| e.to_string()));
            }
        }
        let own = core.fetch_chapters(tracker(), item.id.clone(), "en".into()).await?;
        println!("  in the app: {:?}", own.iter().take(20).map(|c| c.name.as_str()).collect::<Vec<_>>());
    }
    Ok(())
}

async fn connect(core: &Vendetta, kind: ServerKind, address: &str, user: &str, password: &str) -> Result<SourceServer> {
    let entry = ServerInput { kind, url: address.into(), remote_url: String::new(), user_name: user.into(), password: password.into() };
    core.connect_server(entry, None).await
}

/// Does what the app does between "Link Source" and the first page.
async fn read(core: &Vendetta, place: SourceBackend, rest: &[&str]) -> Result<()> {
    if let ["every", rest @ ..] = rest {
        return every_series(core, rest.contains(&"images"), rest.iter().find(|a| **a != "images").copied()).await;
    }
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
                    SourceSettingKind::Toggle { is_on: on } => SourceSettingValue::Toggle { is_on: on },
                    SourceSettingKind::Text { value, .. } => SourceSettingValue::Text { value },
                    SourceSettingKind::Choice { value, .. } => SourceSettingValue::Text { value: value.unwrap_or_default() },
                    SourceSettingKind::MultiChoice { values, .. } => SourceSettingValue::MultiChoice { values },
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
                backend: place,
                source: source.id,
                source_name: source.name,
                manga: manga.id,
                title: manga.title,
                cover: manga.cover,
                detail: manga.detail,
            };
            let chapters = core.fetch_source_chapters(link.clone(), false).await?;
            println!("{} chapters", chapters.len());
            let Some(first) = chapters.last() else { return Ok(()) };
            println!("{first:?}");
            let pages = core.fetch_chapter_pages(link.clone(), first.clone()).await?;
            println!("{} pages, first {}", pages.len(), pages[0]);
            for address in [Some(&pages[0]), link.cover.as_ref()].into_iter().flatten().filter(|a| a.starts_with("extension:")) {
                println!("an image of {} KB", core.fetch_extension_image(address.clone(), true).await?.len() / 1024);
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
        ("page", [page]) => show(&core.fetch_page(id(), page_ref(page)).await?),
        ("section", [page, section, selected @ ..]) => {
            let mut selected: HashMap<String, String> =
                selected.iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
            let cursor = selected.remove("cursor");
            show(&core.fetch_section(id(), page_ref(page), section.to_string(), selected, cursor).await?)
        }
        ("filters", []) => show(&core.fetch_search_filters(id(), HashMap::new()).await?),
        ("series", [series]) => show(&core.fetch_series(id(), series.to_string()).await?),
        ("covers", [series]) => show(&core.fetch_covers(id(), series.to_string()).await?),
        ("chapters", [series, language]) => {
            for c in core.fetch_chapters(id(), series.to_string(), language.to_string()).await? {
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
        ("news", [query, series]) => {
            core.save_search(id(), SavedSearch { name: "Mine".into(), query: query.to_string(), filters: HashMap::new(), notifies_new_series: false })?;
            core.set_search_notifications(id(), "Mine".into(), true)?;
            core.set_app_options(AppOptions { notifies_new_chapters: true, ..Default::default() })?;
            let info = core.fetch_series(id(), series.to_string()).await?.info;
            let item = SeriesItem { id: info.id, title: info.title, ..Default::default() };
            let tracking = Tracking { status: TrackingStatus::Completed, ..Default::default() };
            core.change_tracking(id(), vec![TrackingChange { item, tracking: Some(tracking) }])?;
            for news in core.fetch_new_chapters(id(), vec![]).await?.chapters {
                println!("{}: {}", news.title, news.text);
            }
        }
        ("import", [backup]) => {
            let file = core.open_import(std::fs::read(backup).map_err(|e| CoreError::Plugin { reason: e.to_string() })?)?;
            println!("{:?}", file.summary());
            for row in file.series() {
                let m = core.match_import(id(), file.clone(), row.index).await?;
                let names: Vec<_> = m.candidates.iter().take(3).map(|c| format!("{} [{}]", c.title, c.id)).collect();
                println!("{} {} ({}) -> {names:?}", if m.is_certain { "=" } else { "?" }, row.title, row.detail);
            }
        }
        ("comments", [series, rest @ ..]) => {
            if core.comments_providers()?.is_empty() && let Some(p) = core.fetch_available_comments_providers()?.into_iter().next() {
                core.install_comments_provider(p.id, p.repository).await?;
            }
            let provider = core.comments_providers()?.into_iter().next().ok_or_else(|| problem("no plugin for comments"))?.id;
            let (page, section) = match rest.first() {
                Some(number) => {
                    let chapters = core.fetch_chapters(id(), series.to_string(), "en".into()).await?;
                    let chapter = chapters.iter().find(|c| c.number.as_deref() == Some(*number)).ok_or_else(|| problem("no such chapter"))?;
                    (chapter_comments_page(provider, series.to_string(), chapter), "app.comments".to_owned())
                }
                None => (page_ref("series"), format!("app.comments {series}")),
            };
            let SectionContent { component, cursor, .. } = core.fetch_section(id(), page, section, HashMap::new(), rest.get(1).map(|c| c.to_string())).await?;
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
        let info = core.fetch_series(id(), item.id.clone()).await?.info;
        let latest = info.latest_chapter.and_then(|c| c.parse::<f64>().ok()).unwrap_or(0.0);
        let status = if i < 12 { TrackingStatus::Reading } else { options.statuses[i % options.statuses.len()] };
        let chapter = match status {
            TrackingStatus::Planned => None,
            TrackingStatus::Completed => Some(latest),
            _ => Some((latest * (i % 5) as f64 / 4.0).floor()),
        };
        let score = options.score.as_ref().filter(|_| i % 3 != 0).map(|s| s.min + ((i * 7 % 10) as f64 / 9.0 * (s.max - s.min) / s.step).round() * s.step);
        let tracking = Tracking { status, chapter: chapter.map(|c| c.to_string()), score, ..Default::default() };
        let item = SeriesItem { chapter: Some(latest.to_string()), genres: info.genres, ..item };
        core.change_tracking(id(), vec![TrackingChange { item: item.clone(), tracking: Some(tracking) }])?;
        reading.push(item);
    }
    for (name, every) in [("Favorites", 3), ("Weekend", 7)] {
        core.add_category(id(), name.into())?;
        core.set_category_membership(id(), name.into(), reading.iter().step_by(every).map(|i| i.id.clone()).collect(), true)?;
    }
    for item in reading.iter().take(6) {
        let chapters = core.fetch_chapters(id(), item.id.clone(), "en".into()).await?;
        for (n, c) in chapters.iter().rev().take(3).enumerate() {
            let place = ChapterProgress { chapter: c.id.clone(), name: c.name.clone(), page: if n == 2 { 4 } else { 19 }, page_offset: 0.0, page_count: 20, is_finished: n < 2, read_at: 0 };
            core.record_reading(id(), item.clone(), place, 300)?;
        }
        if let Some(c) = chapters.first() {
            core.set_bookmarks(id(), item.clone(), vec![NamedChapter { id: c.id.clone(), name: c.name.clone() }], true)?;
        }
    }
    std::fs::write(file, core.create_backup()?).map_err(problem)
}

/// Loads every section of every tab, with every option, and reports empty ones and how long each took.
async fn check(core: &Vendetta, tracker: Tracker) -> Result<()> {
    for tab in &tracker.tabs {
        let opened = core.fetch_page(tracker.id.clone(), tab.page.clone()).await?;
        // Those that readers have to add first, too.
        let all = core.editable_sections(tracker.id.clone(), tab.page.clone())?.into_iter().map(|p| p.id).collect();
        core.set_visible_sections(tracker.id.clone(), tab.page.clone(), all)?;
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
                    Some(c) => SectionContent { component: c.clone(), cursor: None, hidden: vec![] },
                    None => {
                        core.fetch_section(tracker.id.clone(), tab.page.clone(), section.id.clone(), selected.clone(), None)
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
