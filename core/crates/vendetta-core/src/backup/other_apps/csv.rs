//! Parses lists that users keep themselves: CSV files from a spreadsheet or a site, and text with one title per line. Also exports the library as CSV.

use crate::error::Result;
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::sources::chapter_matching::comparison_key;
use crate::texts::{languages, with_language};
use crate::{LibraryEntry, TrackingStatus, t};
use super::*;

/// The score column of an exported file. The name has the scale, so that a file with only low scores isn't read as a five-star scale.
const SCORE_COLUMN: &str = "Score of 10";

/// Some spreadsheets also accept the wide forms of the signs.
const FORMULA_STARTS: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

/// A line with a longer title is text, not an entry of a list.
const MAX_TITLE_LENGTH: usize = 250;

/// The names that a column can have. If several columns match, the first name in the list wins.
const TITLE_COLUMNS: &[&str] = &["title", "seriestitle", "mangatitle", "name", "seriesname", "series", "manga", "titel", "título", "titulo", "titre", "titolo", "tytuł", "название", "назва", "タイトル", "作品名", "제목", "标题", "標題", "书名", "書名"];
const OTHER_TITLE_COLUMNS: &[&str] = &["othertitles", "alternativetitles", "alttitles", "alternativetitle", "alttitle", "englishtitle", "nativetitle", "romajititle", "originaltitle", "titleenglish", "titlenative", "titleromaji"];
const CHAPTER_COLUMNS: &[&str] = &["chapter", "chapters", "chaptersread", "chapterread", "readchapters", "lastchapterread", "lastreadchapter", "lastchapter", "currentchapter", "mychapters", "progress", "read", "kapitel", "capítulo", "capítulos", "chapitre", "chapitres", "capitolo", "capitoli", "rozdział", "глава", "главы", "розділ", "話数", "巻数", "화", "章节", "章節"];
const STATUS_COLUMNS: &[&str] = &["status", "mystatus", "readingstatus", "liststatus", "list", "shelf", "exclusiveshelf", "bookshelf", "estado", "statut", "stato", "статус", "ステータス", "상태", "状态", "狀態"];
const SCORE_COLUMNS: &[&str] = &["score", "scoreof10", "myscore", "rating", "myrating", "userrating", "bewertung", "wertung", "nota", "puntuación", "voto", "ocena", "оценка", "оцінка", "評価", "평점", "评分", "評分"];
/// Means a score in some languages and a text in others.
const AMBIGUOUS_NOTE_COLUMN: &str = "note";
const NOTE_COLUMNS: &[&str] = &["notes", "mynotes", "mynote", "comment", "comments", "notizen", "notas"];
const VOLUME_COLUMNS: &[&str] = &["volume", "volumesread", "volumeread", "readvolumes", "lastvolumeread", "currentvolume", "myvolumes"];
const START_DATE_COLUMNS: &[&str] = &["started", "startedat", "startdate", "datestarted", "mystartdate"];
const FINISH_DATE_COLUMNS: &[&str] = &["finished", "finishedat", "finishdate", "datefinished", "myfinishdate", "dateread"];
const REREAD_COLUMNS: &[&str] = &["timesreadagain", "rereads", "timesreread"];

pub(super) fn parse(contents: &Contents) -> Result<Option<ImportedLibrary>> {
    let Contents::Text(data) = contents else { return Ok(None) };
    let text = std::str::from_utf8(data).map_err(|_| unknown_format())?.trim_start_matches('\u{feff}');
    if text.contains('\0') {
        return Err(unknown_format());
    }
    let first_line = text.lines().find(|l| !l.trim().is_empty()).ok_or_else(unknown_format)?;
    let separator = [',', ';', '\t'].into_iter().find(|separator| parse_rows(first_line, *separator).first().is_some_and(|row| find_column(row, TITLE_COLUMNS).is_some()));
    let mut series = match separator {
        Some(separator) => series_from_table(&parse_rows(text, separator)),
        None => text.lines().filter(|l| !l.trim().is_empty()).map(series_from_line).collect::<Option<Vec<_>>>().ok_or_else(unknown_format)?,
    };
    if separator.is_none() && series.len() < 2 {
        return Err(unknown_format());
    }
    // Five or more scores that are all at most 5 are read as a five-star scale.
    let scores: Vec<_> = series.iter().filter_map(|s| s.score).filter(|n| *n <= 100.0).collect();
    let highest = scores.iter().copied().fold(0.0, f64::max);
    let factor = if first_line.contains(SCORE_COLUMN) { 1.0 } else if highest > 10.0 { 0.1 } else if highest <= 5.0 && scores.len() >= 5 { 2.0 } else { 1.0 };
    for s in &mut series {
        s.score = s.score.map(|n| n * factor).filter(|n| *n > 0.0 && *n <= 10.0);
    }
    Ok(Some(ImportedLibrary { app: t::import::YOUR_LIST.get(), series, ..Default::default() }))
}

