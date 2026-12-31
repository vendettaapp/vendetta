//! The page and the chapters of a series from a source.

use crate::Vendetta;
use crate::dates::format_iso;
use crate::error::Result;
use crate::library::text_search::parse_number;
use crate::model::*;
use crate::reader::spreads::direction_from_genres;
use crate::series::chapters::{ReleaseGroup, Upload, Uploads, normalize_number};
use crate::series::form::SeriesForm;
use crate::sources::catalog::to_app_filters;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::file_names::{leading_number, split_marked_number};
use crate::sources::locked_chapters::LOCK_SIGNS;
use crate::sources::moved_pages::is_page_gone;
use crate::store::now;
use crate::t;
use super::*;
use super::browsing::*;

impl Vendetta {
    pub(super) async fn fetch_series_page(&self, series: String) -> Result<SeriesPage> {
        let link = self.preferred_link(&series)?;
        let (link, details) = match self.provider(link.backend)?.fetch_details(&link).await {
            Ok(details) => (link, details),
            Err(e) if is_page_gone(&e) => {
                let Some(new) = self.replace_gone_page(BUILT_IN, &series, &link).await else { return Err(e) };
                let details = self.provider(new.backend)?.fetch_details(&new).await?;
                (new, details)
            }
            Err(e) => return Err(e),
        };
        let current_link = details.link.clone();
        if series_id(current_link.backend, &current_link.source, &current_link.manga) == series {
            self.store.cache_source_links(&[(series.clone(), current_link.clone())])?;
        }
        let source = self.find_source(&source_key(link.backend, &link.source)).await;
        let source_name = source.as_ref().map_or(link.source_name.clone(), display_name);
        let title = if current_link.title.is_empty() { link.title.clone() } else { current_link.title.clone() };

        let status = details.status;
        let mut rows: Vec<_> = status.map(|s| MetadataRow { label: t::everything::STATUS.get().into(), value: Some(s.into()), chips: vec![] }).into_iter().collect();
        if let Ok(source) = &source {
            rows.push(MetadataRow { label: t::everything::SOURCE.get().into(), value: None, chips: vec![source_chip(source)] });
        }
        let filters = match &source {
            Ok(s) if !details.genres.is_empty() => to_app_filters(&self.fetch_raw_filters(s).await.unwrap_or_default()),
            _ => vec![],
        };
        let key = source_key(link.backend, &link.source);
        let tags = details.genres.iter().map(|g| Chip { text: g.clone(), action: Some(genre_search_action(&key, &filters, g)), ..Default::default() }).collect();
        // They also say which one it is on a tracker.
        let links: Vec<_> = details.links.into_iter().filter(|(_, url)| url.starts_with("http"))
            .map(|(text, url)| Chip { text, action: Some(Action::OpenUrl { url }), ..Default::default() }).collect();
        let entry = self.store.entry(BUILT_IN, &series)?;
        // The cover's url changes when a site moves, and the stored one stops loading.
        if let Some(e) = entry.as_ref().filter(|e| current_link.cover.is_some() && e.item.cover != current_link.cover) {
            self.store.update_item(BUILT_IN, SeriesItem { cover: current_link.cover.clone(), ..e.item.clone() })?;
        }
        let form = SeriesForm {
            kind: Some(Chip { text: source_name, ..Default::default() }),
            status: status.map(|s| if s == t::filters::ONGOING.get() { Publication::Releasing } else { Publication::Completed }),
            status_text: status.map(Into::into),
            writers: details.authors.iter().map(|name| Person { name: name.clone(), ..Default::default() }).collect(),
            chapters: Some(source.as_ref().ok().map(|s| s.language.clone()).filter(|l| l != "all").into_iter().collect()),
            description: details.description,
            details: rows,
            link_groups: if links.is_empty() { vec![] } else { vec![ChipGroup { chips: links, ..Default::default() }] },
            tags,
            info: SeriesInfo {
                id: series,
                title,
                authors: details.authors,
                cover: current_link.cover,
                url: details.url,
                latest_chapter: entry.and_then(|e| e.item.chapter),
                mature: source.is_ok_and(|s| s.is_mature),
                reading: details.direction.or(direction_from_genres(&details.genres)),
                genres: details.genres,
                ..Default::default()
            },
            ..Default::default()
        };
        Ok(form.page(t::everything::OPEN_PAGE.get()))
    }
    pub(super) async fn fetch_uploads(&self, series: String) -> Result<Uploads> {
        let lists = self.fetch_chapter_lists_of(BUILT_IN, &series, &self.source_links(BUILT_IN.to_owned(), series.clone())?).await?;
        if self.save_latest_chapter(&series, &lists)? {
            // The user sees the chapters now, so they need no notification.
            self.mark_series_notified(BUILT_IN, &series)?;
        }
        self.merge_chapter_lists(BUILT_IN, &series, &lists)
    }
}

