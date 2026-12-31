//! Demo mode: an account and a library that are made up, to look around or to show the app. It has a folder of its own, so nothing of the reader's is
//! in it. What trackers list is real. Nothing is ever sent to them, and nobody can sign in. The sources are in `sources`, and are made up as well.

pub(crate) mod sources;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::backup::{self, BackupTables};
use crate::downloads::DownloadRecord;
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogLevel};
use crate::model::{Publication, SeriesItem};
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::series::chapters::{Chapter, Uploads};
use crate::series::form::SeriesAnswer;
use crate::series::friends::Friend;
use crate::sources::SourceLink;
use crate::sources::chapter_matching::comparison_key;
use crate::store::{JobKind, NewJob, SourceBackoff, now};
use crate::{t, texts};
use crate::{Account, Tracking, TrackingStatus, Vendetta, dates};
use self::sources::{BROKEN, EXAMPLE, SAMPLES, SAMPLE_TRACKER, SampleKind};

/// A backup that `scripts/demo.ts` wrote.
const LIBRARY: &[u8] = include_bytes!("../demo.vendetta");
const DAY: i64 = 86400;
/// How many chapters of each series have a release date. The time between them says when the next one is expected.
const LISTED_RELEASES: usize = 10;
/// The setting that says that the samples were added, as somebody can have opened a demo before there were any.
const SAMPLES_KEY: &str = "demo-samples";
/// How long the broken source is left alone, so that a download waits for it. It starts again whenever the demo opens.
const WAIT_SECONDS: i64 = 6 * 3600;

/// The writers and artists as the trackers name them. Their libraries don't have them, and only these are certain.
const AUTHORS: [(&str, &[&str]); 47] = [
    ("Attack on Titan", &["Hajime Isayama"]),
    ("Shingeki no Kyojin", &["Hajime Isayama"]),
    ("進撃の巨人", &["Hajime Isayama"]),
    ("Berserk", &["Kentarou Miura"]),
    ("Black Butler", &["Yana Toboso"]),
    ("Black Clover", &["Yuuki Tabata"]),
    ("Bleach", &["Tite Kubo"]),
    ("Blue Lock", &["Muneyuki Kaneshiro", "Yuusuke Nomura"]),
    ("Boku no Hero Academia", &["Kouhei Horikoshi"]),
    ("My Hero Academia", &["Kouhei Horikoshi"]),
    ("Chainsaw Man", &["Tatsuki Fujimoto"]),
    ("Claymore", &["Norihiro Yagi"]),
    ("D.Gray-man", &["Katsura Hoshino"]),
    ("Dandadan", &["Yukinobu Tatsu"]),
    ("Death Note", &["Tsugumi Ohba", "Takeshi Obata"]),
    ("Demon Slayer: Kimetsu no Yaiba", &["Koyoharu Gotouge"]),
    ("Fairy Tail", &["Hiro Mashima"]),
    ("Fullmetal Alchemist", &["Hiromu Arakawa"]),
    ("Goodnight Punpun", &["Inio Asano"]),
    ("Haikyu!!", &["Haruichi Furudate"]),
    ("Horimiya", &["HERO", "Daisuke Hagiwara"]),
    ("Hunter x Hunter", &["Yoshihiro Togashi"]),
    ("HUNTER×HUNTER", &["Yoshihiro Togashi"]),
    ("JoJo's Bizarre Adventure: Part 7–Steel Ball Run", &["Hirohiko Araki"]),
    ("STEEL BALL RUN", &["Hirohiko Araki"]),
    ("JoJo's Bizarre Adventure Part 7: Steel Ball Run", &["Hirohiko Araki"]),
    ("JoJo's Bizarre Adventure Part 6: Stone Ocean", &["Hirohiko Araki"]),
    ("Jujutsu Kaisen", &["Gege Akutami"]),
    ("Kaguya-sama: Love is War", &["Aka Akasaka"]),
    ("Kaiju No.8", &["Naoya Matsumoto"]),
    ("Komi Can't Communicate", &["Tomohito Oda"]),
    ("Monster", &["Naoki Urasawa"]),
    ("20th Century Boys", &["Naoki Urasawa"]),
    ("Naruto", &["Masashi Kishimoto"]),
    ("One Piece", &["Eiichiro Oda"]),
    ("One-Punch Man", &["ONE", "Yusuke Murata"]),
    ("SPY x FAMILY", &["Tatsuya Endo"]),
    ("Solo Leveling", &["Chugong"]),
    ("The Promised Neverland", &["Kaiu Shirai", "Posuka Demizu"]),
    ("Tokyo Ghoul", &["Sui Ishida"]),
    ("Tokyo Ghoul:re", &["Sui Ishida"]),
    ("Tokyo Revengers", &["Ken Wakui"]),
    ("Uzumaki", &["Junji Ito"]),
    ("Vagabond", &["Takehiko Inoue"]),
    ("Vinland Saga", &["Makoto Yukimura"]),
    ("[Oshi no Ko]", &["Aka Akasaka", "Mengo Yokoyari"]),
    ("葬送のフリーレン", &["Kanehito Yamada", "Tsukasa Abe"]),
];