/// Writes a library as CSV, with column names that other apps and sites understand. `max_score` is the highest score of the tracker.
pub(in crate::backup) fn write_csv(library: &[LibraryEntry], max_score: f64) -> String {
    let names = ["Title", "Other Titles", "Status", "Chapter", "Volume", SCORE_COLUMN, "Started", "Finished", "Times Read Again", "Note"].map(str::to_owned);
    let rows = library.iter().map(|e| {
        let (item, t) = (&e.item, e.tracking.clone());
        let score = t.score.map(|s| format!("{}", (s * 1000.0 / max_score).round() / 100.0));
        let other_titles: Vec<_> = item.original_title.iter().chain(&item.other_titles).filter(|o| **o != item.title).map(|o| o.replace("; ", ";")).collect();
        [
            Some(item.title.clone()), Some(other_titles.join("; ")), Some(with_language(Some("en"), || t.status.label())), t.chapter, t.volume, score, t.started_at, t.finished_at, t.rereads.map(|n| n.to_string()), t.note,
        ].map(Option::unwrap_or_default)
    });
    let lines = std::iter::once(names).chain(rows).map(|row| row.map(|cell| {
        // A cell that starts like a formula would be run by spreadsheets, and titles come from websites. A tab within quotes prevents it.
        let cell = cell.trim_start();
        let cell = if cell.starts_with(FORMULA_STARTS) { format!("\t{cell}") } else { cell.to_owned() };
        if cell.contains([',', '"', '\n', '\r', '\t']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell }
    }).join(","));
    // Some spreadsheets only recognize UTF-8 with a byte order mark.
    format!("\u{feff}{}\r\n", lines.collect::<Vec<_>>().join("\r\n"))
}

/// Splits CSV into rows and cells. Quoted cells can contain separators and line breaks.
fn parse_rows(text: &str, separator: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (vec![], vec![], String::new());
    let mut is_quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if is_quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if is_quoted || cell.trim().is_empty() => is_quoted = !is_quoted,
            _ if is_quoted => cell.push(c),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell).trim().to_owned());
                rows.push(std::mem::take(&mut row));
            }
            _ if c == separator => row.push(std::mem::take(&mut cell).trim().to_owned()),
            _ => cell.push(c),
        }
    }
    row.push(cell.trim().to_owned());
    rows.push(row);
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

/// The index of the first column that has one of the `accepted` names.
fn find_column(names: &[String], accepted: &[&str]) -> Option<usize> {
    let names: Vec<_> = names.iter().map(|n| comparison_key(n)).collect();
    accepted.iter().find_map(|k| names.iter().position(|n| n == k))
}

fn series_from_table(rows: &[Vec<String>]) -> Vec<ImportedSeries> {
    let Some((names, rows)) = rows.split_first() else { return vec![] };
    let [title, chapter, volume, status, score, started, finished, rereads, notes] =
        [TITLE_COLUMNS, CHAPTER_COLUMNS, VOLUME_COLUMNS, STATUS_COLUMNS, SCORE_COLUMNS, START_DATE_COLUMNS, FINISH_DATE_COLUMNS, REREAD_COLUMNS, NOTE_COLUMNS]
            .map(|accepted| find_column(names, accepted));
    let is_english = names.iter().any(|n| comparison_key(n).contains("title"));
    let ambiguous_note = find_column(names, &[AMBIGUOUS_NOTE_COLUMN]);
    let (score, notes) = if score.is_some() || is_english { (score, ambiguous_note.or(notes)) } else { (ambiguous_note, notes) };
    let other_title_columns: Vec<_> = names.iter().enumerate().filter(|(_, n)| OTHER_TITLE_COLUMNS.contains(&comparison_key(n).as_str())).map(|(i, _)| i).collect();
    rows.iter().filter_map(|row| {
        let cell = |i: Option<usize>| i.and_then(|i| row.get(i)).map(String::as_str).unwrap_or_default();
        // Titles are separated by a semicolon and a space. A semicolon without a space is part of a title.
        let other_titles = other_title_columns.iter().flat_map(|i| cell(Some(*i)).split(['|', '\n'])).flat_map(|t| t.split("; ")).map(|t| t.trim().to_owned());
        // If the title is empty, the first of the other titles is used.
        let mut titles = [cell(title).to_owned()].into_iter().chain(other_titles).filter(|t| !t.is_empty());
        Some(ImportedSeries {
            title: titles.next()?,
            other_titles: titles.collect(),
            tracker_urls: row.iter().filter(|c| c.starts_with("https://") || c.starts_with("http://")).cloned().collect(),
            status: parse_status(cell(status)),
            score: parse_score(cell(score)),
            tracker_chapter: parse_chapter(cell(chapter)),
            volume: parse_chapter(cell(volume)),
            started_at: parse_partial_date(cell(started)),
            finished_at: parse_partial_date(cell(finished)),
            rereads: cell(rereads).parse().ok(),
            note: Some(cell(notes).to_owned()).filter(|n| !n.is_empty()),
            ..Default::default()
        })
    }).collect()
}

