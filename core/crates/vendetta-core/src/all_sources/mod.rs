//! The tracker that is part of the app: all reading sources together, with a library on this device, for whoever has no
//! tracker or reads something that theirs doesn't know. It answers the same calls as a plugin, so apps draw it the same way.
//!
//! Its library shows what is saved on the other trackers too. Those series go by `@tracker/id` there. `real` finds out
//! whose they are, and everything that is kept about a series is kept there.

mod browsing;
mod library;
pub(crate) mod relist;
mod series;
mod theme;

pub(crate) use self::series::{newest, uploads};
use std::collections::HashMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{CoreError, Result};
use crate::library::{Tracking, TrackingStatus};
use crate::model::*;
use crate::settings::theme_key;
use crate::sources::{ReadingSource, SourceLink, SourceManga, SourcePlace};
use crate::t;
use crate::trackers::manifest::{Account, ScoreScale, Tracker, TrackerTab, TrackingOptions};
use crate::{Vendetta, app_version};
use self::browsing::{picked_source, title};
use self::theme::theme;

pub const BUILT_IN: &str = "app.sources";

/// Sources searched at once. The next ones follow when the reader scrolls.
pub(crate) const AT_ONCE: usize = 6;

pub(crate) fn listed_id(tracker: &str, series: &str) -> String {
    if tracker == BUILT_IN { series.to_owned() } else { format!("@{tracker}/{series}") }
}
pub(crate) fn listed_item(tracker: &str, item: SeriesItem) -> SeriesItem {
    SeriesItem { id: listed_id(tracker, &item.id), ..item }
}

/// Names a source, and with the source's own id a series.
fn key(place: SourcePlace, source: &str) -> String {
    format!("{}:{source}", place.letter())
}
pub(crate) fn series_id(place: SourcePlace, source: &str, manga: &str) -> String {
    format!("{}:{manga}", key(place, source))
}
fn parts(id: &str) -> Option<(SourcePlace, &str, &str)> {
    let mut parts = id.splitn(3, ':');
    let letter = parts.next()?;
    let place = SourcePlace::ALL.into_iter().find(|p| p.letter() == letter)?;
    Some((place, parts.next()?, parts.next().unwrap_or_default()))
}

fn one<T: DeserializeOwned>(args: &mut Value, index: usize) -> Result<T> {
    let value = args.get_mut(index).map(Value::take).unwrap_or_default();
    serde_json::from_value(value).map_err(CoreError::internal)
}
fn value(of: impl Serialize) -> Result<Value> {
    serde_json::to_value(of).map_err(CoreError::internal)
}

