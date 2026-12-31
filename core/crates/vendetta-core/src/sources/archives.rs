//! Converts RAR, 7z, TAR, EPUB with images, and folders to CBZ, the only format that `local_files` stores.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use percent_encoding::percent_decode_str;
use quick_xml::XmlVersion;
use quick_xml::events::Event;
use rar_reader::{LimitKind, Unsupported};
use sevenz_rust2::{ArchiveReader, EntryDecision, Password};
use url::Url;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{CoreError, Result, SourceFault};
use crate::sources::comic_archives::{zip_error, file_extension, is_archive_name, is_comic_info, is_image_name};
use crate::sources::file_names::natural_sort_key;
use crate::t;

const ZIP_HEADER: &[u8] = b"PK\x03\x04";
/// The maximum memory for unpacking, such as for the dictionary.
const MAX_UNPACK_MEMORY: u64 = 256 << 20;
/// The maximum size of the text of one page of a book, and of all pages together.
const MAX_BOOK_PAGE_BYTES: u64 = 2 << 20;
const MAX_BOOK_TEXT_BYTES: u64 = 64 << 20;
/// A book with more letters per page than this is a text book.
const MAX_LETTERS_PER_PAGE: usize = 200;

#[derive(Debug, PartialEq)]
enum ArchiveKind {
    Zip,
    Rar,
    SevenZip,
    Tar,
    /// EPUB, which is a ZIP with a certain structure.
    Book,
    Folder,
    /// Everything else. This includes PDF: only the operating systems can render it, so the apps pass a folder with the rendered pages.
    Other,
}

/// Detects the kind by the contents, because many files have the wrong extension.
fn detect_kind(path: &Path) -> Result<ArchiveKind> {
    if path.is_dir() {
        return Ok(ArchiveKind::Folder);
    }
    let kind = kind_from_header(&read_header(path)?);
    let is_book = kind == ArchiveKind::Zip && ZipArchive::new(BufReader::new(File::open(path)?)).is_ok_and(|mut z| z.by_name(CONTAINER_FILE).is_ok());
    Ok(if is_book { ArchiveKind::Book } else { kind })
}
/// Detects the kind by the first bytes of a file.
fn kind_from_header(start: &[u8]) -> ArchiveKind {
    let has = |offset: usize, bytes: &[u8]| start.get(offset..).is_some_and(|s| s.starts_with(bytes));
    if has(0, ZIP_HEADER) {
        ArchiveKind::Zip
    } else if has(0, b"Rar!\x1a\x07") {
        ArchiveKind::Rar
    } else if has(0, b"7z\xbc\xaf\x27\x1c") {
        ArchiveKind::SevenZip
    } else if has(257, b"ustar") {
        ArchiveKind::Tar
    } else {
        ArchiveKind::Other
    }
}
/// Whether a file that is opened with the app is a comic and not a backup. `start` has its first 1024 bytes.
#[uniffi::export]
pub fn is_comic_file(start: Vec<u8>) -> bool {
    match kind_from_header(&start) {
        // The first file of a zipped backup is a list without an extension, or JSON.
        ArchiveKind::Zip => {
            let length = start.get(26..28).map_or(0, |l| u16::from_le_bytes([l[0], l[1]]) as usize);
            let first_name = String::from_utf8_lossy(start.get(30..30 + length).unwrap_or_default()).into_owned();
            first_name.ends_with('/') || first_name == "mimetype" || file_extension(first_name.rsplit('/').next().unwrap_or_default()).is_some_and(|e| e != "json")
        }
        ArchiveKind::Other => is_pdf_header(&start),
        _ => true,
    }
}
fn read_header(path: &Path) -> Result<Vec<u8>> {
    let mut start = vec![];
    File::open(path)?.take(1024).read_to_end(&mut start)?;
    Ok(start)
}
/// Whether the file is a PDF. The app has to render its pages into a folder and add that.
#[uniffi::export]
pub fn is_pdf_file(path: String) -> bool {
    read_header(Path::new(&path)).is_ok_and(|start| is_pdf_header(&start))
}
fn is_pdf_header(start: &[u8]) -> bool {
    // Some files have a few other bytes before the header.
    start.windows(5).any(|w| w == b"%PDF-")
}