/// Parses a line such as "3. One Piece - Chapter 1100". Cells copied from a spreadsheet are separated by tabs.
fn series_from_line(line: &str) -> Option<ImportedSeries> {
    let mut s = ImportedSeries::default();
    for cell in line.split('\t').map(str::trim).filter(|c| !c.is_empty()) {
        if cell.starts_with("https://") || cell.starts_with("http://") {
            s.tracker_urls.push(cell.to_owned());
        } else if s.title.is_empty() && !is_number(cell) {
            let (title, chapter) = split_chapter(strip_list_marker(cell));
            (s.title, s.tracker_chapter) = (title.to_owned(), chapter);
        } else if let Some(status) = parse_status(cell) {
            s.status = Some(status);
        } else if !s.title.is_empty() {
            s.tracker_chapter = s.tracker_chapter.or_else(|| parse_chapter(cell).filter(|_| is_number(cell)));
        }
    }
    // A title can consist of digits only.
    if s.title.is_empty() {
        s.title = line.trim().to_owned();
    }
    (s.title.chars().count() <= MAX_TITLE_LENGTH).then_some(s)
}

/// Removes a list marker such as "3." or "-" from the start of a line.
fn strip_list_marker(line: &str) -> &str {
    let without_digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let after = if without_digits.len() < line.len() { without_digits.strip_prefix(['.', ')']) } else { line.strip_prefix(['-', '*', '•', '–']) };
    after.filter(|r| r.starts_with(' ')).map(str::trim).filter(|r| !r.is_empty()).unwrap_or(line)
}

/// Splits "Title - Chapter 12" into the title and the chapter. The line is returned unchanged if it doesn't end with a chapter.
fn split_chapter(line: &str) -> (&str, Option<f64>) {
    let end = line.trim_end_matches([')', ']', ' ']);
    let start = end.trim_end_matches(is_number_char);
    let Some(number) = parse_chapter(&end[start.len()..]) else { return (line, None) };
    let before = start.trim_end();
    let at = ["chapter", "chap.", "chap", "ch.", "ch", "kapitel", "capítulo", "chapitre", "глава"].iter().find_map(|w| {
        let at = before.len().checked_sub(w.len()).filter(|at| before.is_char_boundary(*at))?;
        (before[at..].to_lowercase() == **w && before[..at].ends_with([' ', '-', ',', ':', '(', '[', '|'])).then_some(at)
    });
    let title = at.map(|at| before[..at].trim_end_matches([' ', '-', '–', '—', ',', ':', '(', '[', '|'])).filter(|t| !t.is_empty());
    title.map_or((line, None), |t| (t, Some(number)))
}