impl Vendetta {
    pub(crate) fn real(&self, tracker: String, series: String) -> (String, String) {
        if tracker == BUILT_IN && let Some((owner, id)) = series.strip_prefix('@').and_then(|s| s.split_once('/')) {
            return (owner.to_owned(), id.to_owned());
        }
        (tracker, series)
    }
    pub(crate) fn maybe_real(&self, tracker: String, series: Option<String>) -> (String, Option<String>) {
        let Some(series) = series else { return (tracker, None) };
        let (tracker, series) = self.real(tracker, series);
        (tracker, Some(series))
    }
    pub(crate) fn real_item(&self, tracker: String, item: SeriesItem) -> (String, SeriesItem) {
        let (tracker, id) = self.real(tracker, item.id.clone());
        (tracker, SeriesItem { id, ..item })
    }
    pub(crate) fn real_page(&self, tracker: String, page: PageRef) -> (String, PageRef) {
        let (tracker, id) = self.real(tracker, page.id);
        (tracker, PageRef { id, ..page })
    }
    /// Another tracker can be picked where sources are.
    pub(crate) fn real_search(&self, tracker: String, mut filters: HashMap<String, FilterValue>) -> (String, HashMap<String, FilterValue>) {
        match picked_source(&filters).as_deref().and_then(|p| p.strip_prefix('@')) {
            Some(other) if tracker == BUILT_IN => {
                filters.remove("source");
                (other.to_owned(), filters)
            }
            _ => (tracker, filters),
        }
    }
    /// How another tracker writes what was set here.
    pub(crate) fn translated(&self, tracker: &str, tracking: Tracking) -> Result<Tracking> {
        let options = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking);
        let Some(options) = options else { return Ok(tracking) };
        let score = tracking.score.and_then(|s| {
            let scale = options.score.as_ref()?;
            Some((s / 10.0 * scale.max / scale.step).round() * scale.step).map(|s| s.clamp(scale.min, scale.max))
        });
        let status = match tracking.status {
            s if options.statuses.contains(&s) => s,
            TrackingStatus::Rereading => TrackingStatus::Reading,
            s => s,
        };
        Ok(Tracking { status, score, ..tracking })
    }
    /// The ids of the ones that were added, then this one.
    pub(crate) fn all_trackers(&self) -> Result<Vec<String>> {
        // Also those that can't be loaded: their libraries are still here.
        let others: Vec<_> = self.comments_providers()?.into_iter().map(|p| p.id).collect();
        Ok(self.store.trackers()?.into_iter().map(|t| t.id).filter(|id| !others.contains(id)).chain([BUILT_IN.to_owned()]).collect())
    }

    pub(crate) fn built_in(&self) -> Result<Tracker> {
        let mut theme = theme();
        theme.variants.extend(self.own_themes()?);
        let theme_override = self.store.setting(&theme_key(BUILT_IN))?.filter(|id| theme.variants.iter().any(|v| &v.id == id));
        use TrackingStatus::*;
        Ok(Tracker {
            id: BUILT_IN.into(),
            name: t::everything::SOURCES.get().into(),
            description: t::everything::ALL_YOUR_READING_SOURCES_IN_ONE.get().into(),
            version: app_version().to_string(),
            icon_path: None,
            tabs: vec![TrackerTab {
                id: "home".into(),
                title: t::everything::HOME.get().into(),
                icon: "home".into(),
                page: PageRef { id: "home".into(), title: Some(t::everything::SOURCES.get().into()), params: HashMap::new() },
                optional: false,
            }],
            search_placeholder: Some(t::everything::SEARCH_ALL_SOURCES.into()),
            theme,
            can_login: false,
            sign_in: crate::trackers::manifest::SignIn::Browser,
            // Nobody has to sign in for it to keep a library.
            account: Some(Account { id: "device".into(), name: t::everything::THIS_DEVICE.get().into(), avatar: None }),
            tracking: Some(TrackingOptions {
                statuses: vec![Reading, Planned, Completed, Rereading, OnHold, Dropped],
                score: Some(ScoreScale { min: 0.0, max: 10.0, step: 0.5 }),
                volumes: false,
            }),
            theme_override,
            is_built_in: true,
            leading_filter: Some("source".into()),
        })
    }

    // Sources

    /// Those the reader wants to see: pinned ones first, then the most used.
    async fn all_sources(&self) -> Result<Vec<ReadingSource>> {
        let options = self.app_options()?;
        let mature = self.mature_content()?;
        let mut languages = options.source_languages;
        if languages.is_empty() {
            languages = vec!["en".into(), self.locale.split(['-', '_']).next().unwrap_or("en").to_lowercase()];
        }
        let mut all = vec![];
        let mut failure = None;
        for place in self.reading_places()? {
            match self.reading_sources(place).await {
                Ok(some) => all.extend(some),
                Err(e) => failure = Some(e),
            }
        }
        all.retain(|s| {
            (s.language == "all" || languages.contains(&s.language)) && !options.hidden_sources.contains(&s.id) && (mature || !s.mature)
        });
        if let (true, Some(e)) = (all.is_empty(), failure) {
            return Err(e);
        }
        let mut names: HashMap<String, usize> = HashMap::new();
        all.iter().for_each(|s| *names.entry(s.name.clone()).or_default() += 1);
        for s in all.iter_mut().filter(|s| names[&s.name] > 1) {
            match s.language.as_str() {
                "en" => s.name.push_str(" (EN)"),
                "all" => s.name.push_str(&format!(" ({})", t::everything::MULTILINGUAL)),
                _ => {}
            }
        }
        let mut uses: HashMap<String, usize> = HashMap::new();
        for tracker in self.all_trackers()? {
            for (_, link) in self.store.all_links(&tracker)? {
                *uses.entry(key(link.place, &link.source)).or_default() += 1;
            }
        }
        all.sort_by_key(|s| {
            let pinned = options.pinned_sources.iter().position(|id| *id == s.id).unwrap_or(usize::MAX);
            (pinned, std::cmp::Reverse(uses.get(&key(s.place, &s.id)).copied().unwrap_or(0)))
        });
        Ok(all)
    }
    /// Also one that is hidden: a link to it still opens.
    async fn source(&self, key: &str) -> Result<ReadingSource> {
        let missing = || CoreError::plugin(t::everything::THIS_SOURCE_ISNT_INSTALLED_ANYMORE.get());
        let (place, id, _) = parts(key).ok_or_else(missing)?;
        self.reading_sources(place).await?.into_iter().find(|s| s.id == id).ok_or_else(missing)
    }

    /// Remembers what the source wants back about each.
    fn items(&self, source: &ReadingSource, found: Vec<SourceManga>, names_source: bool) -> Result<Vec<SeriesItem>> {
        let rows: Vec<_> = found.into_iter().map(|m| {
            let link = SourceLink {
                place: source.place,
                source: source.id.clone(),
                source_name: source.name.clone(),
                manga: m.id,
                title: m.title,
                cover: m.cover,
                detail: m.detail,
            };
            (series_id(link.place, &link.source, &link.manga), link)
        }).collect();
        self.store.remember_series(&rows)?;
        Ok(rows.into_iter().map(|(id, link)| SeriesItem {
            id,
            title: link.title,
            cover: link.cover,
            subtitle: names_source.then(|| title(source)),
            mature: source.mature,
            ..Default::default()
        }).collect())
    }

    /// Where a series was found.
    pub(crate) fn own_link(&self, series: &str) -> Result<SourceLink> {
        if let Some(link) = self.store.remembered_series(series)? {
            return Ok(link);
        }
        let (place, source, manga) = parts(series).ok_or_else(|| CoreError::plugin(t::everything::THIS_SERIES_ISNT_FROM_A_READING.get()))?;
        let entry = self.store.library(BUILT_IN)?.into_iter().find(|e| e.item.id == series);
        let title = entry.map(|e| e.item.title).unwrap_or_default();
        let detail = (place == SourcePlace::Device).then(|| serde_json::json!({ "url": manga, "title": title }).to_string());
        let source_name = match place {
            SourcePlace::Device | SourcePlace::Server => String::new(),
            SourcePlace::Files => t::files::FILES.get().to_owned(),
            SourcePlace::Komga => t::servers::KOMGA.get().to_owned(),
        };
        Ok(SourceLink { place, source: source.to_owned(), source_name, manga: manga.to_owned(), title, cover: None, detail })
    }
    /// The one to read from, which the reader can change.
    fn link_in_use(&self, series: &str) -> Result<SourceLink> {
        self.store.links(BUILT_IN, series)?.into_iter().next().map_or_else(|| self.own_link(series), Ok)
    }

    pub(crate) async fn answer(&self, path: &str, mut args: Value) -> Result<Value> {
        match path {
            "page" => {
                let page: PageRef = one(&mut args, 0)?;
                value(if page.id == "source" { self.source_page(&page).await? } else { self.home().await? })
            }
            "section" => value(self.source_section(one(&mut args, 0)?, one(&mut args, 1)?, one(&mut args, 2)?, one(&mut args, 3)?).await?),
            "series" => value(self.source_series(one(&mut args, 0)?).await?),
            "chapters" => value(self.source_uploads(one(&mut args, 0)?).await?),
            "search.filters" => value(self.source_filters(&HashMap::new()).await?),
            "search.query" => value(self.search_sources(one(&mut args, 0)?, one(&mut args, 1)?, one(&mut args, 2)?).await?),
            optional if optional.ends_with('?') => Ok(Value::Null),
            _ => Err(CoreError::internal(format!("the built-in tracker has no {path}"))),
        }
    }

}

pub(crate) fn empty(id: &str) -> Section {
    Section { id: id.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_what_the_source_calls_a_series() {
        let id = series_id(SourcePlace::Device, "42", "/m/a:b?c=d");
        assert_eq!(parts(&id), Some((SourcePlace::Device, "42", "/m/a:b?c=d")));
        assert_eq!(parts("abc"), None);
    }
}