/// Whether the first chapter of a volume has a lower number than the last one of the volume before it. `chapters` are the newest first.
pub(crate) fn restarts_in_volumes(chapters: &[SourceChapter]) -> bool {
    let numbers: Vec<_> = chapters.iter().filter_map(|c| Some((parse_number(c.volume.as_deref())?, parse_number(c.number.as_deref())?))).collect();
    numbers.windows(2).any(|w| w[0].0 > w[1].0 && w[0].1 <= 1.0 && w[1].1 > 1.0)
}

pub(crate) fn to_uploads(chapters: &[SourceChapter]) -> Uploads {
    let to_upload = |c: &SourceChapter| Upload {
        id: c.id.clone(),
        number: c.number.clone(),
        volume: c.volume.clone(),
        title: parse_chapter_title(&c.name, c.number.as_deref().or(c.volume.as_deref())),
        groups: c.group.iter().map(|name| ReleaseGroup { name: name.clone(), page: None }).collect(),
        official: false,
        released_at: c.released_at.map(format_iso),
        url: None,
        stats: vec![],
        source: None,
    };
    Uploads { uploads: chapters.iter().map(to_upload).collect(), volumes_restart: restarts_in_volumes(chapters), ..Default::default() }
}

/// The title within a chapter's name: "Rain" from "Vol.3 Ch.12 - Rain". Sources only have the whole name.
pub(super) fn parse_chapter_title(name: &str, number: Option<&str>) -> Option<String> {
    let is_separator = |c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | ':' | '.' | ',' | '|' | '~') || LOCK_SIGNS.contains(&c);
    let Some(number) = number else { return Some(name.trim().to_owned()).filter(|n| !n.is_empty()) };
    let mut rest = name.trim_start_matches(|c: char| c.is_whitespace() || LOCK_SIGNS.contains(&c)).trim_end();
    loop {
        let after = match split_marked_number(rest) {
            Some((_, after)) => after,
            None => {
                // A number without a word must be the chapter's number: "100 Days" is a title.
                let label = leading_number(rest);
                let after = &rest[label.len()..];
                let is_start_of_title = after.starts_with(' ') && !after.trim_start().starts_with(is_separator);
                if label.is_empty() || normalize_number(label) != normalize_number(number) || is_start_of_title {
                    break;
                }
                after
            }
        };
        if after.starts_with(char::is_alphanumeric) {
            break;
        }
        rest = after.trim_start_matches(is_separator);
    }
    Some(rest.trim_end_matches(LOCK_SIGNS).trim().to_owned()).filter(|t| !t.is_empty())
}

/// The number and release date of the chapter with the highest number.
pub(crate) fn latest_chapter(chapters: &[SourceChapter]) -> Option<(String, String)> {
    let numbered = chapters.iter().filter_map(|c| Some((parse_number(c.number.as_deref())?, c)));
    let (number, chapter) = numbered.max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((number.to_string(), format_iso(chapter.released_at.unwrap_or_else(now))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_titles_are_parsed() {
        let title = |name, number| parse_chapter_title(name, Some(number)).unwrap_or_default();
        assert_eq!(title("Vol.3 Ch.12 - Rain", "12"), "Rain");
        assert_eq!([title("🔒 Ch.12 - Rain", "12"), title("Chapter 12 🔒", "12"), title("Chapter 12 🔒 Rain", "12"), title("Ch.12 Rain 🔒", "12")], ["Rain", "", "Rain", "Rain"]);
        assert_eq!(title("Chapter 12: 100 Days", "12"), "100 Days");
        assert_eq!(title("12 - Rain", "12"), "Rain");
        assert_eq!(title("Episode 7", "7"), "");
        assert_eq!(title("Band 3 Kapitel 12: Regen", "12"), "Regen");
        assert_eq!(title("第3巻 第12話 雨", "12"), "雨");
        assert_eq!(title("100 Days", "100"), "100 Days");
        assert_eq!(title("Chapter of Rain", "3"), "Chapter of Rain");
        assert_eq!(title("Ch.5v2 é", "5"), "Ch.5v2 é");
        assert_eq!(parse_chapter_title("Oneshot", None).as_deref(), Some("Oneshot"));
    }
}
