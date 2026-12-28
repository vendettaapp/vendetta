//! Exports downloaded chapters as CBZ files for other programs and devices.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use quick_xml::escape::escape;

use crate::downloads::DownloadRecord;
use crate::error::{CoreError, Result};
use crate::model::ReadingDirection;
use crate::reader::spreads::direction_from_genres;
use crate::series::chapters::Chapter;
use crate::sources::file_names::parse_file_name;
use crate::sources::archives::CbzWriter;
use crate::{Vendetta, t};

#[uniffi::export]
impl Vendetta {
    /// Exports a downloaded chapter to `folder` as a CBZ and returns the file name. An existing file with that name is replaced.
    pub fn save_chapter(&self, tracker: String, series: String, chapter: String, folder: String) -> Result<String> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let not_downloaded = || CoreError::plugin(t::downloads::NOT_HERE.get());
        let downloads = self.store.downloads(Some((&tracker, &series)))?;
        let index = downloads.iter().position(|download| download.chapter.id == chapter).ok_or_else(not_downloaded)?;
        let files = self.downloaded_chapter(tracker, series, chapter)?.ok_or_else(not_downloaded)?;
        let download = &downloads[index];
        let volume = known_volume(download);
        let names = downloads[..=index].iter().map(|download| file_name(&download.item.title, known_volume(download), &download.chapter));
        let name = unique_file_names(names).pop().unwrap_or_default() + ".cbz";
        let (path, temporary) = (Path::new(&folder).join(&name), Path::new(&folder).join(format!("{name}.part")));
        let written = (|| {
            let mut writer = CbzWriter::new(&temporary, u64::MAX)?;
            let direction = direction_from_genres(&download.item.genres);
            writer.add("ComicInfo.xml", &mut comic_info_xml(&download.item.title, volume, &download.chapter, direction).as_bytes())?;
            for (i, page) in files.files.iter().enumerate() {
                let mut file = File::open(page)?;
                let mut start = vec![];
                file.by_ref().take(16).read_to_end(&mut start)?;
                writer.add(&format!("{:04}.{}", i + 1, image_extension(&start)), &mut start.as_slice().chain(file))?;
            }
            writer.finish()?;
            Ok(fs::rename(&temporary, &path)?)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written.map(|()| name)
    }
}

/// The volume of a chapter. The source often has one if the tracker doesn't.
fn known_volume(download: &DownloadRecord) -> Option<&str> {
    download.chapter.volume.as_deref().or(download.source.as_ref()?.1.volume.as_deref())
}

/// The file extension for an image, based on its first bytes.
fn image_extension(start: &[u8]) -> &'static str {
    match start {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => "avif",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "heic",
        [0xff, 0x0a, ..] | [0, 0, 0, 0x0c, b'J', b'X', b'L', ..] => "jxl",
        _ => "jpg",
    }
}

/// Numbers repeated names, such as those of one chapter from two groups, so that no file replaces another. Ignores case, as some file
/// systems do.
fn unique_file_names(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut used = HashSet::new();
    let unique_name = |name: String| {
        let numbered = (2..).map(|n| format!("{name} ({n})"));
        [name.clone()].into_iter().chain(numbered).find(|n| used.insert(n.to_lowercase())).unwrap_or(name)
    };
    names.map(unique_name).collect()
}

