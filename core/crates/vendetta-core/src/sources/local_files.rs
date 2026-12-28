//! Comics that the user adds as files. They are copied into the app as CBZ and form one source, called "Files".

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
use crate::sources::catalog::{FilterChange, SourceListing, SourceFilter, SourceDetails, split_names};
use crate::sources::extensions::SCHEME;
use crate::sources::chapter_matching::{SourceChapter, comparison_key};
use crate::sources::file_names::{chapter_label, parse_file_name, natural_sort_key};
use crate::sources::archives::convert_to_cbz;
use crate::store::{Store, now};
use crate::{Vendetta, dates, t};
use super::*;

/// The id of the source, which is also the host in the urls of its images.
pub(crate) const LOCAL_FILES_ID: &str = "files";
/// Images are cut off at this size.
const MAX_PAGE_BYTES: u64 = 256 << 20;
const PER_PAGE: usize = 40;

/// The maximum size of a ComicInfo.xml.
const MAX_COMIC_INFO_BYTES: u64 = 1 << 20;
/// How many bytes may be unpacked from a file. Images hardly compress, so an archive that unpacks to far more than its own size is
/// malicious.
pub(super) fn max_unpacked_bytes(path: &Path) -> Result<u64> {
    Ok(if path.is_dir() { u64::MAX } else { fs::metadata(path)?.len() * 20 + (1 << 20) })
}

/// A file or folder that the user has picked.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PickedFile {
    pub path: String,
    /// The original file name.
    pub name: String,
    /// The names of the parent folders up to the one that the user has picked, outermost first.
    pub folders: Vec<String>,
    /// Whether the app made this copy. It can be moved instead of copied.
    pub is_temporary_copy: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LocalFileSeries {
    /// The id of the series at the source.
    pub id: String,
    /// The id of the series in the built-in tracker.
    pub listed_id: String,
    pub title: String,
    pub cover: Option<String>,
    /// Newest first.
    pub chapters: Vec<LocalFile>,
    /// In bytes.
    pub size: u64,
}
/// The result of adding a file.
#[derive(Debug, Default, Clone, PartialEq, uniffi::Record)]
pub struct AddFileResult {
    /// The number of chapters that are new.
    pub added_chapter_count: u32,
    /// The series of the chapters, new or not, by their ids in the built-in tracker.
    pub series_ids: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LocalFile {
    pub id: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredLocalSeries {
    pub id: String,
    /// The first name is shown. New files with any of these names are added to this series.
    pub names: Vec<String>,
    /// The ids of series that were merged into this one. Links may still use them.
    #[serde(default, rename = "was")]
    pub merged_ids: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredLocalChapter {
    pub id: String,
    pub series: String,
    pub volume: Option<String>,
    pub number: Option<String>,
    pub title: String,
    /// The name of the original file.
    pub name: String,
    /// The name of the file in the app's folder. Several chapters can share one.
    pub file: String,
    /// The folder within the file, if the file has several chapters.
    pub folder: Option<String>,
    pub size: u64,
    pub cover: usize,
    pub added_at: i64,
    pub released_at: Option<i64>,
    #[serde(rename = "about")]
    pub metadata: LocalMetadata,
}
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalMetadata {
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub direction: Option<ReadingDirection>,
    pub url: Option<String>,
}

/// ComicInfo.xml, the metadata file that comic managers add to archives.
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
    fn parse(text: &str) -> Self {
        let mut info: Self = quick_xml::de::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        let fields = [
            &mut info.title, &mut info.series, &mut info.number, &mut info.volume, &mut info.summary, &mut info.writer, &mut info.penciller,
            &mut info.genre, &mut info.web,
        ];
        for field in fields {
            *field = field.take().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        }
        // Some programs write the year of the first release into this field.
        info.volume = info.volume.filter(|v| v.parse::<f64>().is_ok_and(|v| (0.0..1000.0).contains(&v)));
        info
    }
    fn release_date(&self) -> Option<i64> {
        let parse = |t: &Option<String>| t.as_deref()?.trim().parse::<i64>().ok();
        let year = parse(&self.year).filter(|y| (1800..3000).contains(y))?;
        let (month, day) = (parse(&self.month).filter(|m| (1..=12).contains(m)), parse(&self.day).filter(|d| (1..=31).contains(d)));
        Some(dates::days_from_date(year, month.unwrap_or(1), day.unwrap_or(1)) * 24 * 3600)
    }
    fn metadata(&self) -> LocalMetadata {
        LocalMetadata {
            authors: split_names([self.writer.clone(), self.penciller.clone()]),
            description: self.summary.clone(),
            genres: self.genre.iter().flat_map(|g| g.split(',')).map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()).collect(),
            direction: self.manga.as_deref().filter(|m| m.trim() == "YesAndRightToLeft").map(|_| ReadingDirection::RightToLeft),
            url: self.web.as_deref().and_then(|w| w.split_whitespace().next()).filter(|w| w.starts_with("http")).map(str::to_owned),
        }
    }
}

/// The contents of an archive.
struct ArchiveContents {
    archive: ZipArchive<BufReader<File>>,
    /// The images of each folder in reading order, with their index in the archive.
    folders: BTreeMap<String, Vec<(usize, String)>>,
    archives: Vec<(usize, String)>,
    info: Option<usize>,
    /// A hash of the contents. It is the same for copies with another file name.
    key: String,
}

pub(super) fn is_image_name(name: &str) -> bool {
    file_extension(name).is_some_and(|e| ["jpg", "jpeg", "png", "webp", "gif", "avif", "heic", "jxl", "bmp"].contains(&e.as_str()))
}
/// Whether the file name is that of an archive with images.
pub(super) fn is_archive_name(name: &str) -> bool {
    file_extension(name).is_some_and(|e| ["cbz", "zip", "cbr", "rar", "cb7", "7z", "cbt", "tar"].contains(&e.as_str()))
}
pub(super) fn is_comic_info(name: &str) -> bool {
    name.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("ComicInfo.xml"))
}
pub(super) fn file_extension(name: &str) -> Option<String> {
    Some(name.rsplit_once('.')?.1.to_lowercase())
}
fn file_stem(name: &str) -> &str {
    let name = name.rsplit('/').next().unwrap_or(name);
    name.rsplit_once('.').filter(|(start, _)| !start.is_empty()).map_or(name, |(start, _)| start)
}
pub(super) fn zip_error(e: ZipError) -> CoreError {
    CoreError::plugin(match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => t::files::LOCKED.get().to_owned(),
        ZipError::Io(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => return e.into(),
        e => t::files::damaged(e),
    })
}