/// Limits for rendering a PDF, because a small file can have an endless number of pages.
#[derive(Debug, uniffi::Record)]
pub struct PdfLimits {
    pub max_page_count: u32,
    /// The size of all rendered pages together.
    pub max_byte_count: u64,
}
#[uniffi::export]
pub fn pdf_limits() -> PdfLimits {
    PdfLimits { max_page_count: 2000, max_byte_count: 1 << 30 }
}

/// How large to draw a page of a PDF, in pixels.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct PdfPageSize {
    pub width: u32,
    pub height: u32,
}
/// The size for a page with these proportions. `None` for a page without an area.
#[uniffi::export]
pub fn pdf_page_size(width: f64, height: f64) -> Option<PdfPageSize> {
    // Some pages are one long strip.
    let (max_width, max_height) = (1600.0, 10_000.0);
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    let scale = f64::min(max_width / width, max_height / height);
    let size = |side: f64| ((side * scale).round() as u32).max(1);
    Some(PdfPageSize { width: size(width), height: size(height) })
}

/// What to add from a folder that the user has picked.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct FolderContents {
    /// The files that can contain chapters, sorted by name.
    pub files: Vec<String>,
    /// Whether the images in the folder itself are a chapter.
    pub is_chapter: bool,
}
/// `names` are the files in the folder itself, without those in subfolders.
#[uniffi::export]
pub fn folder_contents(names: Vec<String>) -> FolderContents {
    let names: Vec<_> = names.into_iter().filter(|n| !n.starts_with('.')).collect();
    let image_count = names.iter().filter(|n| is_image_name(n)).count();
    let mut files: Vec<_> = names.into_iter().filter(|n| is_archive_name(n) || matches!(file_extension(n).as_deref(), Some("epub" | "pdf"))).collect();
    files.sort_by_cached_key(|n| natural_sort_key(n));
    // A single image, or images next to archives, are covers.
    FolderContents { is_chapter: files.is_empty() && image_count > 1, files }
}

