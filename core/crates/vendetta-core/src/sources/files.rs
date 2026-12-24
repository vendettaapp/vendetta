//! Comics that the reader has as files: CBZ and ZIP, which are copied into the app. They are one source, called "Files".

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::sources::catalogue::{FilterChange, Listing, RawFilter, SourceDetails, people};
use crate::sources::extensions::SCHEME;
use crate::sources::matching::{SourceChapter, words};
use crate::sources::names::{label, named, natural};
use crate::store::{Store, now};
use crate::{Vendetta, dates, t};
use super::*;

/// The source's id, and what stands in addresses of its pictures.
pub(crate) const FILES: &str = "files";
/// Enough for any page.
const LARGEST: u64 = 256 << 20;
const PER_PAGE: usize = 40;

/// Something the reader picked.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PickedFile {
    pub path: String,
    /// What it is called where it comes from.
    pub name: String,
    /// The folders it is in, the outermost first, as far as the reader picked them too.
    pub folders: Vec<String>,
    /// It is a copy that nobody else needs.
    pub is_ours: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OwnFiles {
    /// The series' id in the source.
    pub id: String,
    /// The same for the tracker that sources are.
    pub listed: String,
    pub title: String,
    pub cover: Option<String>,
    /// Newest first.
    pub chapters: Vec<OwnFile>,
    /// In bytes.
    pub size: u64,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OwnFile {
    pub id: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnSeries {
    pub id: String,
    /// The first one is shown. New files with any of them belong here.
    pub names: Vec<String>,
    /// The ids of series that were joined with it. Links may still have them.
    #[serde(default)]
    pub was: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnChapter {
    pub id: String,
    pub series: String,
    pub volume: Option<String>,
    pub number: Option<String>,
    pub title: String,
    /// What it was called.
    pub name: String,
    /// In the folder of files. Several chapters can be in one.
    pub file: String,
    /// The folder in the file, when that has several chapters.
    pub folder: Option<String>,
    pub size: u64,
    pub cover: usize,
    pub added_at: i64,
    pub released_at: Option<i64>,
    pub about: About,
}
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct About {
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub direction: Option<ReadingDirection>,
    pub url: Option<String>,
}

/// ComicInfo.xml, which programs that sort comics put into their files.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ComicInfo {
    title: Option<String>,
    series: Option<String>,
    number: Option<String>,
    volume: Option<String>,
    summary: Option<String>,
    writer: Option<String>,
    penciller: Option<String>,
    genre: Option<String>,
    web: Option<String>,
    manga: Option<String>,
    year: Option<String>,
    month: Option<String>,
    day: Option<String>,
}
impl ComicInfo {
    fn read(text: &str) -> Self {
        let mut info: Self = quick_xml::de::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        for field in [&mut info.title, &mut info.series, &mut info.number, &mut info.volume, &mut info.summary, &mut info.writer, &mut info.penciller, &mut info.genre, &mut info.web] {
            *field = field.take().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        }
        // Also the year it began in.
        info.volume = info.volume.filter(|v| v.parse::<f64>().is_ok_and(|v| (0.0..1000.0).contains(&v)));
        info
    }
    fn date(&self) -> Option<i64> {
        let part = |t: &Option<String>| t.as_deref()?.trim().parse::<i64>().ok();
        let year = part(&self.year).filter(|y| (1800..3000).contains(y))?;
        let (month, day) = (part(&self.month).filter(|m| (1..=12).contains(m)), part(&self.day).filter(|d| (1..=31).contains(d)));
        Some(dates::day_of(year, month.unwrap_or(1), day.unwrap_or(1)) * 24 * 3600)
    }
    fn about(&self) -> About {
        About {
            authors: people([self.writer.clone(), self.penciller.clone()]),
            description: self.summary.clone(),
            genres: self.genre.iter().flat_map(|g| g.split(',')).map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()).collect(),
            direction: self.manga.as_deref().filter(|m| m.trim() == "YesAndRightToLeft").map(|_| ReadingDirection::RightToLeft),
            url: self.web.as_deref().and_then(|w| w.split_whitespace().next()).filter(|w| w.starts_with("http")).map(str::to_owned),
        }
    }
}

/// What is in a file.
struct Contents {
    archive: ZipArchive<BufReader<File>>,
    /// Pictures by the folder they are in. Each with its place in the file, in reading order.
    folders: BTreeMap<String, Vec<(usize, String)>>,
    archives: Vec<(usize, String)>,
    info: Option<usize>,
    /// The same for the same contents, whatever the file is called.
    key: String,
}

fn is_picture(name: &str) -> bool {
    ending(name).is_some_and(|e| ["jpg", "jpeg", "png", "webp", "gif", "avif", "heic", "jxl", "bmp"].contains(&e.as_str()))
}
fn ending(name: &str) -> Option<String> {
    Some(name.rsplit_once('.')?.1.to_lowercase())
}
fn stem(name: &str) -> &str {
    let name = name.rsplit('/').next().unwrap_or(name);
    name.rsplit_once('.').filter(|(start, _)| !start.is_empty()).map_or(name, |(start, _)| start)
}
fn damaged(e: ZipError) -> CoreError {
    CoreError::plugin(match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => t::files::LOCKED.get().to_owned(),
        ZipError::Io(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => return e.into(),
        e => t::files::damaged(e),
    })
}

fn open(path: &Path) -> Result<Contents> {
    let mut file = File::open(path)?;
    let mut start = vec![];
    file.by_ref().take(4).read_to_end(&mut start)?;
    if start != b"PK\x03\x04" {
        return Err(CoreError::plugin(t::files::ONLY_CBZ_AND_ZIP.get()));
    }
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?)).map_err(damaged)?;
    let (mut folders, mut archives, mut info) = (BTreeMap::<_, Vec<_>>::new(), vec![], None);
    let mut key = Sha256::new();
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(damaged)?;
        let name = entry.name().replace('\\', "/");
        // Books of text are the same kind of file.
        if name == "META-INF/container.xml" {
            return Err(CoreError::plugin(t::files::ONLY_CBZ_AND_ZIP.get()));
        }
        if entry.is_dir() || name.split('/').any(|part| part.starts_with('.') || part == "__MACOSX") {
            continue;
        }
        if entry.encrypted() {
            return Err(CoreError::plugin(t::files::LOCKED.get()));
        }
        key.update(format!("{name}\n{}\n{}\n", entry.crc32(), entry.size()));
        if is_picture(&name) {
            folders.entry(name.rsplit_once('/').map_or(String::new(), |(f, _)| f.to_owned())).or_default().push((i, name));
        } else if matches!(ending(&name).as_deref(), Some("cbz" | "zip")) {
            archives.push((i, name));
        } else if name.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("ComicInfo.xml")) {
            info.get_or_insert(i);
        }
    }
    for pages in folders.values_mut() {
        pages.sort_by_cached_key(|(_, name)| natural(name));
    }
    let key = key.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect();
    Ok(Contents { archive, folders, archives, info, key })
}
impl Contents {
    fn data(&mut self, index: usize) -> Result<Vec<u8>> {
        let mut data = vec![];
        self.archive.by_index(index).map_err(damaged)?.take(LARGEST).read_to_end(&mut data)?;
        Ok(data)
    }
    /// All of them when it is one chapter.
    fn pages(&self, folder: Option<&str>) -> Vec<usize> {
        match folder {
            Some(folder) => self.folders.get(folder).into_iter().flatten().map(|(i, _)| *i).collect(),
            None => {
                let mut all: Vec<_> = self.folders.values().flatten().collect();
                all.sort_by_cached_key(|(_, name)| natural(name));
                all.into_iter().map(|(i, _)| *i).collect()
            }
        }
    }
    /// The folders that are a chapter each. None when it is all one.
    fn split(&self) -> Option<Vec<(String, Option<String>, Option<String>, String)>> {
        let read = |folder: &String| {
            let mut parts = folder.rsplit('/');
            let own = named(parts.next()?);
            let volume = own.volume.or_else(|| parts.find_map(|p| named(p).volume));
            Some((folder.clone(), volume, Some(own.number?), own.title))
        };
        let all: Vec<_> = self.folders.keys().map(read).collect::<Option<_>>()?;
        let different: HashSet<_> = all.iter().map(|(_, volume, number, _)| (volume, number)).collect();
        (all.len() > 1 && different.len() == all.len()).then_some(all)
    }
}

