//! The user's own links, which are shown on every series page, for example to a shop or an encyclopedia.

use serde::{Deserialize, Serialize};

use crate::all_sources::empty_section;
use crate::model::*;
use crate::t;
use crate::{Result, Vendetta};

/// The placeholder for the title in an address.
const TITLE_PLACEHOLDER: &str = "{title}";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CustomLink {
    pub name: String,
    /// The address, with `{title}` in place of the title.
    #[serde(rename = "address")]
    pub url_template: String,
}

/// Suggestions for a user who speaks `language`.
fn suggestions_for(language: &str) -> Vec<CustomLink> {
    let language = language.split('-').next().unwrap_or("en");
    [
        ("Wikipedia", format!("https://{language}.wikipedia.org/w/index.php?search={TITLE_PLACEHOLDER}")),
        ("DuckDuckGo", format!("https://duckduckgo.com/?q={TITLE_PLACEHOLDER}")),
        ("Reddit", format!("https://www.reddit.com/search/?q={TITLE_PLACEHOLDER}")),
        ("YouTube", format!("https://www.youtube.com/results?search_query={TITLE_PLACEHOLDER}")),
    ].map(|(name, url_template)| CustomLink { name: name.into(), url_template }).into()
}

/// The suggestions that aren't in `links` yet.
#[uniffi::export]
pub fn suggested_custom_links(links: Vec<CustomLink>) -> Vec<CustomLink> {
    suggestions_for(&crate::texts::current_language()).into_iter().filter(|suggestion| !links.iter().any(|link| link.name == suggestion.name)).collect()
}

/// Creates a link from what the user typed. `None` if it is incomplete or invalid.
#[uniffi::export]
pub fn parse_custom_link(name: &str, address: &str) -> Option<CustomLink> {
    let (name, address) = (name.trim(), address.trim());
    let address = if address.contains("://") { address.to_owned() } else { format!("https://{address}") };
    let is_valid = url::Url::parse(&fill_title(&address, "a")).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|host| host.contains('.')));
    (!name.is_empty() && address.contains(TITLE_PLACEHOLDER) && is_valid).then(|| CustomLink { name: name.to_owned(), url_template: address })
}

/// Replaces `old` by `new`, or adds `new` at the end. The same link is never added twice.
#[uniffi::export]
pub fn replace_custom_link(links: Vec<CustomLink>, old: Option<CustomLink>, new: CustomLink) -> Vec<CustomLink> {
    let index = links.iter().position(|link| Some(link) == old.as_ref()).unwrap_or(links.len());
    if links.iter().enumerate().any(|(i, link)| i != index && *link == new) {
        return links.into_iter().filter(|link| Some(link) != old.as_ref()).collect();
    }
    let mut links = links;
    links.splice(index..links.len().min(index + 1), [new]);
    links
}

fn fill_title(url_template: &str, title: &str) -> String {
    let mut encoded = String::new();
    for byte in title.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { encoded.push(byte as char) } else { encoded.push_str(&format!("%{byte:02X}")) }
    }
    url_template.replace(TITLE_PLACEHOLDER, &encoded)
}

/// Adds the links to the tracker's links, or as a new section if there are none.
fn add_links(page: &mut SeriesPage, links: &[CustomLink]) {
    let chips = |links: &[CustomLink]| links.iter().map(|link| Chip { text: link.name.clone(), action: Some(Action::OpenUrl { url: fill_title(&link.url_template, &page.info.title) }), ..Default::default() }).collect::<Vec<_>>();
    let chips = chips(links);
    let heading = t::settings::OWN_LINKS.get();
    match page.page.sections.iter_mut().find(|section| section.id == "links").and_then(|section| section.component.as_mut()) {
        Some(Component::Chips(set)) => return set.groups.push(ChipGroup { title: Some(heading.into()), chips, ..Default::default() }),
        Some(Component::Facts(set)) => return set.rows.push(MetadataRow { label: heading.into(), value: None, chips }),
        _ => {}
    }
    let component = Component::Chips(ChipSet { groups: vec![ChipGroup { chips, ..Default::default() }], ..Default::default() });
    add_to_about(page, Section { title: Some(heading.into()), component: Some(component), ..empty_section("own-links") });
}
/// Adds a section below what the tracker tells about the series.
pub(crate) fn add_to_about(page: &mut SeriesPage, section: Section) {
    let (tabs, sections) = (&page.page.tabs, &mut page.page.sections);
    let tab = tabs.iter().find(|tab| tab.id == "about").or(tabs.first()).map(|tab| tab.id.clone());
    // On a page without tabs, the links go above long lists, because nobody would scroll past those.
    let is_long = |section: &Section| matches!(section.component, Some(Component::Chapters(_) | Component::Series(_) | Component::Comments(_)));
    let index = match &tab {
        Some(tab) => sections.iter().rposition(|section| section.tab.as_ref() == Some(tab)).map(|index| index + 1),
        None => sections.iter().position(is_long),
    };
    sections.insert(index.unwrap_or(sections.len()), Section { tab, ..section });
}