pub(super) struct CbzWriter {
    zip: ZipWriter<BufWriter<File>>,
    names: HashSet<String>,
    /// How many bytes may still be unpacked, because a small file can unpack to a huge one.
    remaining_bytes: u64,
}
impl CbzWriter {
    pub fn new(to: &Path, remaining_bytes: u64) -> Result<Self> {
        Ok(Self { zip: ZipWriter::new(BufWriter::new(File::create(to)?)), names: HashSet::new(), remaining_bytes })
    }
    /// Returns the number of bytes that are left of the limit.
    pub fn finish(self) -> Result<u64> {
        self.zip.finish().map_err(zip_error)?.into_inner().map_err(|e| CoreError::from(e.into_error()))?;
        Ok(self.remaining_bytes)
    }
    /// Counts bytes that were unpacked but not written.
    fn consume(&mut self, size: u64) -> Result<()> {
        self.remaining_bytes = self.remaining_bytes.checked_sub(size).ok_or_else(too_large_error)?;
        Ok(())
    }
    fn is_relevant(name: &str) -> bool {
        is_image_name(name) || is_archive_name(name) || is_comic_info(name)
    }
    pub fn add(&mut self, name: &str, data: &mut dyn Read) -> Result<()> {
        self.write_entry(name, |to| std::io::copy(data, to).map(drop).map_err(unpack_error))
    }
    fn write_entry(&mut self, name: &str, write: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<()> {
        // If a name is repeated, the first file is used, as in other programs.
        let is_new = self.names.insert(name.to_owned());
        if is_new {
            // Images are stored without compression: it wouldn't save space, and they load faster.
            self.zip.start_file(name, SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true)).map_err(zip_error)?;
        }
        let mut limited = LimitedWriter { zip: is_new.then_some(&mut self.zip), remaining_bytes: &mut self.remaining_bytes, is_full: false };
        let result = write(&mut limited);
        if limited.is_full { Err(too_large_error()) } else { result }
    }
}
/// Fails when more than the remaining bytes are written, before it writes any of the excess data.
struct LimitedWriter<'a> {
    zip: Option<&'a mut ZipWriter<BufWriter<File>>>,
    remaining_bytes: &'a mut u64,
    is_full: bool,
}
impl Write for LimitedWriter<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.len() as u64 > *self.remaining_bytes {
            self.is_full = true;
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        let size = match &mut self.zip {
            Some(to) => to.write(data)?,
            None => data.len(),
        };
        *self.remaining_bytes -= size as u64;
        Ok(size)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(crate) fn too_large_error() -> CoreError {
    CoreError::source_fault(SourceFault::FileTooLarge)
}

/// Converts the file or folder at `from` to a CBZ at `to`. Returns how many of the `remaining_bytes` are left, or `None` if the file is a ZIP
/// already and nothing was written.
pub(crate) fn convert_to_cbz(from: &Path, to: &Path, remaining_bytes: u64) -> Result<Option<u64>> {
    let pack_contents = match detect_kind(from)? {
        ArchiveKind::Zip => return Ok(None),
        ArchiveKind::Rar => pack_rar,
        ArchiveKind::SevenZip => pack_seven_zip,
        ArchiveKind::Tar => pack_tar,
        ArchiveKind::Book => pack_book,
        ArchiveKind::Folder => pack_folder,
        ArchiveKind::Other => return Err(CoreError::plugin(t::files::OTHER_KIND.get())),
    };
    let mut writer = CbzWriter::new(to, remaining_bytes)?;
    pack_contents(from, &mut writer)?;
    writer.finish().map(Some)
}

fn pack_folder(from: &Path, writer: &mut CbzWriter) -> Result<()> {
    let mut names: Vec<_> = fs::read_dir(from)?.flatten().filter(|f| f.path().is_file()).filter_map(|f| f.file_name().into_string().ok()).collect();
    // Sorted, so that the same images always produce the same file.
    names.sort_by_cached_key(|n| natural_sort_key(n));
    names.into_iter().filter(|n| is_image_name(n) || is_comic_info(n)).try_for_each(|n| writer.add(&n, &mut File::open(from.join(&n))?))
}

fn pack_tar(from: &Path, writer: &mut CbzWriter) -> Result<()> {
    let mut archive = tar::Archive::new(BufReader::new(File::open(from)?));
    for entry in archive.entries().map_err(unpack_error)? {
        let mut entry = entry.map_err(unpack_error)?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        if entry.header().entry_type().is_file() && CbzWriter::is_relevant(&name) {
            writer.add(&name, &mut entry)?;
        }
    }
    Ok(())
}

fn pack_seven_zip(from: &Path, writer: &mut CbzWriter) -> Result<()> {
    use sevenz_rust2::Error;
    let mut write_error = None;
    let mut unpack = |to: &mut CbzWriter| {
        let mut archive = ArchiveReader::new_with_memory_limit(BufReader::new(File::open(from)?), Password::empty(), (MAX_UNPACK_MEMORY >> 10) as usize)?;
        archive.for_each_entries_with_decision(|entry, data| {
            // In a solid archive, skipped files still have to be unpacked, so they count as well.
            write_error = if !entry.is_directory && CbzWriter::is_relevant(&entry.name) { to.add(&entry.name, data) } else { to.consume(entry.size) }.err();
            Ok(if write_error.is_none() { EntryDecision::Continue } else { EntryDecision::Stop })
        })
    };
    let result = unpack(writer);
    if let Some(e) = write_error {
        return Err(e);
    }
    result.map_err(|e| match e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => CoreError::plugin(t::files::LOCKED.get()),
        Error::UnsupportedCompressionMethod(_) | Error::Unsupported(_) | Error::ExternalUnsupported | Error::MaxMemLimited { .. } => CoreError::plugin(t::files::OTHER_PACKING.get()),
        Error::Io(e, _) => unpack_error(e),
        e => CoreError::plugin(t::files::damaged(e)),
    })
}

