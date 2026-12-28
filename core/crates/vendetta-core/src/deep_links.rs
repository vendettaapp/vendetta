//! Resolves everything that opens the app from outside: links, shared text, widgets and the shortcuts of the app icon.

use url::Url;

use crate::error::CoreError;
use crate::model::SeriesItem;
use crate::{Result, Vendetta};

/// The place in the app that a link opens.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeepLink {
    Series { tracker: String, series: String },
    /// Opens the reader where the user left off in this series.
    ContinueReading { tracker: String, item: SeriesItem },
    /// The same for the series that was read last.
    ContinueLastRead,
    Library,
    /// Searches the tracker that is open.
    Search { query: String },
    /// Opens the page for sending the log to this computer. It is only filled in: the user has to turn it on.
    LogServer { address: String },
}

const SCHEME: &str = "vendetta";

fn build_url(host: &str, tracker: &str, series: &str) -> String {
    let mut url = Url::parse(&format!("{SCHEME}://{host}")).expect("it is one");
    url.query_pairs_mut().append_pair("tracker", tracker).append_pair("id", series);
    url.into()
}
/// The link that opens a series from outside of the app, such as from a widget.
pub(crate) fn series_url(tracker: &str, series: &str) -> String {
    build_url("series", tracker, series)
}
pub(crate) fn reading_url(tracker: &str, series: &str) -> String {
    build_url("read", tracker, series)
}

/// Splits a text into its links and the words around them.
fn extract_links(text: &str) -> (Vec<Url>, String) {
    let mut links = vec![];
    let mut rest = vec![];
    for word in text.split_whitespace() {
        let link = word.find("https://").or_else(|| word.find("http://")).and_then(|at| {
            let inside = word[at..].split(['"', '<', '>', '|']).next()?;
            // Punctuation at the end belongs to the sentence, except for a bracket that was opened in the link.
            let mut end = inside.trim_end_matches(['.', ',', '!', '?', ';', ':', '\'', '*', '。', '、', '」']);
            while end.ends_with([')', ']']) && end.matches(['(', '[']).count() < end.matches([')', ']']).count() {
                end = &end[..end.len() - 1];
            }
            Url::parse(end).ok()
        });
        match link {
            Some(url) => links.push(url),
            None => rest.push(word),
        }
    }
    (links, rest.join(" "))
}

#[uniffi::export]
impl Vendetta {
    /// Resolves a link or a shared text. `tracker` is the one that is open. If several trackers know the link, it comes first.
    pub fn resolve_link(&self, text: String, tracker: Option<String>) -> Result<DeepLink> {
        if let Some(url) = Url::parse(text.trim()).ok().filter(|u| u.scheme() == SCHEME) {
            // Shortcuts on the iPhone append the shared text, usually without encoding it.
            if url.host_str() == Some("open") {
                let inside = url.query_pairs().find(|(n, _)| n == "text").map(|(_, v)| v.into_owned()).unwrap_or_default();
                let raw = text.trim().split_once("text=").map(|(_, t)| t).unwrap_or_default();
                let inside = if raw.contains("://") { raw.to_owned() } else { inside };
                // `resolve_link` isn't called again, because nested links could recurse without end.
                return self.resolve_shared_text(&inside, tracker);
            }
            return self.resolve_app_url(&url);
        }
        self.resolve_shared_text(&text, tracker)
    }
}