pub(crate) struct Files {
    pub store: Arc<Store>,
    pub folder: PathBuf,
}

fn picture(chapter: &str, index: usize) -> String {
    format!("{SCHEME}://{FILES}/{chapter}/{index}")
}
/// Where a chapter stands. Whole volumes come before single chapters, as those are what is newer.
fn place(c: &OwnChapter, restarts: bool) -> (bool, u64, u64, Vec<(u64, String)>) {
    let value = |label: &Option<String>| label.as_deref().and_then(|l| l.parse::<f64>().ok()).map_or(0, |n| (n * 1000.0) as u64 + 1);
    let by_volume = if restarts || c.number.is_none() { value(&c.volume) } else { 0 };
    (c.number.is_some(), by_volume, value(&c.number), natural(&c.name))
}

impl Files {
    fn series(&self, id: &str) -> Result<OwnSeries> {
        let found = self.store.own_series()?.into_iter().find(|s| s.id == id || s.was.iter().any(|w| w == id));
        found.ok_or_else(|| CoreError::plugin(t::files::GONE.get()))
    }
    /// Newest first.
    fn of(&self, id: &str) -> Result<Vec<OwnChapter>> {
        Ok(sorted(self.store.own_chapters()?.into_iter().filter(|c| c.series == id).collect()))
    }