/// People whom the user follows, with the share of the chapters that they read and their score, from 0 to 1.
const FRIENDS: [(&str, TrackingStatus, f64, Option<f64>); 4] = [
    ("Mika", TrackingStatus::Reading, 0.9, Some(0.9)),
    ("Robin", TrackingStatus::Completed, 1.0, Some(0.7)),
    ("Sasha", TrackingStatus::OnHold, 0.4, None),
    ("Kim", TrackingStatus::Planned, 0.0, None),
];

/// Stands between the core and the device: logins stay in memory, and there are none.
pub(crate) struct DemoPlatform {
    device: Arc<dyn Platform>,
    secrets: Mutex<HashMap<String, String>>,
}
impl DemoPlatform {
    pub(crate) fn new(device: Arc<dyn Platform>) -> Self {
        Self { device, secrets: Default::default() }
    }
}
#[async_trait::async_trait]
impl Platform for DemoPlatform {
    async fn http(&self, request: HttpRequest) -> Result<HttpResponse, CoreError> {
        self.device.http(request).await
    }
    async fn authorize(&self, _url: String, _callback_scheme: String) -> Result<String, CoreError> {
        Err(CoreError::internal("nobody signs in to a demo"))
    }
    fn secret(&self, key: String) -> Option<String> {
        self.secrets.lock().unwrap().get(&key).cloned()
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<(), CoreError> {
        let mut secrets = self.secrets.lock().unwrap();
        match value {
            Some(value) => secrets.insert(key, value),
            None => secrets.remove(&key),
        };
        Ok(())
    }
    fn log(&self, level: LogLevel, area: LogArea, message: String) {
        self.device.log(level, area, message);
    }
}

/// The library as if it was made just now. Whole days, so that evenings stay evenings.
fn library() -> Result<(Vec<String>, BackupTables)> {
    let backup::Backup { created_at, trackers, mut tables, .. } = backup::parse_backup(LIBRARY)?;
    let days = (now() - created_at).max(0) / DAY;
    let later = |date: &mut Option<String>| {
        if let Some(date) = date
            && let Some(day) = dates::parse_day(date)
        {
            let time = date.get(10..).unwrap_or_default();
            *date = format!("{}{time}", &dates::format_iso((day + days) * DAY)[..10]);
        }
    };
    for row in &mut tables.library {
        later(&mut row.entry.updated_at);
        later(&mut row.entry.read_at);
        later(&mut row.entry.added_at);
    }
    for row in &mut tables.history {
        row.reading.read_at += days * DAY;
        row.first_read_at += days * DAY;
        // The backup doesn't know the pages that the sources have.
        let reading = &mut row.reading;
        let pages = sources::page_count(reading.chapter.trim_start_matches('c'));
        reading.page = if reading.is_finished { pages - 1 } else { reading.page.min(pages - 2) };
        reading.page_count = pages;
    }
    tables.times.iter_mut().for_each(|t| t.hour += days * 24);
    tables.bookmarks.iter_mut().for_each(|b| b.bookmark.added_at += days * DAY);
    Ok((trackers.into_iter().map(|t| t.id).collect(), tables))
}

/// A release every week, up to one in the last days.
fn weekly_releases(series: &str, latest: i64) -> impl Iterator<Item = (i64, i64)> {
    let newest = now() / DAY * DAY - i64::from(series.bytes().map(u32::from).sum::<u32>() % 6) * DAY;
    (1..=latest).rev().map(move |number| (number, newest - (latest - number) * 7 * DAY))
}

impl Vendetta {
    /// Whenever a demo opens. The library is made up only once, but its chapters keep coming out.
    pub(crate) fn open_demo(&self) -> Result<()> {
        self.fill_demo()?;
        self.add_samples()?;
        self.translate_demo()?;
        self.store.back_off(&BROKEN.lane(), &SourceBackoff { attempts: 1, until: Some(now() + WAIT_SECONDS), error: BROKEN.error() })?;
        for tracker in self.library_tracker_ids()? {
            let releases: Vec<_> = self.store.library(&tracker)?.into_iter()
                .filter(|e| e.tracking.status.is_active() && (e.item.status != Some(Publication::Completed) || e.unread_count.is_some_and(|n| n > 0)))
                .filter_map(|e| Some((weekly_releases(&e.item.id, sources::chapter_count(e.item.chapter.as_deref())?.into()).take(LISTED_RELEASES).collect(), e.item.id)))
                .map(|(chapters, series)| (series, chapters)).collect();
            self.store.replace_tracker_releases(&tracker, &releases)?;
        }
        Ok(())
    }
    /// Chapters have a name of the app here, and not of a tracker or source.
    pub(crate) fn translate_demo(&self) -> Result<()> {
        let name = || t::chapters::chapter("{number}");
        let all_names: Vec<_> = texts::languages().into_iter().map(|(language, _)| texts::with_language(Some(language), name)).collect();
        self.store.rename_numbered_chapters(&all_names, &name())
    }
    /// The first time that a demo opens.
    fn fill_demo(&self) -> Result<()> {
        if !self.store.trackers()?.is_empty() {
            return Ok(());
        }
        let (trackers, tables) = library()?;
        for id in &trackers {
            if let Err(e) = self.install_bundled(id) {
                self.platform.log_problem(LogArea::Trackers, format!("There is no {id} in the demo: {}", e.log_text()));
            }
        }
        self.store.reorder_trackers(&trackers)?;
        let here: HashSet<_> = self.store.trackers()?.into_iter().map(|t| t.id).collect();
        self.store.import_tables(&only(tables, |tracker| here.contains(tracker)), |_| true)?;
        for id in here {
            if self.manifest(&id)?.can_login() {
                self.store.save_account(&id, &account())?;
            }
        }
        Ok(())
    }