impl Vendetta {
    pub(crate) fn with_custom_links(&self, mut page: SeriesPage) -> Result<SeriesPage> {
        let links = self.app_options()?.custom_links;
        if !links.is_empty() {
            add_links(&mut page, &links);
        }
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use super::*;
    use crate::series::form::SeriesAnswer;

    fn page(form: Value) -> SeriesPage {
        let mut page = serde_json::from_value::<SeriesAnswer>(form).unwrap().page("Site");
        add_links(&mut page, &[parse_custom_link("Shop", "shop.example/s?q={title}").unwrap()]);
        page
    }

    #[test]
    fn only_valid_addresses_are_accepted() {
        assert_eq!(parse_custom_link(" Shop ", "shop.example/{title} ").unwrap(), CustomLink { name: "Shop".into(), url_template: "https://shop.example/{title}".into() });
        for (name, address) in [("", "shop.example/{title}"), ("Shop", "shop.example"), ("Shop", "shop {title}"), ("Shop", "file:///{title}"), ("Shop", "")] {
            assert_eq!(parse_custom_link(name, address), None, "{name} {address}");
        }
        for link in suggestions_for("pt-BR") {
            assert_eq!(parse_custom_link(&link.name, &link.url_template), Some(link));
        }
        assert_eq!(suggested_custom_links(vec![suggestions_for("en")[1].clone()]).len(), suggestions_for("en").len() - 1);
    }

    #[test]
    fn a_link_is_never_added_twice() {
        let link = |name: &str| parse_custom_link(name, "shop.example/{title}").unwrap();
        let links = |names: &str| names.chars().map(|n| link(&n.to_string())).collect::<Vec<_>>();
        for (old, new, expected) in [(None, "c", "abc"), (None, "a", "ab"), (Some("a"), "c", "cb"), (Some("a"), "a", "ab"), (Some("a"), "b", "b"), (Some("b"), "a", "a"), (Some("gone"), "c", "abc")] {
            assert_eq!(replace_custom_link(links("ab"), old.map(link), link(new)), links(expected), "{old:?} {new}");
        }
    }

    #[test]
    fn links_are_added_next_to_the_trackers_links_or_above_long_lists() {
        let title = "Don't & Stop";
        let action = Some(Action::OpenUrl { url: "https://shop.example/s?q=Don%27t%20%26%20Stop".into() });
        let with_links = page(json!({ "id": "1", "title": title, "links": [{ "label": "Read", "chips": [{ "text": "A" }] }] }));
        let Some(Component::Facts(facts)) = &with_links.page.sections[1].component else { panic!() };
        assert_eq!((facts.rows.len(), &facts.rows[1].chips[0].action), (2, &action));

        let ids = |p: &SeriesPage| p.page.sections.iter().map(|s| (s.id.clone(), s.tab.clone().unwrap_or_default())).collect::<Vec<_>>();
        let with_tabs = page(json!({ "id": "1", "title": title, "description": "Text", "chapters": ["en"] }));
        assert_eq!(ids(&with_tabs)[2..], [("description".to_owned(), "about".to_owned()), ("own-links".into(), "about".into())]);
        let without_tabs = page(json!({ "id": "1", "title": title, "chapters": ["en"] }));
        assert_eq!(ids(&without_tabs).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["header", "own-links", "chapters"]);
    }
}