    pub fn all(&self) -> Result<Vec<OwnFiles>> {
        let mut chapters: HashMap<String, Vec<OwnChapter>> = HashMap::new();
        for c in self.store.own_chapters()? {
            chapters.entry(c.series.clone()).or_default().push(c);
        }
        let mut all: Vec<_> = self.store.own_series()?.into_iter().filter_map(|s| {
            let chapters = sorted(chapters.remove(&s.id)?);
            Some(OwnFiles {
                listed: crate::all_sources::series_id(SourcePlace::Files, FILES, &s.id),
                title: s.names.into_iter().next().unwrap_or_default(),
                cover: cover(&chapters),
                size: chapters.iter().map(|c| c.size).sum(),
                chapters: chapters.into_iter().map(|c| OwnFile { name: shown(&c), id: c.id, size: c.size }).collect(),
                id: s.id,
            })
        }).collect();
        all.sort_by_cached_key(|s| natural(&s.title));
        Ok(all)
    }

    /// Returns the ids of the chapters that weren't here yet.
    pub fn add(&self, picked: &PickedFile) -> Result<Vec<String>> {
        fs::create_dir_all(&self.folder)?;
        let mut contents = open(Path::new(&picked.path))?;
        let own = named(stem(&picked.name));
        if contents.folders.is_empty() && !contents.archives.is_empty() {
            return self.add_inner(picked, contents, &own.series);
        }
        if contents.folders.is_empty() {
            return Err(CoreError::plugin(t::files::NO_PICTURES.get()));
        }
        let info = match contents.info {
            Some(i) => ComicInfo::read(&String::from_utf8_lossy(&contents.data(i)?)),
            None => ComicInfo::default(),
        };
        let from_folder = || picked.folders.iter().rev().map(|f| named(f).series).find(|name| !name.is_empty());
        let names: Vec<_> = [info.series.clone(), Some(own.series.clone()).filter(|n| !n.is_empty()), from_folder()].into_iter().flatten().collect();
        let name = names.into_iter().next().unwrap_or_else(|| stem(&picked.name).to_owned());

        let file = format!("{}.cbz", contents.key);
        let known: Vec<_> = self.store.own_chapters()?.into_iter().filter(|c| c.file == file).collect();
        let to = self.folder.join(&file);
        if !known.is_empty() && to.exists() {
            return Ok(vec![]);
        }
        let size = fs::metadata(&picked.path)?.len();
        let volume = own.volume.clone().or(info.volume.clone());
        let parts = match contents.split() {
            Some(parts) => parts.into_iter().map(|(folder, v, number, title)| (Some(folder), v.or(volume.clone()), number, title)).collect(),
            None => {
                // ComicInfo has to have a number, so programs also write one for whole volumes.
                let is_volume = own.number.is_none() && own.volume.is_some();
                let number = info.number.clone().map(|n| crate::series::chapters::plain_number(&n)).filter(|_| !is_volume).or(own.number.clone());
                vec![(None, volume, number, info.title.clone().unwrap_or(own.title.clone()))]
            }
        };
        let series = self.series_named(&name)?;
        let count = parts.len() as u64;
        let chapters: Vec<_> = parts.into_iter().enumerate().map(|(i, (folder, volume, number, title))| OwnChapter {
            id: if count == 1 { contents.key.clone() } else { format!("{}-{i}", contents.key) },
            series: series.id.clone(),
            volume, number, title,
            name: stem(&picked.name).to_owned(),
            file: file.clone(),
            size: size / count,
            cover: contents.pages(folder.as_deref())[0],
            folder,
            added_at: now(),
            released_at: info.date(),
            about: info.about(),
        }).collect();
        drop(contents);
        let is_moved = picked.is_ours && fs::rename(&picked.path, &to).is_ok();
        if !is_moved {
            let part = to.with_extension("part");
            fs::copy(&picked.path, &part).and_then(|_| fs::rename(&part, &to)).inspect_err(|_| drop(fs::remove_file(&part)))?;
        }
        self.store.save_own(&[series], &chapters, &[])?;
        Ok(chapters.into_iter().map(|c| c.id).collect())
    }
    /// A file with a file for each chapter.
    fn add_inner(&self, picked: &PickedFile, mut contents: Contents, series: &str) -> Result<Vec<String>> {
        let mut added = vec![];
        for (index, name) in std::mem::take(&mut contents.archives) {
            let path = self.folder.join(format!("{}.inner", contents.key));
            let unpacked = contents.archive.by_index(index).map_err(damaged).and_then(|mut entry| Ok(std::io::copy(&mut entry, &mut File::create(&path)?)?));
            let mut folders = picked.folders.clone();
            folders.push(series.to_owned());
            folders.extend(name.split('/').rev().skip(1).map(str::to_owned).collect::<Vec<_>>().into_iter().rev());
            let inner = PickedFile { path: path.to_string_lossy().into_owned(), name, folders, is_ours: true };
            let result = unpacked.and_then(|_| {
                // Not any deeper, or a small file could keep this busy forever.
                if open(&path)?.folders.is_empty() { Err(CoreError::plugin(t::files::NO_PICTURES.get())) } else { self.add(&inner) }
            });
            let _ = fs::remove_file(&path);
            added.extend(result?);
        }
        Ok(added)
    }
    fn series_named(&self, name: &str) -> Result<OwnSeries> {
        let wanted = key_of(name);
        let known = self.store.own_series()?.into_iter().find(|s| s.names.iter().any(|n| key_of(n) == wanted));
        // Always the same for the same name, so that links work again when the files come back.
        let id = || Sha256::digest(&wanted)[..8].iter().map(|b| format!("{b:02x}")).collect();
        Ok(known.unwrap_or_else(|| OwnSeries { id: id(), names: vec![name.to_owned()], was: vec![] }))
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(());
        }
        let mut series = self.series(id)?;
        let other = self.store.own_series()?.into_iter().find(|s| s.id != series.id && s.names.iter().any(|n| key_of(n) == key_of(title)));
        let Some(mut other) = other else {
            series.names.retain(|n| n != title);
            series.names.insert(0, title.to_owned());
            return self.store.save_own(&[series], &[], &[]);
        };
        // They are the same one.
        let moved: Vec<_> = self.of(&series.id)?.into_iter().map(|c| OwnChapter { series: other.id.clone(), ..c }).collect();
        other.names.extend(series.names);
        other.was.extend(series.was.into_iter().chain([series.id]));
        self.store.save_own(&[other], &moved, &[])
    }

    /// All of a series without `chapters`.
    pub fn remove(&self, id: &str, chapters: &[String]) -> Result<()> {
        let series = self.series(id)?;
        let gone: Vec<_> = self.of(&series.id)?.into_iter().filter(|c| chapters.is_empty() || chapters.contains(&c.id)).collect();
        self.store.save_own(&[], &[], &gone.iter().map(|c| c.id.clone()).collect::<Vec<_>>())?;
        let kept: HashSet<_> = self.store.own_chapters()?.into_iter().map(|c| c.file).collect();
        for file in gone.into_iter().map(|c| c.file).filter(|f| !kept.contains(f)).collect::<HashSet<_>>() {
            let _ = fs::remove_file(self.folder.join(file));
        }
        Ok(())
    }

    /// `address` is one that `picture` made.
    pub fn image(&self, address: &Url) -> Result<Vec<u8>> {
        let gone = || CoreError::plugin(t::files::GONE.get());
        let (id, index) = address.path().trim_start_matches('/').split_once('/').ok_or_else(gone)?;
        let chapter = self.store.own_chapter(id)?.ok_or_else(gone)?;
        let mut archive = ZipArchive::new(BufReader::new(File::open(self.folder.join(chapter.file)).map_err(|_| gone())?)).map_err(damaged)?;
        let mut data = vec![];
        archive.by_index(index.parse().map_err(|_| gone())?).map_err(damaged)?.take(LARGEST).read_to_end(&mut data)?;
        Ok(data)
    }

    /// Newest first.
    pub fn listed(&self, id: &str) -> Result<Vec<SourceChapter>> {
        Ok(self.of(&self.series(id)?.id)?.into_iter().map(|c| SourceChapter {
            name: shown(&c),
            id: c.id,
            number: c.number,
            volume: c.volume,
            group: None,
            released_at: Some(c.released_at.unwrap_or(c.added_at)),
            detail: None,
        }).collect())
    }

    fn results(&self, series: Vec<OwnFiles>, page: u32) -> SourceResults {
        let start = PER_PAGE * (page.max(1) as usize - 1);
        let has_more = series.len() > start + PER_PAGE;
        let items = series.into_iter().skip(start).take(PER_PAGE).map(|s| SourceManga { id: s.id, title: s.title, cover: s.cover, detail: None }).collect();
        SourceResults { items, has_more }
    }
}