fn open_archive(path: &Path) -> Result<ArchiveContents> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?)).map_err(zip_error)?;
    let (mut folders, mut archives, mut info) = (BTreeMap::<_, Vec<_>>::new(), vec![], None);
    let mut key = Sha256::new();
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(zip_error)?;
        // Some programs start every path with "./".
        let name = entry.name().replace('\\', "/").split('/').filter(|part| *part != ".").collect::<Vec<_>>().join("/");
        if entry.is_dir() || name.split('/').any(|part| part.starts_with('.') || part == "__MACOSX") {
            continue;
        }
        if entry.encrypted() {
            return Err(CoreError::plugin(t::files::LOCKED.get()));
        }
        key.update(format!("{name}\n{}\n{}\n", entry.crc32(), entry.size()));
        if is_image_name(&name) {
            folders.entry(name.rsplit_once('/').map_or(String::new(), |(f, _)| f.to_owned())).or_default().push((i, name));
        } else if is_archive_name(&name) {
            archives.push((i, name));
        } else if is_comic_info(&name) {
            info.get_or_insert(i);
        }
    }
    for pages in folders.values_mut() {
        pages.sort_by_cached_key(|(_, name)| natural_sort_key(name));
    }
    let key = key.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect();
    Ok(ArchiveContents { archive, folders, archives, info, key })
}
impl ArchiveContents {
    /// The indices of the images in a folder, or of all images if the archive is one chapter.
    fn page_indices(&self, folder: Option<&str>) -> Vec<usize> {
        match folder {
            Some(folder) => self.folders.get(folder).into_iter().flatten().map(|(i, _)| *i).collect(),
            None => {
                let mut images: Vec<_> = self.folders.values().flatten().collect();
                images.sort_by_cached_key(|(_, name)| natural_sort_key(name));
                images.into_iter().map(|(i, _)| *i).collect()
            }
        }
    }
    /// Folder, volume, number and title of each chapter, if every folder is a chapter. `None` if the whole archive is one.
    fn chapters_by_folder(&self) -> Option<Vec<(String, Option<String>, Option<String>, String)>> {
        let parse_folder = |folder: &String| {
            let mut parts = folder.rsplit('/');
            let parsed = parse_file_name(parts.next()?);
            let volume = parsed.volume.or_else(|| parts.find_map(|p| parse_file_name(p).volume));
            Some((folder.clone(), volume, Some(parsed.number?), parsed.title))
        };
        let chapters: Vec<_> = self.folders.keys().map(parse_folder).collect::<Option<_>>()?;
        let unique_chapters: HashSet<_> = chapters.iter().map(|(_, volume, number, _)| (volume, number)).collect();
        (chapters.len() > 1 && unique_chapters.len() == chapters.len()).then_some(chapters)
    }
}

pub(crate) struct LocalFileStore {
    pub store: Arc<Store>,
    pub folder: PathBuf,
}

fn page_url(chapter: &str, index: usize) -> String {
    format!("{SCHEME}://{LOCAL_FILES_ID}/{chapter}/{index}")
}

impl LocalFileStore {
    fn find_series(&self, id: &str) -> Result<StoredLocalSeries> {
        let found = self.store.local_series()?.into_iter().find(|s| s.id == id || s.merged_ids.iter().any(|w| w == id));
        found.ok_or_else(|| CoreError::plugin(t::files::GONE.get()))
    }
    /// Newest first.
    fn chapters_of(&self, id: &str) -> Result<Vec<StoredLocalChapter>> {
        Ok(sort_newest_first(self.store.local_chapters()?.into_iter().filter(|c| c.series == id).collect()))
    }