impl Vendetta {
    /// Resolves a `vendetta://` link. Any app or site can open these, so they never change data.
    fn resolve_app_url(&self, url: &Url) -> Result<DeepLink> {
        let value = |name: &str| url.query_pairs().find(|(n, _)| n == name).map(|(_, v)| v.into_owned()).unwrap_or_default();
        let (tracker, series) = (value("tracker"), value("id"));
        Ok(match url.host_str().unwrap_or_default() {
            "series" | "read" if tracker.is_empty() || series.is_empty() => DeepLink::Library,
            "series" => DeepLink::Series { tracker, series },
            // The series may have been deleted since the link was made.
            "read" => match self.find_item(&tracker, &series)? {
                Some(item) => DeepLink::ContinueReading { tracker, item },
                None => DeepLink::Series { tracker, series },
            },
            "log" => DeepLink::LogServer { address: value("server") },
            "resume" => DeepLink::ContinueLastRead,
            "search" => DeepLink::Search { query: value("text") },
            _ => DeepLink::Library,
        })
    }
    fn find_item(&self, tracker: &str, series: &str) -> Result<Option<SeriesItem>> {
        if let Some(entry) = self.library(tracker.to_owned())?.into_iter().find(|e| e.item.id == series) {
            return Ok(Some(entry.item));
        }
        let (owner, id) = self.resolve_series(tracker.to_owned(), series.to_owned());
        Ok(self.store.stored_item(&owner, &id)?.map(|item| SeriesItem { id: series.to_owned(), ..item }))
    }
    fn resolve_shared_text(&self, text: &str, tracker: Option<String>) -> Result<DeepLink> {
        let (links, rest) = extract_links(text);
        for link in &links {
            if let Some(found) = self.series_for_url(link.to_string(), tracker.clone())? {
                return Ok(DeepLink::Series { tracker: found.tracker, series: found.series });
            }
        }
        let query: String = rest.trim_matches(['"', '“', '”', '„', '«', '»', ' ']).chars().take(100).collect();
        // Only a request can tell whether a source has the series. The search sends it.
        if let Some(link) = links.iter().find(|l| !self.sources_for_url(l).is_empty()) {
            return Ok(DeepLink::Search { query: link.to_string() });
        }
        match links.first().and_then(Url::host_str) {
            Some(site) if query.is_empty() => Err(CoreError::SeriesNotFound { site: site.trim_start_matches("www.").to_owned() }),
            _ => Ok(DeepLink::Search { query }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fixture, package_with, publish};
    use serde_json::json;

    #[test]
    fn everything_from_outside_finds_its_place() {
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", "export default {}", json!({ "seriesAddresses": ["https://site.example/comic/{id}"] })));
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        let door = |text: &str| core.resolve_link(text.into(), None);
        let series = |id: &str| DeepLink::Series { tracker: "test".into(), series: id.into() };
        for text in [
            "https://site.example/comic/one-two",
            "Look at this (https://www.site.example/comic/one-two), it is great!",
            "First https://other.example/x and\nthen https://site.example/comic/one-two?from=app.",
            "vendetta://open?text=https://site.example/comic/one-two?a=1&b=2",
            "vendetta://open?text=https%3A%2F%2Fsite.example%2Fcomic%2Fone-two",
        ] {
            assert_eq!(door(text).unwrap(), series("one-two"), "{text}");
        }
        assert_eq!(door(" “Some Title” ").unwrap(), DeepLink::Search { query: "Some Title".into() });
        assert_eq!(door("Some Title https://other.example/x").unwrap(), DeepLink::Search { query: "Some Title".into() });
        assert_eq!(door("https://www.other.example/x"), Err(CoreError::SeriesNotFound { site: "other.example".into() }));
        assert_eq!(door(&series_url("test", "a b/c&d")).unwrap(), series("a b/c&d"));
        assert_eq!((door("vendetta://resume").unwrap(), door("vendetta://library").unwrap()), (DeepLink::ContinueLastRead, DeepLink::Library));
        assert_eq!(door("vendetta://log?server=192.168.1.5:8799").unwrap(), DeepLink::LogServer { address: "192.168.1.5:8799".into() });
        assert!(!core.app_options().unwrap().sends_log, "only the user can turn it on");
        assert_eq!(door("vendetta://search?text=%C3%BC%20%26").unwrap(), DeepLink::Search { query: "ü &".into() });

        let read = || door(&reading_url("test", "ü")).unwrap();
        assert_eq!(read(), series("ü"), "nobody ever read it");
        let item: SeriesItem = serde_json::from_value(json!({ "id": "ü", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item.clone(), serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        assert!(matches!(read(), DeepLink::ContinueReading { item: found, .. } if found.title == "A"));
        assert_eq!(door("vendetta://later-versions?x=1").unwrap(), DeepLink::Library);
        assert_eq!(door("vendetta://open?text=vendetta://resume").unwrap(), DeepLink::Search { query: "vendetta://resume".into() });
    }
}