/// Signs alone can be a name as well.
fn key_of(name: &str) -> String {
    Some(words(name)).filter(|w| !w.is_empty()).unwrap_or_else(|| name.to_lowercase())
}
fn sorted(mut chapters: Vec<OwnChapter>) -> Vec<OwnChapter> {
    let mut volumes: HashMap<&String, HashSet<&Option<String>>> = HashMap::new();
    for c in &chapters {
        if let Some(number) = &c.number {
            volumes.entry(number).or_default().insert(&c.volume);
        }
    }
    let restarts = volumes.values().any(|v| v.len() > 1);
    chapters.sort_by_cached_key(|c| std::cmp::Reverse(place(c, restarts)));
    chapters
}
fn cover(chapters: &[OwnChapter]) -> Option<String> {
    chapters.last().map(|c| picture(&c.id, c.cover))
}
fn shown(c: &OwnChapter) -> String {
    let name = label(c.volume.as_deref(), c.number.as_deref(), &c.title);
    if name.is_empty() { c.name.clone() } else { name }
}

#[async_trait::async_trait]
impl SourceProvider for Files {
    async fn check(&self) -> Result<()> {
        Ok(())
    }
    /// Only there once it has something.
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        if self.store.own_series()?.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![ReadingSource {
            place: SourcePlace::Files, id: FILES.into(), name: t::files::FILES.get().into(), language: "all".into(),
            icon: None, has_settings: false, mature: false, has_latest: true,
        }])
    }

    async fn find(&self, _: &str, query: &str, _: &[FilterChange], page: u32) -> Result<SourceResults> {
        let (wanted, titles) = (words(query), [query.to_owned()]);
        let names: HashMap<_, _> = self.store.own_series()?.into_iter().map(|s| (s.id, s.names)).collect();
        let fits = |s: &OwnFiles| names.get(&s.id).into_iter().flatten().any(|n| {
            let name = words(n);
            wanted.is_empty() || name.contains(&wanted) || (name.len() > 3 && wanted.contains(&name)) || likeness(n, &titles) >= 400
        });
        Ok(self.results(self.all()?.into_iter().filter(fits).collect(), page))
    }
    async fn list(&self, _: &str, listing: Listing, page: u32) -> Result<SourceResults> {
        let mut all = self.all()?;
        if listing == Listing::Latest {
            let mut added: HashMap<String, i64> = HashMap::new();
            for c in self.store.own_chapters()? {
                let newest = added.entry(c.series).or_default();
                *newest = c.added_at.max(*newest);
            }
            all.sort_by_key(|s| std::cmp::Reverse(added.get(&s.id).copied()));
        }
        Ok(self.results(all, page))
    }
    async fn filters(&self, _: &str) -> Result<Vec<RawFilter>> {
        Ok(vec![])
    }

    async fn details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let series = self.series(&link.manga)?;
        let chapters = self.of(&series.id)?;
        let about = |has: fn(&About) -> bool| chapters.iter().rev().map(|c| &c.about).find(|a| has(a)).cloned().unwrap_or_default();
        Ok(SourceDetails {
            link: SourceLink { title: series.names.into_iter().next().unwrap_or_default(), cover: cover(&chapters), ..link.clone() },
            authors: about(|a| !a.authors.is_empty()).authors,
            description: about(|a| a.description.is_some()).description,
            genres: about(|a| !a.genres.is_empty()).genres,
            status: None,
            url: None,
            direction: about(|a| a.direction.is_some()).direction,
        })
    }
    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        self.listed(&link.manga)
    }
    async fn pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let own = self.store.own_chapter(&chapter.id)?.ok_or_else(|| CoreError::plugin(t::files::GONE.get()))?;
        let contents = open(&self.folder.join(&own.file))?;
        Ok(contents.pages(own.folder.as_deref()).into_iter().map(|i| picture(&own.id, i)).collect())
    }
    async fn site(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(self.store.own_chapter(&chapter.id)?.and_then(|c| c.about.url))
    }
}