fn pack_rar(from: &Path, writer: &mut CbzWriter) -> Result<()> {
    use rar_reader::{Archive, Error, Limits};
    let convert_error = |e| match e {
        Error::Io(e) | Error::Output(e) => unpack_error(e),
        Error::Unsupported(Unsupported::EncryptedData | Unsupported::EncryptedHeaders) => CoreError::plugin(t::files::LOCKED.get()),
        Error::Limit(LimitKind::EntrySize | LimitKind::TotalSize | LimitKind::Ratio) => too_large_error(),
        Error::Unsupported(_) | Error::Limit(_) => CoreError::plugin(t::files::OTHER_PACKING.get()),
        Error::NotFirstVolume | Error::MissingVolume(_) | Error::WrongVolume { .. } => CoreError::plugin(t::files::IN_PARTS.get()),
        e => CoreError::plugin(t::files::damaged(e)),
    };
    let mut limits = Limits::default();
    (limits.max_memory, limits.max_entry_size) = (MAX_UNPACK_MEMORY, writer.remaining_bytes);
    let mut archive = Archive::with_limits(BufReader::new(File::open(from)?), limits).map_err(convert_error)?;
    // Counts skipped files too, because a solid archive has to unpack them.
    if archive.entries().iter().fold(0, |total: u64, e| total.saturating_add(e.size)) > writer.remaining_bytes {
        return Err(too_large_error());
    }
    let relevant: Vec<_> = archive.entries().iter().enumerate()
        .filter(|(_, e)| e.is_file() && CbzWriter::is_relevant(&e.name)).map(|(i, e)| (i, e.name.clone())).collect();
    relevant.into_iter().try_for_each(|(i, name)| writer.write_entry(&name, |to| archive.extract(i, to).map(drop).map_err(convert_error)))
}

/// A file that every EPUB has.
const CONTAINER_FILE: &str = "META-INF/container.xml";
/// Packs the images of an EPUB in the order of its pages. Books that mainly consist of text are rejected.
fn pack_book(from: &Path, writer: &mut CbzWriter) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(from)?)).map_err(zip_error)?;
    let mut remaining_bytes = MAX_BOOK_TEXT_BYTES;
    let mut read = |name: &str| -> Result<Vec<u8>> {
        let mut data = vec![];
        let size = zip.by_name(name).map_err(zip_error)?.take(MAX_BOOK_PAGE_BYTES + 1).read_to_end(&mut data).map_err(unpack_error)? as u64;
        remaining_bytes = remaining_bytes.checked_sub(size).filter(|_| size <= MAX_BOOK_PAGE_BYTES).ok_or_else(too_large_error)?;
        Ok(data)
    };
    let no_images = || CoreError::plugin(t::files::NO_PICTURES.get());
    let container = XmlTags::parse(&read(CONTAINER_FILE)?);
    let package_path = container.attributes_of("rootfile").find_map(|m| m.get("full-path")).ok_or_else(no_images)?;
    let package = XmlTags::parse(&read(package_path)?);
    let files: HashMap<_, _> = package.attributes_of("item").filter_map(|m| Some((m.get("id")?, resolve_book_path(package_path, m.get("href")?)?))).collect();
    let (mut images, mut letter_count, mut page_count) = (vec![], 0, 0);
    let mut seen_pages = HashSet::new();
    for file in package.attributes_of("itemref").filter_map(|m| files.get(m.get("idref")?)).filter(|f| seen_pages.insert(*f)) {
        page_count += 1;
        if is_image_name(file) {
            images.push(file.clone());
            continue;
        }
        let page = XmlTags::parse(&read(file)?);
        letter_count += page.letter_count;
        let urls = page.attributes_of("img").filter_map(|m| m.get("src")).chain(page.attributes_of("image").filter_map(|m| m.get("href")));
        images.extend(urls.filter_map(|p| resolve_book_path(file, p)).filter(|p| is_image_name(p)));
    }
    if images.is_empty() || letter_count > MAX_LETTERS_PER_PAGE * page_count || images.len() * 2 < page_count {
        return Err(CoreError::plugin(t::files::A_BOOK_OF_TEXT.get()));
    }
    // Purchased books are often encrypted. Encrypted fonts are common in others and don't matter.
    if let Ok(encryption) = read("META-INF/encryption.xml")
        && XmlTags::parse(&encryption).attributes_of("CipherReference").filter_map(|m| resolve_book_path("", m.get("URI")?)).any(|f| images.contains(&f))
    {
        return Err(CoreError::plugin(t::files::COPY_PROTECTED.get()));
    }
    let is_reversed = package.attributes_of("spine").any(|m| m.get("page-progression-direction").is_some_and(|d| d == "rtl"));
    if is_reversed {
        writer.add("ComicInfo.xml", &mut &b"<ComicInfo><Manga>YesAndRightToLeft</Manga></ComicInfo>"[..])?;
    }
    let mut seen_images = HashSet::new();
    images.retain(|p| seen_images.insert(p.clone()));
    images.iter().enumerate().try_for_each(|(i, p)| {
        writer.add(&format!("{:05}.{}", i + 1, file_extension(p).unwrap_or_default()), &mut zip.by_name(p).map_err(zip_error)?)
    })
}
/// The path within the book of a url that is relative to `page`. `None` if the url leads elsewhere.
fn resolve_book_path(page: &str, url: &str) -> Option<String> {
    let resolved = Url::parse("http://book/").ok()?.join(page).ok()?.join(url).ok()?;
    (resolved.host_str() == Some("book")).then(|| percent_decode_str(resolved.path().trim_start_matches('/')).decode_utf8_lossy().into_owned())
}

