//! Loads the next pages of lists and appends them to what is shown.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::model::*;
use crate::{Result, Vendetta};

/// The end is reached when a site returns the same cursor again.
fn next_cursor(cursor: Option<String>, requested: &str) -> Option<String> {
    cursor.filter(|c| c != requested)
}

#[uniffi::export]
impl Vendetta {
    /// Returns `shown` together with its next page.
    pub async fn fetch_more_section_items(&self, tracker: String, page: PageRef, section: String, selected: HashMap<String, String>, shown: SectionContent) -> Result<SectionContent> {
        let Some(requested) = shown.cursor.clone() else { return Ok(shown) };
        let more = self.fetch_section(tracker, page, section, selected, Some(requested.clone())).await?;
        Ok(SectionContent { component: shown.component.append(more.component), cursor: next_cursor(more.cursor, &requested), hidden: append(shown.hidden, more.hidden, |i| i.id.clone()) })
    }
    /// Returns `shown` together with the next page of results.
    pub async fn fetch_more_search_results(&self, tracker: String, query: String, filters: HashMap<String, FilterValue>, mut shown: SearchResults) -> Result<SearchResults> {
        let Some(requested) = shown.cursor.clone() else { return Ok(shown) };
        let has_many_sources = Self::searches_many_sources(&tracker, &filters);
        let mut more = self.search(tracker, query, filters, Some(requested.clone())).await?;
        let notes: Vec<_> = shown.note.iter().cloned().chain(more.note.take()).collect();
        more.note = (!notes.is_empty()).then(|| notes.join("\n"));
        more.wanted_check = WantedCheck::join(shown.wanted_check.take(), more.wanted_check);
        more.cursor = next_cursor(more.cursor, &requested);
        let hidden = append(std::mem::take(&mut shown.hidden), std::mem::take(&mut more.hidden), |i| i.id.clone());
        let results = if has_many_sources { self.join_copies(shown, more)? } else { SearchResults { items: append(shown.items, more.items, |i| i.id.clone()), ..more } };
        Ok(SearchResults { hidden, ..results })
    }
}

/// Skips items that are already in the list, because new ones at the top move the others down between two requests.
fn append<K: Eq + Hash>(mut items: Vec<SeriesItem>, more: Vec<SeriesItem>, key: impl Fn(&SeriesItem) -> K) -> Vec<SeriesItem> {
    let existing: HashSet<_> = items.iter().map(&key).collect();
    items.extend(more.into_iter().filter(|i| !existing.contains(&key(i))));
    items
}

/// A group, such as a day, can continue on the next page.
fn append_groups<T>(groups: &mut Vec<T>, more: Vec<T>, is_same: impl Fn(&T, &T) -> bool, join: impl Fn(&mut T, T)) {
    let mut more = more.into_iter().peekable();
    if let (Some(last), Some(first)) = (groups.last_mut(), more.peek()) && is_same(last, first) {
        let first = more.next().expect("it was looked at");
        join(last, first);
    }
    groups.extend(more);
}

impl Component {
    /// Appends the next page of the same list.
    fn append(mut self, more: Self) -> Self {
        match (&mut self, more) {
            (Self::Series(a), Self::Series(b)) => {
                let items = std::mem::take(&mut a.items);
                // A list of updates can contain a series several times, with different chapters.
                a.items = if a.layout == SeriesLayout::Updates {
                    append(items, b.items, |i| (i.id.clone(), i.chapter.clone(), i.updated_at.clone()))
                } else {
                    append(items, b.items, |i| i.id.clone())
                };
                append_groups(&mut a.groups, b.groups, |a, b| a.title == b.title, |a, b| a.items = append(std::mem::take(&mut a.items), b.items, |i| i.id.clone()));
            }
            (Self::Links(a), Self::Links(b)) => append_groups(&mut a.groups, b.groups, |a, b| a.title == b.title, |a, b| a.links.extend(b.links)),
            (Self::Collections(a), Self::Collections(b)) => a.items.extend(b.items),
            (Self::People(a), Self::People(b)) => a.items.extend(b.items),
            (Self::Facts(a), Self::Facts(b)) => a.rows.extend(b.rows),
            (Self::Comments(a), Self::Comments(b)) => a.items.extend(b.items),
            (Self::Images(a), Self::Images(b)) => a.items.extend(b.items),
            _ => {}
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn after(first: Value, more: Value) -> Value {
        let read = |v| serde_json::from_value::<Component>(v).unwrap();
        serde_json::to_value(read(first).append(read(more))).unwrap()
    }
    fn ids(items: &Value) -> String {
        items.as_array().unwrap().iter().map(|i| i["id"].as_str().or(i["title"].as_str()).unwrap()).collect()
    }
    fn series(of: &[&str]) -> Value {
        of.iter().map(|id| json!({ "id": id, "title": id })).collect()
    }

    #[test]
    fn batches_join_without_doubles() {
        let list = |items: Value| json!({ "type": "series", "layout": "rows", "items": items });
        assert_eq!(ids(&after(list(series(&["a", "b"])), list(series(&["b", "c"])))["items"]), "abc");
        let updates = |all: &[(&str, &str)]| json!({ "type": "series", "layout": "updates", "items": all.iter().map(|(id, chapter)| json!({ "id": id, "title": id, "chapter": chapter })).collect::<Value>() });
        assert_eq!(ids(&after(updates(&[("a", "1"), ("b", "1")]), updates(&[("b", "1"), ("a", "2")]))["items"]), "aba", "another chapter is another row");
        assert_eq!(after(list(series(&["a"])), json!({ "type": "facts" })), after(list(series(&["a"])), list(series(&[]))), "what doesn't fit is left out");
        let facts = |label: &str| json!({ "type": "facts", "rows": [{ "label": label }] });
        assert_eq!(after(facts("a"), facts("b"))["rows"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_day_goes_on_in_the_next_batch() {
        let days = |all: &[(&str, &[&str])]| json!({ "type": "series", "groups": all.iter().map(|(title, ids)| json!({ "title": title, "items": series(ids) })).collect::<Value>() });
        let result = after(days(&[("Monday", &["a", "b"])]), days(&[("Monday", &["b", "c"]), ("Sunday", &["a"])]));
        assert_eq!(result["groups"].as_array().unwrap().iter().map(|g| (g["title"].as_str().unwrap(), ids(&g["items"]))).collect::<Vec<_>>(), [("Monday", "abc".to_owned()), ("Sunday", "a".to_owned())]);
        let news = |all: &[(&str, &[&str])]| json!({ "type": "links", "groups": all.iter().map(|(title, ids)| {
            json!({ "title": title, "links": ids.iter().map(|title| json!({ "title": title, "action": { "type": "openUrl", "url": "https://site.example" } })).collect::<Value>() })
        }).collect::<Value>() });
        let result = after(news(&[("Monday", &["a"])]), news(&[("Monday", &["b"]), ("Sunday", &["c"])]));
        assert_eq!(result["groups"].as_array().unwrap().iter().map(|g| ids(&g["links"])).collect::<Vec<_>>(), ["ab", "c"]);
        assert_eq!(after(news(&[("Monday", &["a"])]), news(&[])), after(news(&[]), news(&[("Monday", &["a"])])));
    }
}