    pub fn local_series(&self) -> Result<Vec<LocalFileSeries>> {
        let mut chapters: HashMap<String, Vec<StoredLocalChapter>> = HashMap::new();
        for c in self.store.local_chapters()? {
            chapters.entry(c.series.clone()).or_default().push(c);
        }
        let mut series: Vec<_> = self.store.local_series()?.into_iter().filter_map(|s| {
            let chapters = sort_newest_first(chapters.remove(&s.id)?);
            Some(LocalFileSeries {
                listed_id: series_listed_id(&s.id),
                title: s.names.into_iter().next().unwrap_or_default(),
                cover: cover_url(&chapters),
                size: chapters.iter().map(|c| c.size).sum(),
                chapters: chapters.into_iter().map(|c| LocalFile { name: display_name(&c), id: c.id, size: c.size }).collect(),
                id: s.id,
            })
        }).collect();
        series.sort_by_cached_key(|s| natural_sort_key(&s.title));
        Ok(series)
    }

    pub fn add(&self, picked: &PickedFile) -> Result<AddFileResult> {
        fs::create_dir_all(&self.folder)?;
        self.add_file(picked, false, &mut max_unpacked_bytes(Path::new(&picked.path))?)
    }
    /// `remaining_bytes` is the limit for everything that is unpacked from the picked file.
    fn add_file(&self, picked: &PickedFile, is_nested: bool, remaining_bytes: &mut u64) -> Result<AddFileResult> {
        let (from, zip) = (Path::new(&picked.path), self.folder.join(if is_nested { "inside.part" } else { "picked.part" }));
        let result = convert_to_cbz(from, &zip, *remaining_bytes).and_then(|rest| {
            let Some(remaining) = rest else { return self.add_archive(picked, is_nested, remaining_bytes) };
            *remaining_bytes = remaining;
            // Folder names have no file extension.
            let name = if from.is_dir() && file_extension(&picked.name).as_deref() != Some("pdf") { format!("{}.cbz", picked.name) } else { picked.name.clone() };
            self.add_archive(&PickedFile { path: zip.to_string_lossy().into_owned(), name, is_temporary_copy: true, ..picked.clone() }, is_nested, remaining_bytes)
        });
        let _ = fs::remove_file(zip);
        result
    }
    fn add_archive(&self, picked: &PickedFile, is_nested: bool, remaining_bytes: &mut u64) -> Result<AddFileResult> {
        let mut contents = open_archive(Path::new(&picked.path))?;
        let file_name = parse_file_name(file_stem(&picked.name));
        // Only one level deep, or a small file could contain an endless number of nested archives.
        if contents.folders.is_empty() && !contents.archives.is_empty() && !is_nested {
            return self.add_nested_archives(picked, contents, &file_name.series, remaining_bytes);
        }
        if contents.folders.is_empty() {
            return Err(CoreError::plugin(t::files::NO_PICTURES.get()));
        }
        let info = match contents.info {
            Some(i) => {
                let mut data = vec![];
                contents.archive.by_index(i).map_err(zip_error)?.take(MAX_COMIC_INFO_BYTES).read_to_end(&mut data)?;
                ComicInfo::parse(&String::from_utf8_lossy(&data))
            }
            None => ComicInfo::default(),
        };
        let folder_name = || picked.folders.iter().rev().map(|f| parse_file_name(f).series).find(|name| !name.is_empty());
        let names: Vec<_> = [info.series.clone(), Some(file_name.series.clone()).filter(|n| !n.is_empty()), folder_name()].into_iter().flatten().collect();
        let name = names.into_iter().next().unwrap_or_else(|| file_stem(&picked.name).to_owned());

        let file = format!("{}.cbz", contents.key);
        let existing: Vec<_> = self.store.local_chapters()?.into_iter().filter(|c| c.file == file).collect();
        let path = self.folder.join(&file);
        if let (Some(c), true) = (existing.first(), path.exists()) {
            return Ok(AddFileResult { added_chapter_count: 0, series_ids: vec![series_listed_id(&c.series)] });
        }
        let size = fs::metadata(&picked.path)?.len();
        let volume = file_name.volume.clone().or(info.volume.clone());
        let parts = match contents.chapters_by_folder() {
            Some(parts) => parts.into_iter().map(|(folder, v, number, title)| (Some(folder), v.or(volume.clone()), number, title)).collect(),
            None => {
                // Some programs write a chapter number for whole volumes, because they require one.
                let is_volume = file_name.number.is_none() && file_name.volume.is_some();
                let number = info.number.clone().map(|n| crate::series::chapters::normalize_number(&n)).filter(|_| !is_volume).or(file_name.number.clone());
                vec![(None, volume, number, info.title.clone().unwrap_or(file_name.title.clone()))]
            }
        };
        let series = self.find_or_create_series(&name)?;
        let count = parts.len() as u64;
        let chapters: Vec<_> = parts.into_iter().enumerate().map(|(i, (folder, volume, number, title))| StoredLocalChapter {
            id: if count == 1 { contents.key.clone() } else { format!("{}-{i}", contents.key) },
            series: series.id.clone(),
            volume, number, title,
            name: file_stem(&picked.name).to_owned(),
            file: file.clone(),
            size: size / count,
            cover: contents.page_indices(folder.as_deref())[0],
            folder,
            added_at: now(),
            released_at: info.release_date(),
            metadata: info.metadata(),
        }).collect();
        drop(contents);
        let was_moved = picked.is_temporary_copy && fs::rename(&picked.path, &path).is_ok();
        if !was_moved {
            let temporary = path.with_extension("part");
            fs::copy(&picked.path, &temporary).and_then(|_| fs::rename(&temporary, &path)).inspect_err(|_| drop(fs::remove_file(&temporary)))?;
        }
        let added = AddFileResult { added_chapter_count: count as u32, series_ids: vec![series_listed_id(&series.id)] };
        self.store.save_local_files(&[series], &chapters, &[])?;
        Ok(added)
    }
    /// Adds an archive that has one archive for each chapter.
    fn add_nested_archives(&self, picked: &PickedFile, mut contents: ArchiveContents, series: &str, remaining_bytes: &mut u64) -> Result<AddFileResult> {
        let mut added = AddFileResult::default();
        for (index, name) in std::mem::take(&mut contents.archives) {
            let path = self.folder.join(format!("{}.inner", contents.key));
            let unpacked = contents.archive.by_index(index).map_err(zip_error).and_then(|entry| {
                let size = std::io::copy(&mut entry.take(*remaining_bytes + 1), &mut File::create(&path)?)?;
                *remaining_bytes = remaining_bytes.checked_sub(size).ok_or_else(|| CoreError::plugin(t::sources::THE_FILE_IS_TOO_LARGE.get()))?;
                Ok(())
            });
            let mut folders = picked.folders.clone();
            folders.push(series.to_owned());
            folders.extend(name.split('/').rev().skip(1).map(str::to_owned).collect::<Vec<_>>().into_iter().rev());
            let nested = PickedFile { path: path.to_string_lossy().into_owned(), name, folders, is_temporary_copy: true };
            let result = unpacked.and_then(|_| self.add_file(&nested, true, remaining_bytes));
            let _ = fs::remove_file(&path);
            let result = result?;
            added.added_chapter_count += result.added_chapter_count;
            added.series_ids.extend(result.series_ids);
        }
        Ok(added)
    }
    fn find_or_create_series(&self, name: &str) -> Result<StoredLocalSeries> {
        let key = name_key(name);
        let existing = self.store.local_series()?.into_iter().find(|s| s.names.iter().any(|n| name_key(n) == key));
        // The id depends on the name only, so that links work again when the user removes files and adds them again later.
        let id = || Sha256::digest(&key)[..8].iter().map(|b| format!("{b:02x}")).collect();
        Ok(existing.unwrap_or_else(|| StoredLocalSeries { id: id(), names: vec![name.to_owned()], merged_ids: vec![] }))
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(());
        }
        let mut series = self.find_series(id)?;
        let other = self.store.local_series()?.into_iter().find(|s| s.id != series.id && s.names.iter().any(|n| name_key(n) == name_key(title)));
        let Some(mut other) = other else {
            series.names.retain(|n| n != title);
            series.names.insert(0, title.to_owned());
            return self.store.save_local_files(&[series], &[], &[]);
        };
        // The title belongs to another series, so both are merged.
        let moved_chapters: Vec<_> = self.chapters_of(&series.id)?.into_iter().map(|c| StoredLocalChapter { series: other.id.clone(), ..c }).collect();
        other.names.extend(series.names);
        other.merged_ids.extend(series.merged_ids.into_iter().chain([series.id]));
        self.store.save_local_files(&[other], &moved_chapters, &[])
    }

    /// Removes chapters of a series, or all of them if `chapters` is empty.
    pub fn remove(&self, id: &str, chapters: &[String]) -> Result<()> {
        let series = self.find_series(id)?;
        let removed: Vec<_> = self.chapters_of(&series.id)?.into_iter().filter(|c| chapters.is_empty() || chapters.contains(&c.id)).collect();
        self.store.save_local_files(&[], &[], &removed.iter().map(|c| c.id.clone()).collect::<Vec<_>>())?;
        let used_files: HashSet<_> = self.store.local_chapters()?.into_iter().map(|c| c.file).collect();
        for file in removed.into_iter().map(|c| c.file).filter(|f| !used_files.contains(f)).collect::<HashSet<_>>() {
            let _ = fs::remove_file(self.folder.join(file));
        }
        Ok(())
    }

    /// Reads the image of a url that `page_url` has made.
    pub fn read_page(&self, url: &Url) -> Result<Vec<u8>> {
        let not_found = || CoreError::plugin(t::files::GONE.get());
        let (id, index) = url.path().trim_start_matches('/').split_once('/').ok_or_else(not_found)?;
        let chapter = self.store.local_chapter(id)?.ok_or_else(not_found)?;
        let mut archive = ZipArchive::new(BufReader::new(File::open(self.folder.join(chapter.file)).map_err(|_| not_found())?)).map_err(zip_error)?;
        let mut data = vec![];
        archive.by_index(index.parse().map_err(|_| not_found())?).map_err(zip_error)?.take(MAX_PAGE_BYTES).read_to_end(&mut data)?;
        Ok(data)
    }

    /// Newest first.
    pub fn source_chapters(&self, id: &str) -> Result<Vec<SourceChapter>> {
        Ok(self.chapters_of(&self.find_series(id)?.id)?.into_iter().map(|c| SourceChapter {
            name: display_name(&c),
            id: c.id,
            number: c.number,
            volume: c.volume,
            group: None,
            released_at: Some(c.released_at.unwrap_or(c.added_at)),
            detail: None,
        }).collect())
    }

    fn results(&self, series: Vec<LocalFileSeries>, page: u32) -> SourceResults {
        let start = PER_PAGE * (page.max(1) as usize - 1);
        let has_more = series.len() > start + PER_PAGE;
        let items = series.into_iter().skip(start).take(PER_PAGE).map(|s| SourceManga { id: s.id, title: s.title, cover: s.cover, detail: None }).collect();
        SourceResults { items, has_more }
    }
}