/// The tags of an XML or HTML file with their attributes, all without namespaces, and the number of letters of its text.
struct XmlTags {
    tags: Vec<(String, HashMap<String, String>)>,
    letter_count: usize,
}
impl XmlTags {
    /// Parses as much as possible: pages of books often have syntax errors.
    fn parse(data: &[u8]) -> Self {
        let text = String::from_utf8_lossy(data);
        let mut reader = quick_xml::Reader::from_str(&text);
        reader.config_mut().check_end_names = false;
        let mut parsed = Self { tags: vec![], letter_count: 0 };
        let mut is_hidden_text = false;
        while let Ok(event) = reader.read_event() {
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let name = e.local_name().as_ref().to_owned();
                    is_hidden_text = matches!(name.as_str(), "title" | "style" | "script");
                    let attributes = e.attributes().with_checks(false).flatten()
                        .filter_map(|a| Some((a.key.local_name().as_ref().to_owned(), a.normalized_value(XmlVersion::Implicit1_0).ok()?.into_owned()))).collect();
                    parsed.tags.push((name, attributes));
                }
                Event::End(_) => is_hidden_text = false,
                Event::Text(text) if !is_hidden_text => parsed.letter_count += text.xml10_content().chars().filter(|c| !c.is_whitespace()).count(),
                Event::Eof => break,
                _ => {}
            }
        }
        parsed
    }
    fn attributes_of(&self, name: &str) -> impl Iterator<Item = &HashMap<String, String>> {
        self.tags.iter().filter(move |(n, _)| n == name).map(|(_, values)| values)
    }
}