fn is_number_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | ',')
}
fn is_number(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit()) && text.chars().all(is_number_char)
}
/// The first number in "12", "12.5", "12 / 80" and "Ch. 12".
fn first_number(text: &str) -> Option<&str> {
    let text = &text[text.find(|c: char| c.is_ascii_digit())?..];
    Some(text[..text.find(|c| !is_number_char(c)).unwrap_or(text.len())].trim_end_matches(['.', ',']))
}
/// Parses a score. Some languages have a decimal comma.
fn parse_score(text: &str) -> Option<f64> {
    first_number(text)?.replace(',', ".").parse().ok().filter(|n| *n > 0.0)
}
/// Parses a chapter number. Three digits after the last separator are thousands, because spreadsheets can write 1134 as "1,134" or "1.134".
fn parse_chapter(text: &str) -> Option<f64> {
    let number = first_number(text)?;
    let mut parts: Vec<_> = number.split(['.', ',']).collect();
    let last = parts.pop().filter(|p| p.len() != 3 && !parts.is_empty());
    let whole = if last.is_some() { parts.concat() } else { number.replace(['.', ','], "") };
    format!("{whole}.{}", last.unwrap_or("0")).parse().ok().filter(|n| *n > 0.0 && *n < CHAPTER_NUMBER_LIMIT)
}

/// Parses a date with year, month and day in this order. Month and day can be missing. Other orders are ambiguous and rejected.
fn parse_partial_date(text: &str) -> Option<String> {
    let date = text.split(['T', ' ']).next()?.replace('/', "-");
    let mut parts = date.split('-');
    let is_year = parts.next().is_some_and(|y| y.len() == 4 && y.parse::<u32>().is_ok_and(|y| y > 0));
    let is_rest = parts.zip([12, 31]).all(|(part, max)| part.len() == 2 && part.parse::<u32>().is_ok_and(|n| (1..=max).contains(&n)));
    (is_year && is_rest && date.split('-').count() <= 3).then_some(date)
}

