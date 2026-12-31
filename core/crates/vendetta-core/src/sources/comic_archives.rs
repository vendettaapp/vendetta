//! Reads comics in ZIP files: their pages, the chapters in their folders and ComicInfo.xml.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::sources::catalog::split_names;
use crate::sources::file_names::{natural_sort_key, parse_file_name};
use crate::sources::local_files::LocalMetadata;
use crate::{dates, t};

/// The maximum size of a ComicInfo.xml.
pub(super) const MAX_COMIC_INFO_BYTES: u64 = 1 << 20;
/// How many bytes may be unpacked from a file. Images hardly compress, so an archive that unpacks to far more than its own size is
/// malicious.
pub(super) fn max_unpacked_bytes(path: &Path) -> Result<u64> {
    Ok(if path.is_dir() { u64::MAX } else { fs::metadata(path)?.len() * 20 + (1 << 20) })
}

/// ComicInfo.xml, the metadata file that comic managers add to archives.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(super) struct ComicInfo {
    pub title: Option<String>,
    pub series: Option<String>,
    pub number: Option<String>,
    pub volume: Option<String>,
    pub summary: Option<String>,
    pub writer: Option<String>,
    pub penciller: Option<String>,
    pub genre: Option<String>,
    pub web: Option<String>,
    pub manga: Option<String>,
    pub year: Option<String>,
    pub month: Option<String>,
    pub day: Option<String>,
}
impl ComicInfo {
    pub fn parse(text: &str) -> Self {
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
    pub fn release_date(&self) -> Option<i64> {
        let parse = |t: &Option<String>| t.as_deref()?.trim().parse::<i64>().ok();
        let year = parse(&self.year).filter(|y| (1800..3000).contains(y))?;
        let (month, day) = (parse(&self.month).filter(|m| (1..=12).contains(m)), parse(&self.day).filter(|d| (1..=31).contains(d)));
        Some(dates::days_from_date(year, month.unwrap_or(1), day.unwrap_or(1)) * 24 * 3600)
    }
    pub fn metadata(&self) -> LocalMetadata {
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
pub(super) struct ArchiveContents {
    pub archive: ZipArchive<BufReader<File>>,
    /// The images of each folder in reading order, with their index in the archive.
    pub folders: BTreeMap<String, Vec<(usize, String)>>,
    pub archives: Vec<(usize, String)>,
    pub info: Option<usize>,
    /// A hash of the contents. It is the same for copies with another file name.
    pub key: String,
}
impl ArchiveContents {
    /// The indices of the images in a folder, or of all images if the archive is one chapter.
    pub fn page_indices(&self, folder: Option<&str>) -> Vec<usize> {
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
    pub fn chapters_by_folder(&self) -> Option<Vec<(String, Option<String>, Option<String>, String)>> {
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

pub(super) fn open_archive(path: &Path) -> Result<ArchiveContents> {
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
pub(super) fn file_stem(name: &str) -> &str {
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