/// Turns IO errors from unpacking into "The file is damaged", unless they have another known cause.
pub(super) fn unpack_error(e: std::io::Error) -> CoreError {
    match CoreError::from(e) {
        CoreError::Internal { reason } => CoreError::plugin(t::files::damaged(reason)),
        e => e,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Encodes a number as RAR 5 does: seven bits per byte, and a bit that says whether more bytes follow.
    fn encode_size(mut rest: usize) -> Vec<u8> {
        let mut bytes = vec![];
        while rest > 127 {
            bytes.push(rest as u8 | 128);
            rest >>= 7;
        }
        bytes.push(rest as u8);
        bytes
    }
    /// An uncompressed RAR 5 archive.
    fn rar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let block = |body: Vec<u8>| {
            let sized = [vec![body.len() as u8], body].concat();
            let mut sum = flate2::Crc::new();
            sum.update(&sized);
            [sum.sum().to_le_bytes().to_vec(), sized].concat()
        };
        let mut rar = b"Rar!\x1a\x07\x01\0".to_vec();
        rar.extend(block(vec![1, 0, 0]));
        for (name, data) in files {
            let mut sum = flate2::Crc::new();
            sum.update(data);
            let size = encode_size(data.len());
            rar.extend(block([&[2, 2][..], &size, &[4], &size, &[0], &sum.sum().to_le_bytes(), &[0, 1, name.len() as u8], name.as_bytes()].concat()));
            rar.extend(*data);
        }
        rar.extend(block(vec![5, 0, 0]));
        rar
    }
    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(std::io::Cursor::new(vec![]));
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    fn convert(data: &[u8]) -> Result<Vec<(String, String)>> {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), data).unwrap();
        convert_path(&dir.path().join("a"))
    }
    fn convert_path(from: &Path) -> Result<Vec<(String, String)>> {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("b");
        assert!(convert_to_cbz(from, &to, if from.is_dir() { u64::MAX } else { crate::sources::comic_archives::max_unpacked_bytes(from)? })?.is_some());
        let mut zip = ZipArchive::new(File::open(to).unwrap()).unwrap();
        Ok((0..zip.len()).map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().to_owned(), text)
        }).collect())
    }
    fn owned(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn archives_of_all_kinds_are_read() {
        let files: [(&str, &[u8]); 4] = [("v1/2.jpg", b"two"), ("read me.txt", b"no"), ("v1/1.png", b"one"), ("ComicInfo.xml", b"<ComicInfo/>")];
        let expected = owned(&[("v1/2.jpg", "two"), ("v1/1.png", "one"), ("ComicInfo.xml", "<ComicInfo/>")]);
        assert_eq!(convert(&rar_of(&files)).unwrap(), expected);

        let mut tar = tar::Builder::new(vec![]);
        for (name, data) in files {
            let mut header = tar::Header::new_ustar();
            header.set_size(data.len() as u64);
            tar.append_data(&mut header, name, data).unwrap();
        }
        assert_eq!(convert(&tar.into_inner().unwrap()).unwrap(), expected);

        // A solid archive made with 7-Zip.
        let archive = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, SEVEN_ZIP).unwrap();
        assert_eq!(convert(&archive).unwrap(), owned(&[("ComicInfo.xml", "<ComicInfo/>"), ("v1/1.png", "one"), ("v1/2.jpg", "two")]));
    }
    const SEVEN_ZIP: &str = "N3q8ryccAASVWZ1VuwAAAAAAAAAiAAAAAAAAAFO38iwBABM8Q29taWNJbmZvLz5ub29uZXR3bwAAAIEzB64Pz4CuDA/r6py/Nj3+cG8h8hEFhOR6sQIXzvEgcHGAUOZU0JMwYT1BgsOmM9idiRC7cCJZBZOJe/mQ3gJ0tUxzu4l4c/PZ++93ea5W7zqrthJrY8I+jUOx5Wpm3573GJW/6ce4rBrnCAAXrna9wkkgo59B+27tkltXlUpuxFxj+bLnIH16HgV0tsG20ucSRWjXIicudGuwOa7fAAAAFwYYAQmAowAHCwEAASMDAQEFXQAQAAAMgOoKARdck/YAAA==";

    #[test]
    fn comic_files_are_told_from_backups() {
        let zip = |first: &str| is_comic_file(zip_of(&[(first, "x"), ("z.jpg", "x")]).into_iter().take(1024).collect());
        assert!(["1.jpg", "a/b.PNG", "ComicInfo.xml", "mimetype"].map(zip).iter().all(|is| *is));
        assert!(!["__LIBRARY_MANGA_V4-1", "index", "index.json", "v1.2/history"].map(zip).iter().any(|is| *is));
        assert!(is_comic_file(rar_of(&[("1.jpg", b"x")])) && is_comic_file(b"%PDF-1.7".into()));
        assert!([&b"\x1f\x8b\x08 a backup"[..], b"title,chapter", b"{}", b"", ZIP_HEADER].iter().all(|start| !is_comic_file(start.to_vec())));
    }

    #[test]
    fn damaged_and_locked_archives_report_errors() {
        let mut rar = rar_of(&[("1.jpg", b"one")]);
        let index = rar.windows(3).rposition(|w| w == b"one").unwrap();
        rar[index] = b'x';
        let error = |data: &[u8]| convert(data).unwrap_err().to_string();
        assert!(error(&rar).contains("damaged"));
        assert!(error(b"%PDF-1.7").contains("kind of file"));
        assert!(error(b"").contains("kind of file"));
        assert!(error(b"7z\xbc\xaf\x27\x1c and nothing else that makes sense to anyone").contains("damaged"));
    }

    #[test]
    fn unpacking_is_size_limited() {
        const MANY: usize = 40 << 20;
        let error = |data: &[u8]| convert(data).unwrap_err().to_string();
        let zeros = vec![0; MANY];
        // Images count, and so do skipped files before them.
        for names in [&["1.jpg"][..], &["1.txt", "2.jpg"]] {
            let mut archive = sevenz_rust2::ArchiveWriter::new(std::io::Cursor::new(vec![])).unwrap();
            for name in names {
                archive.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(&zeros[..])).unwrap();
            }
            let archive = archive.finish().unwrap().into_inner();
            assert!(archive.len() < 1 << 20 && error(&archive).contains("too large"), "{names:?}");
        }
        // The error stays, even if a small file follows the large ones.
        let mut archive = sevenz_rust2::ArchiveWriter::new(std::io::Cursor::new(vec![])).unwrap();
        for (name, data) in [("1.jpg", &zeros[..]), ("2.jpg", &zeros[..]), ("3.jpg", b"three")] {
            archive.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(data)).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&from, archive.finish().unwrap().into_inner()).unwrap();
        assert!(convert_to_cbz(&from, &to, 1 << 20).unwrap_err().to_string().contains("too large"));
        assert!(fs::metadata(&to).unwrap().len() <= (1 << 20) + 200, "writing stops at the limit");

        let text = String::from_utf8(vec![b' '; 3 << 20]).unwrap();
        let container = r#"<container><rootfiles><rootfile full-path="a.opf"/></rootfiles></container>"#;
        let book = |pages: usize, spine: &str, page: &str| {
            let items: String = (0..pages).map(|i| format!(r#"<item id="{i}" href="{i}.xhtml"/>"#)).collect();
            let package = format!("<package><manifest>{items}</manifest><spine>{spine}</spine></package>");
            let names: Vec<_> = (0..pages).map(|i| format!("{i}.xhtml")).collect();
            let files = [(CONTAINER_FILE, container), ("a.opf", package.as_str()), ("1.jpg", "one")].into_iter().chain(names.iter().map(|n| (n.as_str(), page)));
            zip_of(&files.collect::<Vec<_>>())
        };
        assert!(error(&book(1, r#"<itemref idref="0"/>"#, &text)).contains("too large"));
        let all: String = (0..70).map(|i| format!(r#"<itemref idref="{i}"/>"#)).collect();
        assert!(error(&book(70, &all, &text[..1 << 20])).contains("too large"));
        let repeated = book(1, &r#"<itemref idref="0"/>"#.repeat(1000), &format!(r#"<img src="1.jpg"/>{}"#, &text[..1 << 20]));
        assert_eq!(convert(&repeated).unwrap(), owned(&[("00001.jpg", "one")]));
    }

    /// Ignored because it is slow.
    #[test]
    #[ignore]
    fn large_volumes_in_a_rar_are_added() {
        let volume = vec![7; 260 << 20];
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&from, rar_of(&[("1.cbz", &volume), ("2.jpg", b"two")])).unwrap();
        assert_eq!(convert_to_cbz(&from, &to, 300 << 20).unwrap(), Some((40 << 20) - 3));
        assert_eq!(ZipArchive::new(File::open(to).unwrap()).unwrap().by_name("1.cbz").unwrap().size(), 260 << 20);
    }

    #[test]
    fn image_books_keep_their_page_order() {
        let package = |more: &str| format!(r#"<package><metadata><title>{}</title></metadata><manifest>
            <item id="c" href="a%20page.xhtml"/><item id="a" href="sub/first.xhtml"/><item id="p" href="img/3.webp"/>{more}</manifest>
            <spine page-progression-direction="rtl"><itemref idref="a"/><itemref idref="c"/><itemref idref="p"/></spine></package>"#, "long ".repeat(500));
        let container = r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#;
        let book = |first: &str, extra: &[(&str, &str)]| {
            let package = package("");
            let mut files = vec![
                ("mimetype", "application/epub+zip"), (CONTAINER_FILE, container), ("OEBPS/content.opf", package.as_str()), ("OEBPS/sub/first.xhtml", first),
                ("OEBPS/a page.xhtml", r#"<html><title>x</title><body><svg:svg><svg:image xlink:href="./img/1.jpg"/></svg:svg></body></html>"#),
                ("OEBPS/img/1.jpg", "second"), ("OEBPS/img/2.JPG", "first"), ("OEBPS/img/3.webp", "third"), ("OEBPS/img/never shown.png", "no"),
            ];
            files.extend(extra);
            convert(&zip_of(&files))
        };
        let first = r#"<html><body><p>&nbsp;<br></p><img alt="A &amp; B" src="../img/2.JPG"><img src="https://site.example/x.jpg"/></body></html>"#;
        let pages = book(first, &[]).unwrap();
        assert!(pages[0].1.contains("YesAndRightToLeft"));
        assert_eq!(pages[1..], owned(&[("00001.jpg", "first"), ("00002.jpg", "second"), ("00003.webp", "third")]));

        let text = format!("<html><p>{}</p></html>", "word ".repeat(1000));
        assert!(book(&text, &[]).unwrap_err().to_string().contains("text"));
        let lock = |file: &str| format!(r#"<encryption><EncryptedData><CipherData><CipherReference URI="{file}"/></CipherData></EncryptedData></encryption>"#);
        assert!(book(first, &[("META-INF/encryption.xml", &lock("OEBPS/img/1.jpg"))]).unwrap_err().to_string().contains("protected"));
        assert!(book(first, &[("META-INF/encryption.xml", &lock("OEBPS/a.ttf"))]).is_ok());
    }

    #[test]
    fn image_folders_become_chapters() {
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let contents = |all: &[&str]| folder_contents(names(all));
        assert_eq!(contents(&["10.cbz", "9.CBR", "cover.jpg", "back.jpg", ".x.cbz", "b.epub", "a.txt"]), FolderContents { files: names(&["9.CBR", "10.cbz", "b.epub"]), is_chapter: false });
        assert_eq!((contents(&["cover.jpg"]).is_chapter, contents(&["1.jpg", "2.jpg", "a.txt"]).is_chapter), (false, true));

        let dir = tempfile::tempdir().unwrap();
        for name in ["10.jpg", "9.jpg", "a.txt"] {
            fs::write(dir.path().join(name), name).unwrap();
        }
        fs::create_dir(dir.path().join("inside.jpg")).unwrap();
        assert_eq!(convert_path(dir.path()).unwrap(), owned(&[("9.jpg", "9.jpg"), ("10.jpg", "10.jpg")]));
    }

    #[test]
    fn pages_of_a_pdf_fit_into_the_largest_size() {
        let size = |width, height| pdf_page_size(width, height).map(|size| (size.width, size.height));
        assert_eq!(size(595.0, 842.0), Some((1600, 2264)), "small ones grow");
        assert_eq!(size(1000.0, 50_000.0), Some((200, 10_000)), "one long strip");
        assert_eq!(size(1.0, 1e9), Some((1, 10_000)));
        assert_eq!((size(0.0, 10.0), size(10.0, f64::NAN)), (None, None));
    }
}