    /// What newer features need to be seen: links to several sources, authors, and downloads that aren't done.
    fn add_samples(&self) -> Result<()> {
        if self.store.setting(SAMPLES_KEY)?.is_some() {
            return Ok(());
        }
        self.add_authors()?;
        for sample in SAMPLES {
            let Some(entry) = self.store.entry(SAMPLE_TRACKER, sample.series)? else { continue };
            // The source that was linked last is the preferred one.
            for source in sample.sources.iter().rev() {
                self.store.add_source_link(SAMPLE_TRACKER, sample.series, &source.link(SAMPLE_TRACKER, &entry.item))?;
            }
            match sample.kind {
                SampleKind::Lost => self.store.save_failed_checks(SAMPLE_TRACKER, &[(sample.series, EXAMPLE.name)], &EXAMPLE.missing())?,
                SampleKind::BrokenPage(chapter) => self.add_demo_download(entry.item, chapter, Some(EXAMPLE.missing()))?,
                SampleKind::Waiting(chapter) => self.add_demo_download(entry.item, chapter, None)?,
                SampleKind::Usual | SampleKind::Finished | SampleKind::Locked | SampleKind::Dates | SampleKind::Volumes => {}
            }
        }
        self.store.set_setting(SAMPLES_KEY, Some("1"))
    }
    fn add_authors(&self) -> Result<()> {
        let authors: HashMap<_, _> = AUTHORS.iter().map(|(title, names)| (comparison_key(title), names)).collect();
        for tracker in self.store.trackers()? {
            for item in self.store.library(&tracker.id)?.into_iter().map(|e| e.item).filter(|item| item.authors.is_empty()) {
                let names = std::iter::once(&item.title).chain(&item.original_title).chain(&item.other_titles).find_map(|title| authors.get(&comparison_key(title)));
                let Some(names) = names else { continue };
                let authors: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
                if let Some(read) = self.store.stored_item(&tracker.id, &item.id)? {
                    self.store.store_item(&tracker.id, &SeriesItem { authors: authors.clone(), ..read })?;
                }
                self.store.update_item(&tracker.id, SeriesItem { authors, ..item })?;
            }
        }
        Ok(())
    }
    /// A download that waits, or one that has failed.
    fn add_demo_download(&self, item: SeriesItem, number: u32, failure: Option<CoreError>) -> Result<()> {
        let number = number.to_string();
        let chapter = Chapter { id: format!("c{number}"), name: t::chapters::chapter(&number), number: Some(number), ..Default::default() };
        let (series, key) = (item.id.clone(), chapter.id.clone());
        let download = DownloadRecord { tracker: SAMPLE_TRACKER.into(), item, chapter, source: None, page_count: 0, total_bytes: 0, is_automatic: false };
        self.store.add_jobs(JobKind::Download, &[NewJob::new(SAMPLE_TRACKER, &series, &key, &download)?])?;
        let Some(failure) = failure else { return Ok(()) };
        for mut job in self.store.jobs(Some((SAMPLE_TRACKER, &series)))?.into_iter().filter(|job| job.key == key) {
            (job.attempts, job.failure) = (1, Some(failure.clone()));
            self.store.save_job(&job)?;
        }
        Ok(())
    }