fn series_listed_id(series: &str) -> String {
    crate::all_sources::series_id(SourceBackend::LocalFiles, LOCAL_FILES_ID, series)
}
/// The key to compare names. Names without any letter or digit are compared as they are.
fn name_key(name: &str) -> String {
    Some(comparison_key(name)).filter(|w| !w.is_empty()).unwrap_or_else(|| name.to_lowercase())
}
fn sort_newest_first(chapters: Vec<StoredLocalChapter>) -> Vec<StoredLocalChapter> {
    sort_newest_first_by(chapters, |c| (&c.volume, &c.number, &c.name))
}
/// Sorts chapters by volume, number and name, newest first. Single chapters come before whole volumes, because they are newer.
pub(crate) fn sort_newest_first_by<T>(mut chapters: Vec<T>, sort_fields: impl Fn(&T) -> (&Option<String>, &Option<String>, &String)) -> Vec<T> {
    let mut volumes_by_number: HashMap<&String, HashSet<&Option<String>>> = HashMap::new();
    for (volume, number, _) in chapters.iter().map(&sort_fields) {
        if let Some(number) = number {
            volumes_by_number.entry(number).or_default().insert(volume);
        }
    }
    let numbers_restart = volumes_by_number.values().any(|v| v.len() > 1);
    let sort_value = |label: &Option<String>| label.as_deref().and_then(|l| l.parse::<f64>().ok()).map_or(0, |n| (n * 1000.0) as u64 + 1);
    chapters.sort_by_cached_key(|c| {
        let (volume, number, name) = sort_fields(c);
        let by_volume = if numbers_restart || number.is_none() { sort_value(volume) } else { 0 };
        std::cmp::Reverse((number.is_some(), by_volume, sort_value(number), natural_sort_key(name)))
    });
    chapters
}
fn cover_url(chapters: &[StoredLocalChapter]) -> Option<String> {
    chapters.last().map(|c| page_url(&c.id, c.cover))
}
fn display_name(c: &StoredLocalChapter) -> String {
    let name = chapter_label(c.volume.as_deref(), c.number.as_deref(), &c.title);
    if name.is_empty() { c.name.clone() } else { name }
}

