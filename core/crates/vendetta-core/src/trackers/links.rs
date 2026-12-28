//! Finds the series that a web address belongs to.

use url::Url;

use crate::all_sources::BUILT_IN;
use crate::sources::SourceBackend;
use crate::{Result, Vendetta};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LinkedSeries {
    pub tracker: String,
    pub series: String,
}

fn parse_web_url(address: &str) -> Option<Url> {
    let address = address.trim();
    Url::parse(address).ok().or_else(|| Url::parse(&format!("https://{address}")).ok()).filter(|u| matches!(u.scheme(), "http" | "https"))
}

/// The part of `address` in the place of `{id}` in the pattern, or of `{number}`, which only matches digits. The path may go on after it.
fn match_id(pattern: &str, address: &str) -> Option<String> {
    let without_scheme = |s: &str| Some(s.split_once("://")?.1.trim_start_matches("www.").to_owned());
    let (pattern, address) = (without_scheme(pattern)?, without_scheme(address)?);
    let is_number = pattern.contains("{number}");
    let (prefix, suffix) = pattern.split_once(if is_number { "{number}" } else { "{id}" })?;
    let remainder = address.strip_prefix(prefix)?;
    let end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let is_id = end > 0 && (!is_number || remainder[..end].bytes().all(|b| b.is_ascii_digit()));
    (is_id && remainder[end..].starts_with(suffix)).then(|| remainder[..end].to_owned())
}

#[uniffi::export]
impl Vendetta {
    /// For an address that was pasted into search. Addresses of installed sources work too, but the source has to be asked. Sources of
    /// several languages can share a website.
    pub async fn find_series_by_url(&self, address: String, tracker: Option<String>) -> Result<Option<LinkedSeries>> {
        if let Some(linked) = self.series_for_url(address.clone(), tracker)? {
            return Ok(Some(linked));
        }
        let Some(url) = parse_web_url(&address) else { return Ok(None) };
        let source_ids = self.sources_for_url(&url);
        if source_ids.is_empty() {
            return Ok(None);
        }
        let mut sources = self.visible_sources().await?;
        sources.retain(|s| s.backend == SourceBackend::Device && source_ids.contains(&s.id));
        for source in sources.iter().take(2) {
            if let Some(series) = self.find_source_series_by_url(source, &url).await? {
                return Ok(Some(LinkedSeries { tracker: BUILT_IN.into(), series }));
            }
        }
        Ok(None)
    }
}
impl Vendetta {
    /// Finds the series without any request. `tracker` is tried first.
    pub(crate) fn series_for_url(&self, address: String, tracker: Option<String>) -> Result<Option<LinkedSeries>> {
        let Some(url) = parse_web_url(&address) else { return Ok(None) };
        let mut trackers = self.store.trackers()?;
        trackers.sort_by_key(|t| Some(&t.id) != tracker.as_ref());
        Ok(trackers.into_iter().find_map(|t| {
            let series = self.series_id_for_url(&t.id, url.as_str())?;
            Some(LinkedSeries { tracker: t.id, series })
        }))
    }

    pub(crate) fn sources_for_url(&self, url: &Url) -> Vec<String> {
        self.device_extensions().and_then(|s| s.sources_for_url(url)).unwrap_or_default()
    }
    /// The id of the series at `address` on this tracker.
    pub(crate) fn series_id_for_url(&self, tracker: &str, address: &str) -> Option<String> {
        self.manifest(tracker).ok()?.series_addresses.iter().find_map(|pattern| match_id(pattern, address))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_from_addresses() {
        let pattern = "https://site.example/comic/{id}";
        for (address, expected) in [
            ("https://site.example/comic/one-two", Some("one-two")),
            ("http://www.site.example/comic/one/5-en?x=1", Some("one")),
            ("https://site.example/comic/one#top", Some("one")),
            ("https://site.example/comic/", None),
            ("https://site.example/user/one", None),
            ("https://site.example.evil/comic/one", None),
        ] {
            assert_eq!(match_id(pattern, address).as_deref(), expected, "{address}");
        }
        assert_eq!(match_id("https://a.example/{id}/x", "https://a.example/3/y"), None);
        let expected = ["https://a.example/3?x", "https://a.example/developers", "https://a.example/3a"].map(|a| match_id("https://a.example/{number}", a));
        assert_eq!(expected, [Some("3".to_owned()), None, None]);
    }
}
