//! Finds the series that a web address is about.

use url::Url;

use crate::{Result, Vendetta};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LinkedSeries {
    pub tracker: String,
    pub series: String,
}

/// What stands for `{id}` in the pattern, or for `{number}`, which is an id that only has digits. Whatever follows it doesn't matter.
fn id(pattern: &str, address: &str) -> Option<String> {
    let plain = |s: &str| Some(s.split_once("://")?.1.trim_start_matches("www.").to_owned());
    let (pattern, address) = (plain(pattern)?, plain(address)?);
    let is_number = pattern.contains("{number}");
    let (before, after) = pattern.split_once(if is_number { "{number}" } else { "{id}" })?;
    let rest = address.strip_prefix(before)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let is_id = end > 0 && (!is_number || rest[..end].bytes().all(|b| b.is_ascii_digit()));
    (is_id && rest[end..].starts_with(after)).then(|| rest[..end].to_owned())
}

#[uniffi::export]
impl Vendetta {
    /// For an address that was pasted into search or opened with the app. The tracker in front goes first.
    pub fn series_at(&self, address: String, tracker: Option<String>) -> Result<Option<LinkedSeries>> {
        let address = address.trim();
        let Some(url) = Url::parse(address).ok().or_else(|| Url::parse(&format!("https://{address}")).ok()).filter(|u| matches!(u.scheme(), "http" | "https")) else { return Ok(None) };
        let mut trackers = self.store.trackers()?;
        trackers.sort_by_key(|t| Some(&t.id) != tracker.as_ref());
        Ok(trackers.into_iter().find_map(|t| {
            let series = self.manifest(&t.id).ok()?.series_addresses.iter().find_map(|p| id(p, url.as_str()))?;
            Some(LinkedSeries { tracker: t.id, series })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let pattern = "https://site.example/comic/{id}";
        for (address, found) in [
            ("https://site.example/comic/one-two", Some("one-two")),
            ("http://www.site.example/comic/one/5-en?x=1", Some("one")),
            ("https://site.example/comic/one#top", Some("one")),
            ("https://site.example/comic/", None),
            ("https://site.example/user/one", None),
            ("https://site.example.evil/comic/one", None),
        ] {
            assert_eq!(id(pattern, address).as_deref(), found, "{address}");
        }
        assert_eq!(id("https://a.example/{id}/x", "https://a.example/3/y"), None);
        let found = ["https://a.example/3?x", "https://a.example/developers", "https://a.example/3a"].map(|a| id("https://a.example/{number}", a));
        assert_eq!(found, [Some("3".to_owned()), None, None]);
    }
}