#[async_trait::async_trait]
impl SourceProvider for LocalFileStore {
    async fn check_connection(&self) -> Result<()> {
        Ok(())
    }
    /// The source is only listed if there are files.
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        if self.store.local_series()?.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![ReadingSource {
            backend: SourceBackend::LocalFiles, id: LOCAL_FILES_ID.into(), name: t::files::FILES.get().into(), language: "all".into(),
            icon: None, has_settings: false, is_mature: false, has_latest: true,
        }])
    }

    async fn search_with_filters(&self, _: &str, query: &str, _: &[FilterChange], page: u32) -> Result<SourceResults> {
        let (query_key, titles) = (comparison_key(query), [query.to_owned()]);
        let names: HashMap<_, _> = self.store.local_series()?.into_iter().map(|s| (s.id, s.names)).collect();
        let matches_query = |s: &LocalFileSeries| names.get(&s.id).into_iter().flatten().any(|n| {
            let name_key = comparison_key(n);
            query_key.is_empty() || name_key.contains(&query_key) || (name_key.len() > 3 && query_key.contains(&name_key)) || title_similarity(n, &titles) >= 400
        });
        Ok(self.results(self.local_series()?.into_iter().filter(matches_query).collect(), page))
    }
    async fn fetch_listing(&self, _: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        let mut series = self.local_series()?;
        if listing == SourceListing::Latest {
            let mut latest_additions: HashMap<String, i64> = HashMap::new();
            for c in self.store.local_chapters()? {
                let latest = latest_additions.entry(c.series).or_default();
                *latest = c.added_at.max(*latest);
            }
            series.sort_by_key(|s| std::cmp::Reverse(latest_additions.get(&s.id).copied()));
        }
        Ok(self.results(series, page))
    }
    async fn fetch_filters(&self, _: &str) -> Result<Vec<SourceFilter>> {
        Ok(vec![])
    }

    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let series = self.find_series(&link.manga)?;
        let chapters = self.chapters_of(&series.id)?;
        let metadata_with = |has_field: fn(&LocalMetadata) -> bool| chapters.iter().rev().map(|c| &c.metadata).find(|a| has_field(a)).cloned().unwrap_or_default();
        Ok(SourceDetails {
            link: SourceLink { title: series.names.into_iter().next().unwrap_or_default(), cover: cover_url(&chapters), ..link.clone() },
            authors: metadata_with(|a| !a.authors.is_empty()).authors,
            description: metadata_with(|a| a.description.is_some()).description,
            genres: metadata_with(|a| !a.genres.is_empty()).genres,
            status: None,
            url: None,
            links: vec![],
            direction: metadata_with(|a| a.direction.is_some()).direction,
        })
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        self.source_chapters(&link.manga)
    }
    async fn fetch_pages(&self, _: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let stored = self.store.local_chapter(&chapter.id)?.ok_or_else(|| CoreError::plugin(t::files::GONE.get()))?;
        let contents = open_archive(&self.folder.join(&stored.file))?;
        Ok(contents.page_indices(stored.folder.as_deref()).into_iter().map(|i| page_url(&stored.id, i)).collect())
    }
    async fn chapter_url(&self, _: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(self.store.local_chapter(&chapter.id)?.and_then(|c| c.metadata.url))
    }
}