    /// Signing in brings the library back.
    pub(crate) async fn demo_login(&self, tracker: &str) -> Result<Account> {
        let _turn = self.sync_lock.lock().await;
        if self.store.cached_library(tracker)?.entries.is_empty() {
            let (_, tables) = library()?;
            self.store.import_tables(&BackupTables { library: only(tables, |t| t == tracker).library, ..Default::default() }, |_| true)?;
            self.add_authors()?;
        }
        self.store.save_account(tracker, &account())?;
        Ok(account())
    }

    /// The tracker agrees with everything.
    pub(crate) fn settle_demo(&self, tracker: &str) -> Result<()> {
        self.store.pending_edits(tracker)?.iter().try_for_each(|edit| self.store.complete_edit(tracker, edit, edit.desired.as_ref()))
    }

    /// Series without a link can be read as well, and have the same pages.
    pub(crate) fn demo_link(&self, tracker: &str, series: &str) -> Result<SourceLink> {
        let known = self.store.entry(tracker, series)?.map(|e| (e.item.title, e.item.chapter));
        // `cached_series` can't be used here, because it adds the chapters of the linked source to the page and so needs this link.
        let page = || self.cached::<SeriesAnswer>(tracker, "series", (series,)).map(|(answer, _)| answer.page(&self.site_name(tracker)).info).map(|info| (info.title, info.latest_chapter));
        let (title, latest) = known.filter(|(_, chapter)| sources::chapter_count(chapter.as_deref()).is_some()).or_else(page).unwrap_or_default();
        let chapters = sources::chapter_count(latest.as_deref()).unwrap_or_else(|| 30 + series.bytes().map(u32::from).sum::<u32>() % 90);
        Ok(SourceLink {
            backend: Default::default(),
            source: sources::SAMPLE_CHAPTERS.into(),
            source_name: t::demo::SAMPLE_CHAPTERS.get().into(),
            manga: format!("{tracker} {series}"),
            title,
            cover: None,
            detail: Some(chapters.to_string()),
        })
    }
    pub(crate) fn demo_links(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        let name = t::demo::SAMPLE_CHAPTERS.get();
        let mut names: HashMap<_, _> = self.store.library(tracker)?.into_iter().map(|e| (e.item.id, HashSet::from([name.to_owned()]))).collect();
        names.extend(self.store.linked_source_names(tracker)?);
        Ok(names)
    }
    /// How far the made-up people are, on the scale of the tracker.
    pub(crate) fn demo_friends(&self, tracker: &str, series: &str) -> Result<Vec<Friend>> {
        let chapters = f64::from(self.demo_link(tracker, series)?.detail.and_then(|d| d.parse::<u32>().ok()).unwrap_or(1));
        let scale = self.manifest(tracker)?.tracking.as_ref().and_then(|options| options.score.clone());
        Ok(FRIENDS.iter().map(|(name, status, share, score)| Friend {
            name: (*name).to_owned(),
            avatar: None,
            address: None,
            tracking: Tracking {
                status: *status,
                chapter: (*share > 0.0).then(|| (chapters * share).ceil().to_string()),
                score: score.zip(scale.as_ref()).map(|(score, scale)| (score * scale.max / scale.step).round() * scale.step),
                ..Default::default()
            },
        }).collect())
    }
}

fn account() -> Account {
    Account { id: "demo".into(), name: "Vendetta".into(), avatar: None }
}

fn only(mut tables: BackupTables, wanted: impl Fn(&str) -> bool) -> BackupTables {
    tables.library.retain(|r| wanted(&r.tracker));
    tables.history.retain(|r| wanted(&r.tracker));
    tables.categories.retain(|r| wanted(&r.tracker));
    tables.bookmarks.retain(|r| wanted(&r.tracker));
    tables.times.retain(|r| wanted(&r.tracker));
    tables
}

/// Who released a chapter, and where, isn't for a demo.
pub(crate) fn nameless(mut list: Uploads) -> Uploads {
    for upload in &mut list.uploads {
        upload.groups.clear();
        upload.url = None;
    }
    list
}