/// Parses a status in any language of the app, because exports of earlier versions were localized.
fn parse_status(text: &str) -> Option<TrackingStatus> {
    let name = comparison_key(text);
    if name.is_empty() {
        return None;
    }
    status_from_category(text).or_else(|| languages().into_iter().find_map(|(tag, _)| with_language(Some(tag), || TrackingStatus::ALL.into_iter().find(|s| comparison_key(&s.label()) == name)))).or(match name.as_str() {
        "read" | "done" => Some(TrackingStatus::Completed),
        "current" | "inprogress" => Some(TrackingStatus::Reading),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Vec<ImportedSeries> {
        parse_import(text.as_bytes()).unwrap().series
    }

    #[test]
    fn parses_csv() {
        let series = parse("\u{feff}ID,\"Series Title\",Status,\"Last Chapter Read\",Score,Url\r\n1,\"One, \"\"Two\"\"\nand Three\",Plan to Read,,,\r\n2,Uno,on-hold,12.5 / 80,85,https://site.example/uno\r\n,,,,,\r\n");
        assert_eq!((series.len(), series[0].title.as_str(), series[0].status), (2, "One, \"Two\"\nand Three", Some(TrackingStatus::Planned)));
        assert_eq!((series[1].status, series[1].tracker_chapter, series[1].score), (Some(TrackingStatus::OnHold), Some(12.5), Some(8.5)));
        assert_eq!(series[1].tracker_urls, ["https://site.example/uno"]);
        let series = parse("Titel;Kapitel;Bewertung\nEins;3;5\nZwei;4;3\nDrei;5;1\nVier;6;2\nFünf;7;4");
        assert_eq!((series[0].tracker_chapter, series[0].score, series[1].score), (Some(3.0), Some(10.0), Some(6.0)), "a five-star scale");
    }

    #[test]
    fn written_csv_can_be_parsed() {
        let entry = |title: &str, tracking| LibraryEntry { item: crate::SeriesItem { title: title.into(), other_titles: vec!["Uno".into(), title.into()], ..Default::default() }, ..serde_json::from_value(serde_json::json!({ "item": { "id": "a", "title": "" }, "tracking": tracking })).unwrap() };
        let library: Vec<_> = ["One, \"Two\"", "=1+1", "C", "D", "E"].map(|title| entry(title, serde_json::json!({ "status": "onHold", "chapter": "12.5", "score": 40.0, "note": "Two\nlines" }))).into();
        let text = write_csv(&library, 100.0);
        assert!(text.starts_with("\u{feff}Title,") && !text.contains("\n=") && !text.contains("\"=") );
        let series = parse(&text);
        assert_eq!((series.len(), series[0].title.as_str(), series[0].other_titles.as_slice(), series[1].title.as_str()), (5, "One, \"Two\"", ["Uno".to_owned()].as_slice(), "=1+1"));
        assert_eq!((series[0].status, series[0].tracker_chapter, series[0].score), (Some(TrackingStatus::OnHold), Some(12.5), Some(4.0)));
    }

    #[test]
    fn written_cells_are_never_formulas() {
        let titles = ["=1+1", "+1", "-1", "@a", "\t=1", "\r\n =1", "＝1"];
        let library: Vec<_> = titles.map(|title| serde_json::from_value(serde_json::json!({ "item": { "id": "a", "title": title }, "tracking": { "status": "reading" } })).unwrap()).into();
        let text = write_csv(&library, 10.0);
        for (line, title) in text.lines().skip(1).zip(titles) {
            assert!(line.starts_with(&format!("\"\t{}\",", title.trim())), "{line:?}");
        }
        assert_eq!(parse(&text).iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), titles.map(str::trim), "the tab is removed again");
    }

    #[test]
    fn recognizes_column_names() {
        let series = parse("Title,Other Titles,Status,Volume,Started,Finished,Note\nOne,Steins;Gate; Two|Three,Pausiert,3,2024/02/29,29.02.2024,Read 7 of 9\nTwo,,,,0000-00-00,2025-13-01,");
        assert_eq!((series[0].other_titles.join("+"), series[0].status, series[0].volume), ("Steins;Gate+Two+Three".to_owned(), Some(TrackingStatus::OnHold), Some(3.0)));
        assert_eq!((series[0].started_at.as_deref(), series[0].finished_at.as_deref()), (Some("2024-02-29"), None));
        assert_eq!((series[0].score, series[0].note.as_deref()), (None, Some("Read 7 of 9")), "the note isn't a score");
        assert_eq!((&series[1].started_at, &series[1].finished_at, &series[1].note), (&None, &None, &None));
        assert_eq!(parse("Titre;Note\nUn;7\nDeux;9")[0].score, Some(7.0), "in French, the note is a score");
        // Files that an earlier version exported in any language can be imported.
        for status in TrackingStatus::ALL {
            for (tag, _) in languages() {
                assert_eq!(parse_status(&with_language(Some(tag), || status.label())), Some(status), "{tag}");
            }
        }
    }

    #[test]
    fn parses_one_title_per_line() {
        let series = parse("1. One - Chapter 1100\n2) Seven, Eight (ch. 12.5)\n- 7 Seeds\n86\n\nCatch 22\n3 Lines 12\n");
        let titles_and_chapters: Vec<_> = series.iter().map(|s| (s.title.as_str(), s.tracker_chapter)).collect();
        assert_eq!(titles_and_chapters, [("One", Some(1100.0)), ("Seven, Eight", Some(12.5)), ("7 Seeds", None), ("86", None), ("Catch 22", None), ("3 Lines 12", None)]);
        let series = parse("4\tOne\t12\tDropped\nTwo\t\t3");
        assert_eq!((series[0].title.as_str(), series[0].tracker_chapter, series[0].status, series[1].tracker_chapter), ("One", Some(12.0), Some(TrackingStatus::Dropped), Some(3.0)));
    }

    #[test]
    fn parses_chapter_and_score_formats() {
        let chapter = |text| parse_chapter(text);
        for (text, number) in [("1,134", 1134.0), ("1.134", 1134.0), ("1,134.5", 1134.5), ("12.5", 12.5), ("12,5", 12.5), ("12.25", 12.25), ("Ch. 7.", 7.0), ("7, 8", 7.0), ("1.000.5", 1000.5), ("0.5", 0.5)] {
            assert_eq!(chapter(text), Some(number), "{text}");
        }
        let endless = "9".repeat(400);
        assert_eq!((chapter(&endless), chapter("0"), chapter("none")), (None, None, None));
        let series = parse(&format!("Title,Chapter,Score\nOne,\"1,134\",\"8,25\"\nTwo,{endless},{endless}\nThree,3,9"));
        assert_eq!(series.iter().map(|s| (s.tracker_chapter, s.score)).collect::<Vec<_>>(), [(Some(1134.0), Some(8.25)), (None, None), (Some(3.0), Some(9.0))]);
        let series = parse(&format!("One - Chapter 1,134\nTwo - Chapter {}\nThree\t1,000", &endless[..40]));
        assert_eq!(series.iter().map(|s| s.tracker_chapter).collect::<Vec<_>>(), [Some(1134.0), None, Some(1000.0)]);
    }

    #[test]
    fn rejects_plain_text() {
        for text in ["One title".to_owned(), format!("{}\nand more", "word ".repeat(80)), "Title,Chapter".to_owned()] {
            assert!(parse_import(text.as_bytes()).is_err(), "{text}");
        }
    }
}
