//! Series and chapters as sources tell about them.


use crate::Vendetta;
use crate::dates::iso;
use crate::error::Result;
use crate::library::searching::number;
use crate::model::*;
use crate::reader::leaves::direction_of;
use crate::series::chapters::{Upload, Uploads};
use crate::series::form::SeriesForm;
use crate::sources::catalogue::shown;
use crate::sources::matching::SourceChapter;
use crate::store::now;
use crate::t;
use super::*;
use super::browsing::*;

impl Vendetta {
    pub(super) async fn source_series(&self, series: String) -> Result<SeriesPage> {
        let link = self.link_in_use(&series)?;
        let details = self.provider(link.place)?.details(&link).await?;
        let own = details.link.clone();
        if series_id(own.place, &own.source, &own.manga) == series {
            self.store.remember_series(&[(series.clone(), own.clone())])?;
        }
        let source = self.source(&key(link.place, &link.source)).await;
        let source_name = source.as_ref().map_or(link.source_name.clone(), title);
        let name = if own.title.is_empty() { link.title.clone() } else { own.title.clone() };

        let status = details.status;
        let mut rows: Vec<_> = status.map(|s| MetadataRow { label: t::everything::STATUS.get().into(), value: Some(s.into()), chips: vec![] }).into_iter().collect();
        if let Ok(source) = &source {
            let chip = Chip { text: source_name.clone(), image: source.icon.clone(), action: Some(open(source)), ..Default::default() };
            rows.push(MetadataRow { label: t::everything::SOURCE.get().into(), value: None, chips: vec![chip] });
        }
        let filters = match &source {
            Ok(s) if !details.genres.is_empty() => shown(&self.raw_filters(s).await.unwrap_or_default()),
            _ => vec![],
        };
        let place = key(link.place, &link.source);
        let tags = details.genres.iter().map(|g| Chip { text: g.clone(), action: Some(by_genre(&place, &filters, g)), ..Default::default() }).collect();
        let known = self.store.library(BUILT_IN)?.into_iter().find(|e| e.item.id == series);
        let form = SeriesForm {
            kind: Some(Chip { text: source_name, ..Default::default() }),
            status: status.map(|s| if s == t::filters::ONGOING.get() { Publication::Releasing } else { Publication::Completed }),
            status_text: status.map(Into::into),
            writers: details.authors.iter().map(|name| Person { name: name.clone(), ..Default::default() }).collect(),
            chapters: Some(source.as_ref().ok().map(|s| s.language.clone()).filter(|l| l != "all").into_iter().collect()),
            description: details.description,
            details: rows,
            tags,
            info: SeriesInfo {
                id: series,
                title: name,
                authors: details.authors,
                cover: own.cover,
                url: details.url,
                latest_chapter: known.and_then(|e| e.item.chapter),
                mature: source.is_ok_and(|s| s.mature),
                reading: details.direction.or(direction_of(&details.genres)),
                genres: details.genres,
                ..Default::default()
            },
            ..Default::default()
        };
        Ok(form.page(t::everything::OPEN_PAGE.get()))
    }
    pub(super) async fn source_uploads(&self, series: String) -> Result<Uploads> {
        let link = self.link_in_use(&series)?;
        let chapters = self.source_chapters(link, true).await?;
        if self.note_chapters(&series, &chapters)? {
            // The reader sees them now, so they are no news.
            self.remember_latest(BUILT_IN)?;
        }
        Ok(uploads(&chapters))
    }
}

pub(crate) fn uploads(chapters: &[SourceChapter]) -> Uploads {
    // Where the first chapter of a volume isn't after the last one of the volume before it.
    let places: Vec<_> = chapters.iter().filter_map(|c| Some((number(c.volume.as_deref())?, number(c.number.as_deref())?))).collect();
    let volumes_restart = places.windows(2).any(|w| w[0].0 > w[1].0 && w[0].1 <= 1.0 && w[1].1 > 1.0);
    let one = |c: &SourceChapter| Upload {
        id: c.id.clone(),
        number: c.number.clone(),
        volume: c.volume.clone(),
        title: chapter_title(&c.name, c.number.as_deref().or(c.volume.as_deref())),
        groups: c.group.iter().cloned().collect(),
        official: false,
        released_at: c.released_at.map(iso),
        url: None,
        stats: vec![],
    };
    Uploads { uploads: chapters.iter().map(one).collect(), volumes_restart }
}

/// "Rain" from "Vol.3 Ch.12 - Rain". Sources put everything into the name.
pub(super) fn chapter_title(name: &str, number: Option<&str>) -> Option<String> {
    let edge = |c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | ':' | '.' | ',' | '|' | '~');
    let Some(number) = number else { return Some(name.trim().to_owned()).filter(|n| !n.is_empty()) };
    let mut rest = name.trim();
    loop {
        // By bytes, because lower case can have another length.
        let word = ["volume", "vol", "chapter", "chap", "ch", "episode", "ep", "#", ""].into_iter()
            .find(|w| rest.get(..w.len()).is_some_and(|start| start.eq_ignore_ascii_case(w)))
            .unwrap_or_default();
        let after = rest[word.len()..].trim_start_matches(['.', ' ']);
        let digits = after.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(after.len());
        let label = after[..digits].trim_end_matches('.');
        // A bare number has to be this chapter's: "100 Days" is a title.
        let is_label = !label.is_empty() && (!word.is_empty() || crate::series::chapters::plain_number(label) == crate::series::chapters::plain_number(number));
        let ends = after[label.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if !is_label || !ends || (word.is_empty() && after[label.len()..].starts_with(' ') && !after[label.len()..].trim_start().starts_with(edge)) {
            break;
        }
        rest = after[label.len()..].trim_start_matches(edge);
    }
    Some(rest.trim().to_owned()).filter(|t| !t.is_empty())
}

/// The number of the newest chapter, and when it came out.
pub(crate) fn newest(chapters: &[SourceChapter]) -> Option<(String, String)> {
    let numbered = chapters.iter().filter_map(|c| Some((number(c.number.as_deref())?, c)));
    let (number, chapter) = numbered.max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((number.to_string(), iso(chapter.released_at.unwrap_or_else(now))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_come_out_of_names() {
        let title = |name, number| chapter_title(name, Some(number)).unwrap_or_default();
        assert_eq!(title("Vol.3 Ch.12 - Rain", "12"), "Rain");
        assert_eq!(title("Chapter 12: 100 Days", "12"), "100 Days");
        assert_eq!(title("12 - Rain", "12"), "Rain");
        assert_eq!(title("Episode 7", "7"), "");
        assert_eq!(title("100 Days", "100"), "100 Days");
        assert_eq!(title("Chapter of Rain", "3"), "Chapter of Rain");
        assert_eq!(title("Ch.5v2 é", "5"), "Ch.5v2 é");
        assert_eq!(chapter_title("Oneshot", None).as_deref(), Some("Oneshot"));
    }
}