#[uniffi::export]
impl Vendetta {
    /// Copies an archive, or all images of a folder, into the app. This blocks until everything is copied.
    pub fn add_file(&self, file: PickedFile) -> Result<AddFileResult> {
        self.files().add(&file)
    }
    /// All series, sorted by title.
    pub fn local_files(&self) -> Result<Vec<LocalFileSeries>> {
        self.files().local_series()
    }
    /// Renames a series. If another one has the title already, both are merged.
    pub fn rename_local_series(&self, id: String, title: String) -> Result<()> {
        self.files().rename(&id, &title)
    }
    /// Removes chapters, or the whole series if `chapters` is empty.
    pub fn remove_local_files(&self, id: String, chapters: Vec<String>) -> Result<()> {
        self.files().remove(&id, &chapters)
    }
}
impl Vendetta {
    pub(crate) fn files(&self) -> LocalFileStore {
        LocalFileStore { store: self.store.clone(), folder: self.files_dir.clone() }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use futures::executor::block_on;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::tests::Fixture;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    struct LocalFilesFixture {
        core: Arc<Vendetta>,
        _fixture: Fixture,
        folder: tempfile::TempDir,
    }
    impl LocalFilesFixture {
        fn new() -> Self {
            let fixture = Fixture::new();
            Self { core: fixture.open(), _fixture: fixture, folder: tempfile::tempdir().unwrap() }
        }
        fn add(&self, name: &str, folders: &[&str], data: &[u8]) -> Result<u32> {
            Ok(self.add_with_result(name, folders, data)?.added_chapter_count)
        }
        fn add_with_result(&self, name: &str, folders: &[&str], data: &[u8]) -> Result<AddFileResult> {
            let path = self.folder.path().join("picked");
            fs::write(&path, data).unwrap();
            self.core.add_file(PickedFile { path: path.to_string_lossy().into_owned(), name: name.into(), folders: folders.iter().map(|f| f.to_string()).collect(), is_temporary_copy: false })
        }
        fn titles_and_chapters(&self) -> Vec<(String, Vec<String>)> {
            self.core.local_files().unwrap().into_iter().map(|s| (s.title, s.chapters.into_iter().map(|c| c.name).collect())).collect()
        }
        fn link(&self, index: usize) -> SourceLink {
            let s = self.core.local_files().unwrap().swap_remove(index);
            SourceLink { backend: SourceBackend::LocalFiles, source: LOCAL_FILES_ID.into(), source_name: "Files".into(), manga: s.id, title: s.title, cover: None, detail: None }
        }
        fn file_count(&self) -> usize {
            fs::read_dir(&self.core.files_dir).unwrap().count()
        }
    }
    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn files_are_added_as_series() {
        let s = LocalFilesFixture::new();
        assert!(!s.core.source_backends().unwrap().contains(&SourceBackend::LocalFiles));
        let pages = zip_of(&[("10.jpg", b"ten"), ("2.jpg", b"two"), ("__MACOSX/2.jpg", b"no"), ("notes.txt", b"no")]);
        assert_eq!(s.add("Paper Boats v01 c002 - Rain.cbz", &[], &pages).unwrap(), 1);
        assert_eq!(s.add("Paper Boats 010.zip", &[], &zip_of(&[("a.png", b"a")])).unwrap(), 1);
        // The same file under another name.
        let duplicate = s.add_with_result("copy.cbz", &[], &pages).unwrap();
        assert_eq!(duplicate, AddFileResult { added_chapter_count: 0, series_ids: vec![s.core.local_files().unwrap()[0].listed_id.clone()] });
        assert_eq!(s.titles_and_chapters(), [("Paper Boats".into(), names(&["Ch.10", "Vol.1 Ch.2 - Rain"]))]);
        assert!(s.core.source_backends().unwrap().contains(&SourceBackend::LocalFiles));

        let link = s.link(0);
        let chapters = block_on(s.core.fetch_source_chapters(link.clone(), false)).unwrap();
        let urls = block_on(s.core.fetch_chapter_pages(link, chapters[1].clone())).unwrap();
        let read = |a: &String| String::from_utf8(block_on(s.core.fetch_extension_image(a.clone(), true)).unwrap()).unwrap();
        assert_eq!(urls.iter().map(read).collect::<Vec<_>>(), ["two", "ten"]);
        assert_eq!(read(&s.core.local_files().unwrap()[0].cover.clone().unwrap()), "two");
        assert!(block_on(s.core.fetch_extension_image("extension://files/../0".into(), true)).is_err());
    }

    #[test]
    fn a_file_can_have_many_chapters() {
        let s = LocalFilesFixture::new();
        let folders = zip_of(&[("Night Trains/Chapter 2/1.jpg", b"b"), ("Night Trains/Chapter 1/1.jpg", b"a"), ("Night Trains/Chapter 1/2.jpg", b"c")]);
        assert_eq!(s.add("Night Trains.zip", &[], &folders).unwrap(), 2);
        assert_eq!(s.file_count(), 1);
        let one = zip_of(&[("1.jpg", b"x")]);
        let two = zip_of(&[("1.jpg", b"y")]);
        assert_eq!(s.add("The Lamp.zip", &[], &zip_of(&[("v01.cbz", &one), ("v02.cbz", &two)])).unwrap(), 2);
        // These folders are parts of one chapter.
        assert_eq!(s.add("Ash 1.cbz", &[], &zip_of(&[("cover/1.jpg", b"1"), ("pages/1.jpg", b"2")])).unwrap(), 1);
        assert_eq!(s.titles_and_chapters(), [("Ash".into(), names(&["Ch.1"])), ("Night Trains".into(), names(&["Ch.2", "Ch.1"])), ("The Lamp".into(), names(&["Vol.2", "Vol.1"]))]);
        let link = s.link(1);
        let chapters = block_on(s.core.fetch_source_chapters(link.clone(), false)).unwrap();
        assert_eq!(block_on(s.core.fetch_chapter_pages(link, chapters[1].clone())).unwrap().len(), 2);
    }

    #[test]
    fn nested_folders_and_archives_are_added() {
        let s = LocalFilesFixture::new();
        let chapter = s.folder.path().join("Vol. 2 Ch. 3.5");
        fs::create_dir(&chapter).unwrap();
        ["1.jpg", "2.jpg"].into_iter().for_each(|n| fs::write(chapter.join(n), n).unwrap());
        let add = |name: &str| s.core.add_file(PickedFile { path: chapter.to_string_lossy().into_owned(), name: name.into(), folders: names(&["Kites"]), is_temporary_copy: true }).map(|a| a.added_chapter_count);
        assert_eq!(add("Vol. 2 Ch. 3.5").unwrap(), 1);
        assert_eq!(add("Vol. 2 Ch. 3.5").unwrap(), 0, "the chapter is already there");
        assert!(chapter.exists());
        assert_eq!(s.titles_and_chapters(), [("Kites".into(), names(&["Vol.2 Ch.3.5"]))]);
        // The pages of a PDF arrive as a folder, whose name can end in upper case.
        fs::write(chapter.join("3.jpg"), "3").unwrap();
        assert_eq!(add("Boats Vol. 1.PDF").unwrap(), 1);
        assert_eq!(s.titles_and_chapters()[0], ("Boats".into(), names(&["Vol.1"])));
        s.core.remove_local_files(s.link(0).manga, vec![]).unwrap();
        s.core.remove_local_files(s.link(0).manga, vec![]).unwrap();

        let mut nested = tar::Builder::new(vec![]);
        let mut header = tar::Header::new_ustar();
        header.set_size(1);
        // Programs write such a path when they pack a folder.
        header.as_mut_bytes()[..7].copy_from_slice(b"./1.jpg");
        header.set_cksum();
        nested.append(&header, &b"x"[..]).unwrap();
        s.add("The Lamp.zip", &[], &zip_of(&[("v01.cbt", &nested.into_inner().unwrap())])).unwrap();
        assert_eq!(s.titles_and_chapters(), [("The Lamp".into(), names(&["Vol.1"]))]);
        assert_eq!(s.file_count(), 1);
    }

    #[test]
    fn comic_info_overrides_file_names() {
        let s = LocalFilesFixture::new();
        let info = "\u{feff}<?xml version=\"1.0\"?><ComicInfo xmlns:xsi=\"x\"><Title>Harbor</Title><Series>Paper &amp; Boats</Series><Number>03</Number><Volume>2020</Volume>\
            <Summary>Boats.</Summary><Year>2020</Year><Month>5</Month><Writer>Ada, Ben</Writer><Penciller>Ada</Penciller><Genre>Drama, Sea</Genre><Manga>YesAndRightToLeft</Manga>\
            <Pages><Page Image=\"0\" Type=\"FrontCover\"/><Page Image=\"1\"/></Pages></ComicInfo>";
        s.add("scan_0001.cbz", &["Somewhere"], &zip_of(&[("ComicInfo.xml", info.as_bytes()), ("1.jpg", b"1")])).unwrap();
        assert_eq!(s.titles_and_chapters(), [("Paper & Boats".into(), names(&["Ch.3 - Harbor"]))]);
        let details = block_on(s.core.provider(SourceBackend::LocalFiles).unwrap().fetch_details(&s.link(0))).unwrap();
        assert_eq!((details.authors, details.genres), (names(&["Ada", "Ben"]), names(&["Drama", "Sea"])));
        assert_eq!((details.description.as_deref(), details.direction), (Some("Boats."), Some(ReadingDirection::RightToLeft)));
        // The name of the folder is used if the file name has no series.
        s.add("c004.cbz", &["Comics", "Kites (2019)"], &zip_of(&[("1.jpg", b"4")])).unwrap();
        assert_eq!(s.titles_and_chapters()[0], ("Kites".into(), names(&["Ch.4"])));
    }

    #[test]
    fn series_can_be_renamed_merged_and_removed() {
        let s = LocalFilesFixture::new();
        s.add("Boats 1.cbz", &[], &zip_of(&[("1.jpg", b"1")])).unwrap();
        s.add("Paper Boats 2.cbz", &[], &zip_of(&[("1.jpg", b"2")])).unwrap();
        let old = s.link(0);
        s.core.rename_local_series(old.manga.clone(), "paper boats".into()).unwrap();
        s.add("Boats 3.cbz", &[], &zip_of(&[("1.jpg", b"3")])).unwrap();
        assert_eq!(s.titles_and_chapters(), [("Paper Boats".into(), names(&["Ch.3", "Ch.2", "Ch.1"]))]);
        // Links to the merged series still work.
        assert_eq!(block_on(s.core.fetch_source_chapters(old.clone(), false)).unwrap().len(), 3);
        s.core.rename_local_series(old.manga.clone(), "Ships".into()).unwrap();
        s.add("Boats 4.cbz", &[], &zip_of(&[("1.jpg", b"4")])).unwrap();
        assert_eq!(s.titles_and_chapters(), [("Ships".into(), names(&["Ch.4", "Ch.3", "Ch.2", "Ch.1"]))]);

        let first = s.core.local_files().unwrap()[0].chapters[3].id.clone();
        s.core.remove_local_files(old.manga.clone(), vec![first]).unwrap();
        assert_eq!((s.titles_and_chapters()[0].1.len(), s.file_count()), (3, 3));
        s.core.remove_local_files(old.manga, vec![]).unwrap();
        assert_eq!((s.titles_and_chapters().len(), s.file_count()), (0, 0));
    }

    #[test]
    fn unsupported_files_are_rejected() {
        let s = LocalFilesFixture::new();
        let error = |data: &[u8]| s.add("a.cbz", &[], data).unwrap_err().to_string();
        assert!(error(b"Rar!\x1a\x07").contains("damaged"));
        assert!(error(b"").contains("kind of file"));
        assert!(error(&zip_of(&[("a.txt", b"1")])).contains("no pictures"));
        assert!(error(&zip_of(&[("1.jpg", b"1")])[..40]).contains("damaged"));
        // Archives nested two levels deep.
        assert!(error(&zip_of(&[("a.zip", &zip_of(&[("b.zip", &zip_of(&[("1.jpg", b"1")]))]))])).contains("no pictures"));
        // A small file that unpacks to a large one.
        assert!(error(&zip_of(&[("a.zip", &vec![0; 5 << 20])])).contains("too large"));
        assert_eq!(s.core.local_files().unwrap(), []);
        assert_eq!(s.file_count(), 0);
    }

    #[test]
    fn local_files_are_searchable_and_never_downloaded() {
        let s = LocalFilesFixture::new();
        s.add("Paper Boats 1.cbz", &[], &zip_of(&[("1.jpg", b"1")])).unwrap();
        s.add("Kites 1.cbz", &[], &zip_of(&[("1.jpg", b"2")])).unwrap();
        let find = |titles: &[&str]| block_on(s.core.suggest_source_manga(SourceBackend::LocalFiles, LOCAL_FILES_ID.into(), names(titles))).unwrap();
        assert_eq!(find(&["Paper Boats: A Story"])[0].title, "Paper Boats");
        assert!(find(&["Lamps"]).is_empty());

        let link = s.link(1);
        let id = crate::all_sources::series_id(SourceBackend::LocalFiles, LOCAL_FILES_ID, &link.manga);
        let uploads = crate::all_sources::to_uploads(&s.core.files().source_chapters(&link.manga).unwrap());
        let chapters = crate::series::chapters::group_uploads(uploads);
        let item = crate::model::SeriesItem { id, title: "Paper Boats".into(), ..Default::default() };
        let error = s.core.download_chapters(crate::all_sources::BUILT_IN.into(), item, chapters).unwrap_err();
        assert!(error.to_string().contains("already"));
        assert_eq!(s.core.downloads().unwrap().len(), 0);
    }
}