#[uniffi::export]
impl Vendetta {
    /// Copies a CBZ or ZIP file into the app. Takes as long as that. Returns how many chapters weren't here yet.
    pub fn add_file(&self, file: PickedFile) -> Result<u32> {
        Ok(self.files().add(&file)?.len() as u32)
    }
    /// By title.
    pub fn own_files(&self) -> Result<Vec<OwnFiles>> {
        self.files().all()
    }
    /// With the name of another series, the two become one.
    pub fn rename_own_files(&self, id: String, title: String) -> Result<()> {
        self.files().rename(&id, &title)
    }
    /// All of the series when no chapter is named.
    pub fn remove_own_files(&self, id: String, chapters: Vec<String>) -> Result<()> {
        self.files().remove(&id, &chapters)
    }
}
impl Vendetta {
    pub(crate) fn files(&self) -> Files {
        Files { store: self.store.clone(), folder: self.files_dir.clone() }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use futures::executor::block_on;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::tests::Fixture;

    fn packed(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    struct Shelf {
        core: Arc<Vendetta>,
        _fixture: Fixture,
        folder: tempfile::TempDir,
    }
    impl Shelf {
        fn new() -> Self {
            let fixture = Fixture::new();
            Self { core: fixture.open(), _fixture: fixture, folder: tempfile::tempdir().unwrap() }
        }
        fn add(&self, name: &str, folders: &[&str], data: &[u8]) -> Result<u32> {
            let path = self.folder.path().join("picked");
            fs::write(&path, data).unwrap();
            self.core.add_file(PickedFile { path: path.to_string_lossy().into_owned(), name: name.into(), folders: folders.iter().map(|f| f.to_string()).collect(), is_ours: false })
        }
        fn shown(&self) -> Vec<(String, Vec<String>)> {
            self.core.own_files().unwrap().into_iter().map(|s| (s.title, s.chapters.into_iter().map(|c| c.name).collect())).collect()
        }
        fn link(&self, index: usize) -> SourceLink {
            let s = self.core.own_files().unwrap().swap_remove(index);
            SourceLink { place: SourcePlace::Files, source: FILES.into(), source_name: "Files".into(), manga: s.id, title: s.title, cover: None, detail: None }
        }
        fn kept(&self) -> usize {
            fs::read_dir(&self.core.files_dir).unwrap().count()
        }
    }
    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn files_become_series_to_read() {
        let s = Shelf::new();
        assert!(!s.core.reading_places().unwrap().contains(&SourcePlace::Files));
        let pages = packed(&[("10.jpg", b"ten"), ("2.jpg", b"two"), ("__MACOSX/2.jpg", b"no"), ("notes.txt", b"no")]);
        assert_eq!(s.add("Paper Boats v01 c002 - Rain.cbz", &[], &pages).unwrap(), 1);
        assert_eq!(s.add("Paper Boats 010.zip", &[], &packed(&[("a.png", b"a")])).unwrap(), 1);
        // The same one again, under another name.
        assert_eq!(s.add("copy.cbz", &[], &pages).unwrap(), 0);
        assert_eq!(s.shown(), [("Paper Boats".into(), names(&["Ch.10", "Vol.1 Ch.2 - Rain"]))]);
        assert!(s.core.reading_places().unwrap().contains(&SourcePlace::Files));

        let link = s.link(0);
        let chapters = block_on(s.core.source_chapters(link.clone(), false)).unwrap();
        let addresses = block_on(s.core.chapter_pages(link, chapters[1].clone())).unwrap();
        let read = |a: &String| String::from_utf8(block_on(s.core.extension_image(a.clone())).unwrap()).unwrap();
        assert_eq!(addresses.iter().map(read).collect::<Vec<_>>(), ["two", "ten"]);
        assert_eq!(read(&s.core.own_files().unwrap()[0].cover.clone().unwrap()), "two");
        assert!(block_on(s.core.extension_image("extension://files/../0".into())).is_err());
    }

    #[test]
    fn a_file_can_have_many_chapters() {
        let s = Shelf::new();
        let folders = packed(&[("Night Trains/Chapter 2/1.jpg", b"b"), ("Night Trains/Chapter 1/1.jpg", b"a"), ("Night Trains/Chapter 1/2.jpg", b"c")]);
        assert_eq!(s.add("Night Trains.zip", &[], &folders).unwrap(), 2);
        assert_eq!(s.kept(), 1);
        let one = packed(&[("1.jpg", b"x")]);
        let two = packed(&[("1.jpg", b"y")]);
        assert_eq!(s.add("The Lamp.zip", &[], &packed(&[("v01.cbz", &one), ("v02.cbz", &two)])).unwrap(), 2);
        // Folders that only sort the pages of one chapter.
        assert_eq!(s.add("Ash 1.cbz", &[], &packed(&[("cover/1.jpg", b"1"), ("pages/1.jpg", b"2")])).unwrap(), 1);
        assert_eq!(s.shown(), [("Ash".into(), names(&["Ch.1"])), ("Night Trains".into(), names(&["Ch.2", "Ch.1"])), ("The Lamp".into(), names(&["Vol.2", "Vol.1"]))]);
        let link = s.link(1);
        let chapters = block_on(s.core.source_chapters(link.clone(), false)).unwrap();
        assert_eq!(block_on(s.core.chapter_pages(link, chapters[1].clone())).unwrap().len(), 2);
    }

    #[test]
    fn what_a_file_says_about_itself_counts_first() {
        let s = Shelf::new();
        let info = "\u{feff}<?xml version=\"1.0\"?><ComicInfo xmlns:xsi=\"x\"><Title>Harbour</Title><Series>Paper &amp; Boats</Series><Number>03</Number><Volume>2020</Volume>\
            <Summary>Boats.</Summary><Year>2020</Year><Month>5</Month><Writer>Ada, Ben</Writer><Penciller>Ada</Penciller><Genre>Drama, Sea</Genre><Manga>YesAndRightToLeft</Manga>\
            <Pages><Page Image=\"0\" Type=\"FrontCover\"/><Page Image=\"1\"/></Pages></ComicInfo>";
        s.add("scan_0001.cbz", &["Somewhere"], &packed(&[("ComicInfo.xml", info.as_bytes()), ("1.jpg", b"1")])).unwrap();
        assert_eq!(s.shown(), [("Paper & Boats".into(), names(&["Ch.3 - Harbour"]))]);
        let details = block_on(s.core.provider(SourcePlace::Files).unwrap().details(&s.link(0))).unwrap();
        assert_eq!((details.authors, details.genres), (names(&["Ada", "Ben"]), names(&["Drama", "Sea"])));
        assert_eq!((details.description.as_deref(), details.direction), (Some("Boats."), Some(ReadingDirection::RightToLeft)));
        // Without a name of its own, the folder's counts.
        s.add("c004.cbz", &["Comics", "Kites (2019)"], &packed(&[("1.jpg", b"4")])).unwrap();
        assert_eq!(s.shown()[0], ("Kites".into(), names(&["Ch.4"])));
    }

    #[test]
    fn series_can_be_renamed_joined_and_removed() {
        let s = Shelf::new();
        s.add("Boats 1.cbz", &[], &packed(&[("1.jpg", b"1")])).unwrap();
        s.add("Paper Boats 2.cbz", &[], &packed(&[("1.jpg", b"2")])).unwrap();
        let old = s.link(0);
        s.core.rename_own_files(old.manga.clone(), "paper boats".into()).unwrap();
        s.add("Boats 3.cbz", &[], &packed(&[("1.jpg", b"3")])).unwrap();
        assert_eq!(s.shown(), [("Paper Boats".into(), names(&["Ch.3", "Ch.2", "Ch.1"]))]);
        // Links to the one that is gone still work.
        assert_eq!(block_on(s.core.source_chapters(old.clone(), false)).unwrap().len(), 3);
        s.core.rename_own_files(old.manga.clone(), "Ships".into()).unwrap();
        s.add("Boats 4.cbz", &[], &packed(&[("1.jpg", b"4")])).unwrap();
        assert_eq!(s.shown(), [("Ships".into(), names(&["Ch.4", "Ch.3", "Ch.2", "Ch.1"]))]);

        let first = s.core.own_files().unwrap()[0].chapters[3].id.clone();
        s.core.remove_own_files(old.manga.clone(), vec![first]).unwrap();
        assert_eq!((s.shown()[0].1.len(), s.kept()), (3, 3));
        s.core.remove_own_files(old.manga, vec![]).unwrap();
        assert_eq!((s.shown().len(), s.kept()), (0, 0));
    }

    #[test]
    fn other_files_are_refused() {
        let s = Shelf::new();
        let says = |data: &[u8]| s.add("a.cbz", &[], data).unwrap_err().to_string();
        assert!(says(b"Rar!\x1a\x07").contains("Only CBZ"));
        assert!(says(b"").contains("Only CBZ"));
        assert!(says(&packed(&[("META-INF/container.xml", b"<x/>"), ("1.jpg", b"1")])).contains("Only CBZ"));
        assert!(says(&packed(&[("a.txt", b"1")])).contains("no pictures"));
        assert!(says(&packed(&[("1.jpg", b"1")])[..40]).contains("damaged"));
        // Files in files in files.
        assert!(says(&packed(&[("a.zip", &packed(&[("b.zip", &packed(&[("1.jpg", b"1")]))]))])).contains("no pictures"));
        assert_eq!(s.core.own_files().unwrap(), []);
    }

    #[test]
    fn files_are_found_and_not_downloaded() {
        let s = Shelf::new();
        s.add("Paper Boats 1.cbz", &[], &packed(&[("1.jpg", b"1")])).unwrap();
        s.add("Kites 1.cbz", &[], &packed(&[("1.jpg", b"2")])).unwrap();
        let find = |titles: &[&str]| block_on(s.core.suggest_source_manga(SourcePlace::Files, FILES.into(), names(titles))).unwrap();
        assert_eq!(find(&["Paper Boats: A Story"])[0].title, "Paper Boats");
        assert!(find(&["Lamps"]).is_empty());

        let link = s.link(1);
        let id = crate::all_sources::series_id(SourcePlace::Files, FILES, &link.manga);
        let uploads = crate::all_sources::uploads(&s.core.files().listed(&link.manga).unwrap());
        let chapters = crate::series::chapters::group(uploads);
        let item = crate::model::SeriesItem { id, title: "Paper Boats".into(), ..Default::default() };
        let refused = s.core.download_chapters(crate::all_sources::BUILT_IN.into(), item, chapters).unwrap_err();
        assert!(refused.to_string().contains("already"));
        assert_eq!(s.core.downloads().unwrap().len(), 0);
    }
}