/// Adds leading zeros so that names sort by number: "007", "010.5".
fn pad_number(number: &str, length: usize) -> String {
    let whole = number.split('.').next().unwrap_or(number).len();
    format!("{}{number}", "0".repeat(length.saturating_sub(whole)))
}
/// A name that `file_names` can parse and every file system accepts, without the extension. Removes path separators, because the texts come
/// from sources and must not lead to another folder.
fn file_name(series: &str, volume: Option<&str>, chapter: &Chapter) -> String {
    // File names are limited to 255 bytes.
    let sanitize = |text: &str, max_bytes: usize| {
        let clean: String = text.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
        let mut clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        while clean.len() > max_bytes {
            clean.pop();
        }
        clean.trim_matches(['.', ' ']).to_owned()
    };
    let mut name = sanitize(series, 120);
    let number_text = |number: Option<&str>, length: usize| number.map(|n| sanitize(n, 20)).filter(|n| !n.is_empty()).map(|n| pad_number(&n, length));
    let (volume, number) = (number_text(volume, 2), number_text(chapter.number.as_deref(), 3));
    volume.iter().for_each(|v| name += &format!(" v{v}"));
    number.iter().for_each(|n| name += &format!(" c{n}"));
    // A chapter without a number, such as an extra of a volume, is identified by its name.
    let title = chapter.title.clone().or_else(|| {
        let parsed = parse_file_name(&chapter.name);
        number.is_none().then_some(if parsed.volume.is_some() || parsed.number.is_some() { parsed.title } else { chapter.name.clone() })
    });
    title.iter().map(|t| sanitize(t, 80)).filter(|t| !t.is_empty()).for_each(|t| name += &format!(" - {t}"));
    // Nothing is left of a series that is only called "?".
    if name.is_empty() { "chapter".into() } else { name.trim().to_owned() }
}

/// The contents of ComicInfo.xml, which other programs read.
fn comic_info_xml(series: &str, volume: Option<&str>, chapter: &Chapter, direction: Option<ReadingDirection>) -> String {
    let title = chapter.title.as_deref().or_else(|| chapter.number.is_none().then_some(chapter.name.as_str()));
    let manga = (direction == Some(ReadingDirection::RightToLeft)).then_some("YesAndRightToLeft");
    let fields = [
        ("Title", title), ("Series", Some(series)), ("Number", chapter.number.as_deref()), ("Volume", volume),
        ("LanguageISO", Some(chapter.language.as_str()).filter(|l| !l.is_empty())), ("Manga", manga),
    ];
    let fields: String = fields.into_iter().filter_map(|(name, value)| Some(format!("<{name}>{}</{name}>", escape(value?)))).collect();
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ComicInfo>{fields}</ComicInfo>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_include_volume_and_chapter() {
        let chapter = |number: Option<&str>, title: Option<&str>, name: &str| Chapter {
            number: number.map(str::to_owned), title: title.map(str::to_owned), name: name.into(), ..Default::default()
        };
        assert_eq!(file_name("Paper: Boats?", Some("2"), &chapter(Some("10.5"), Some("A/B..."), "x")), "Paper Boats v02 c010.5 - A B");
        assert_eq!(file_name("Kites", None, &chapter(None, Some("A Day Off"), "A Day Off")), "Kites - A Day Off");
        assert_eq!(file_name("Kites", Some("3"), &chapter(None, None, "Vol.3")), "Kites v03");
        assert_eq!(file_name("Kites", Some("1"), &chapter(None, None, "Vol. 1 Omake")), "Kites v01 - Omake");
        assert_eq!(file_name("Kites", Some("1"), &chapter(None, Some("Afterword"), "Vol. 1 Afterword")), "Kites v01 - Afterword");
        assert_eq!(file_name("Kites", Some("../.."), &chapter(Some("../1/2"), None, "x")), "Kites c1 2");
        assert!(file_name(&"長い".repeat(200), None, &chapter(Some("1"), Some(&"長い".repeat(200)), "x")).len() < 230);
        assert_eq!(file_name("???", None, &chapter(None, Some("..."), "...")), "chapter");
        let all = ["Kites - Extra", "Kites - extra", "Kites - Extra (2)", "Kites - Extra (2)", "Kites"].map(str::to_owned);
        assert_eq!(unique_file_names(all.into_iter()), ["Kites - Extra", "Kites - extra (2)", "Kites - Extra (2) (2)", "Kites - Extra (2) (3)", "Kites"]);
        let parsed = parse_file_name("Paper Boats v02 c010.5 - A B");
        assert_eq!((parsed.series.as_str(), parsed.volume.as_deref(), parsed.number.as_deref(), parsed.title.as_str()), ("Paper Boats", Some("2"), Some("10.5"), "A B"));
    }
}
