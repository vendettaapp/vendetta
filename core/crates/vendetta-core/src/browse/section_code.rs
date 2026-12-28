//! The code of a section, which the user can read, change and use for new sections. It is a small plugin with one section. It can request the
//! tracker's own section, so that a small change takes only a few lines.

use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::page_layout::*;
use super::custom_sections::BoxFuture;
use crate::all_sources::BUILT_IN;
use crate::model::*;
use crate::net::PluginHttpClient;
use crate::t;
use crate::trackers::install::sha256;
use crate::trackers::manifest::Manifest;
use crate::trackers::plugin::{Host, Plugin};
use crate::{CoreError, Result, Vendetta};

const LAYOUTS: [SeriesLayout; 10] = [
    SeriesLayout::Rail, SeriesLayout::Grid, SeriesLayout::Large, SeriesLayout::Full, SeriesLayout::Focus, SeriesLayout::Columns, SeriesLayout::Compact,
    SeriesLayout::Rows, SeriesLayout::Ranking, SeriesLayout::Updates,
];

/// The code that the user wrote for a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SectionCode {
    pub(super) text: String,
    /// The section as the code describes it, stored so that a page can be shown without running the code.
    pub(super) section: Section,
}
impl SectionCode {
    /// The section with this code in place of the original one.
    pub(super) fn apply_to(&self, original: &Section) -> Section {
        Section { id: original.id.clone(), tab: original.tab.clone(), optional: original.optional, code: Some(sha256(self.text.as_bytes())), ..self.section.clone() }
    }
    pub(super) async fn run(&self, core: &Vendetta, tracker: &str, page: &PageRef, selected: &HashMap<String, String>, cursor: &Option<String>) -> Result<SectionContent> {
        if let Some(component) = &self.section.component {
            return Ok(SectionContent::new(component.clone(), None));
        }
        let selected: BTreeMap<_, _> = selected.iter().collect();
        core.section_plugin(tracker, &self.text).await?.call("section", (page, &self.section.id, selected, cursor), &core.environment(tracker)?).await
    }
}

/// The start of the keys of a tracker's running section code.
pub(crate) fn plugin_key(tracker: &str) -> String {
    format!("code:{tracker}:")
}
pub(crate) fn is_code(key: &str) -> bool {
    key.starts_with("code:")
}

/// Turns the text into a module that the plugin runtime can load. JSON is accepted for fixed content.
pub(super) fn to_module(text: &str) -> Result<String> {
    if !text.starts_with(['{', '[']) {
        return Ok(text.to_owned());
    }
    let value: Value = serde_json::from_str(text).map_err(|e| CoreError::plugin(t::page_editor::json_mistake(e)))?;
    let sections = match value {
        Value::Array(_) => value,
        Value::Object(ref object) if object.contains_key("sections") => object["sections"].clone(),
        section => Value::Array(vec![section]),
    };
    Ok(format!("export default {{ sections: {sections} }}"))
}

#[uniffi::export]
impl Vendetta {
    /// The code of a section: the user's, or else code that is generated from the section and does the same.
    pub fn section_code(&self, tracker: String, page: PageRef, section: String) -> Result<String> {
        let changes = self.page_changes(&tracker, &page.id)?;
        if let Some(code) = changes.code.get(&section) {
            return Ok(code.text.clone());
        }
        if let Some(custom) = changes.custom_sections.iter().find(|o| o.id == section) {
            let mut sections = vec![];
            self.add_custom_sections(&tracker, &changes, &mut sections);
            let description = sections.into_iter().find(|s| s.id == section).ok_or_else(section_not_found)?;
            return match &custom.source {
                Some(SectionSource::Search { query, filters, layout }) => generate_code(&description, &CodeBody::Search { query, filters, layout: layout.into(), is_paginated: layout.is_paginated() }),
                Some(SectionSource::OtherPage { page, section } | SectionSource::List { page, section }) => generate_code(&description, &self.code_body(&tracker, page, section, &description)),
                Some(SectionSource::Library { .. }) | None => generate_code(&description, &CodeBody::Static),
            };
        }
        let original = self.original_page(&tracker, &page).and_then(|p| p.sections.into_iter().find(|s| s.id == section)).ok_or_else(section_not_found)?;
        // Content that is only text or links is easier to change when it is written out.
        let is_static = match &original.component {
            Some(Component::Series(set)) => set.library.is_some(),
            Some(component) => matches!(component, Component::Buttons(_) | Component::Text(_) | Component::Links(_) | Component::Chips(_)),
            None => false,
        };
        if is_static { generate_code(&original, &CodeBody::Static) } else { generate_code(&original, &self.code_body(&tracker, &page, &section, &original)) }
    }
    /// Runs the code before it is saved. Without a `section`, every section in the code is added at the top of the page. Returns the ids of
    /// the sections.
    pub async fn set_section_code(&self, tracker: String, page: PageRef, section: Option<String>, text: String) -> Result<Vec<String>> {
        let text = text.trim().to_owned();
        let plugin = self.load_code(&tracker, &text).await?;
        let described: Option<Vec<Value>> = plugin.call("sections?", (&page,), &self.environment(&tracker)?).await?;
        let described: Vec<Section> = described
            .unwrap_or_default()
            .into_iter()
            .map(|s| serde_json::from_value(s).map_err(|e| CoreError::plugin(t::page_editor::section_mistake(e))))
            .collect::<Result<_>>()?;
        let mut codes: Vec<_> = described.into_iter().map(|section| SectionCode { text: text.clone(), section }).collect();
        let changes = self.page_changes(&tracker, &page.id)?;
        if let Some(section) = &section {
            let id_in_code = changes.code.get(section).map_or(section, |c| &c.section.id);
            let index = codes.iter().position(|c| c.section.id == *id_in_code).unwrap_or(0);
            codes = codes.into_iter().skip(index).take(1).collect();
        }
        if codes.is_empty() {
            return Err(CoreError::plugin(t::page_editor::THE_CODE_HAS_NO_SECTION.get()));
        }
        self.running.put(&self.code_key(&tracker, &text), Arc::new(plugin));
        for code in &codes {
            let selected = code.section.selectors.iter().filter_map(|s| Some((s.id.clone(), s.selected.clone().or_else(|| Some(s.options.first()?.id.clone()))?))).collect();
            match code.run(self, &tracker, &page, &selected, &None).await {
                // A network error says nothing about the code.
                Ok(_) | Err(CoreError::Network { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        match section {
            Some(id) => {
                let code = codes.remove(0);
                self.update_page_changes(&tracker, &page.id, |changes| drop(changes.code.insert(id.clone(), code)))?;
                Ok(vec![id])
            }
            None => {
                let mut ids = vec![];
                // Each section is inserted at the top.
                for code in codes.into_iter().rev() {
                    let title = code.section.title.clone().unwrap_or_default();
                    ids.insert(0, self.insert_custom_section(&tracker, &page, title, None, Some(code))?);
                }
                Ok(ids)
            }
        }
    }
    /// Restores the section as it was before its code was changed.
    pub fn reset_section_code(&self, tracker: String, page: PageRef, section: String) -> Result<()> {
        self.update_page_changes(&tracker, &page.id, |changes| drop(changes.code.remove(&section)))
    }
}

impl Vendetta {
    fn code_body<'a>(&self, tracker: &str, page: &'a PageRef, section: &'a str, described: &Section) -> CodeBody<'a> {
        let selected = described.selectors.iter().filter_map(|s| Some((s.id.clone(), s.selected.clone().or_else(|| Some(s.options.first()?.id.clone()))?))).collect();
        let component = described.component.clone().or_else(|| self.cached_tracker_section(tracker.to_owned(), page.clone(), section.to_owned(), selected).map(|cached| cached.value.component));
        let layout = component.as_ref().or(described.placeholder.as_ref()).and_then(|component| match component {
            Component::Series(list) => Some(list.layout),
            _ => None,
        });
        CodeBody::Tracker { page, section, layout }
    }
    fn code_key(&self, tracker: &str, text: &str) -> String {
        format!("{}{}", plugin_key(tracker), sha256(text.as_bytes()))
    }
    async fn section_plugin(&self, tracker: &str, text: &str) -> Result<Arc<Plugin>> {
        self.running.get(&self.code_key(tracker, text), self.load_code(tracker, text)).await
    }
    async fn load_code(&self, tracker: &str, text: &str) -> Result<Plugin> {
        // The built-in tracker has no website.
        let manifest = if tracker == BUILT_IN { manifest_without_hosts()? } else { self.manifest(tracker)? };
        // The code may have been written by someone else, so its own requests never use the user's account.
        let net = PluginHttpClient::new(self.platform.clone(), self.store.clone(), manifest, None);
        let host = SectionHost { core: self.me.get().cloned().unwrap_or_default(), tracker: tracker.to_owned() };
        Plugin::load(&format!("{tracker} code"), to_module(text)?, Arc::new(net), Some(Arc::new(host))).await
    }
}

fn manifest_without_hosts() -> Result<Manifest> {
    let manifest = json!({ "formatVersion": 1, "id": BUILT_IN, "name": "", "version": "1.0.0", "minAppVersion": "0.0.1", "hosts": [] });
    serde_json::from_value(manifest).map_err(CoreError::internal)
}

/// Answers what the code requests through `ctx.tracker`.
struct SectionHost {
    core: std::sync::Weak<Vendetta>,
    tracker: String,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum HostRequest {
    Section {
        page: PageRef,
        section: String,
        #[serde(default)]
        selected: HashMap<String, String>,
        #[serde(default)]
        cursor: Option<String>,
    },
    Search {
        query: String,
        #[serde(default)]
        filters: HashMap<String, FilterValue>,
        #[serde(default)]
        cursor: Option<String>,
    },
}
impl Host for SectionHost {
    fn handle(&self, request: String) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
        let (core, tracker) = (self.core.upgrade(), self.tracker.clone());
        Box::pin(async move {
            let core = core.ok_or_else(section_not_found)?;
            let answer = match serde_json::from_str(&request).map_err(CoreError::plugin)? {
                HostRequest::Section { page, section, selected, cursor } => {
                    let original = core.original_page(&tracker, &page).and_then(|p| p.sections.into_iter().find(|s| s.id == section)).and_then(|s| s.component);
                    let content = match original {
                        Some(component) => SectionContent::new(component, None),
                        None => {
                            let content: BoxFuture<Result<SectionContent>> = Box::pin(core.fetch_tracker_section(tracker, page, section, selected, cursor));
                            content.await?
                        }
                    };
                    serde_json::to_string(&content)
                }
                HostRequest::Search { query, filters, cursor } => serde_json::to_string(&core.load_search_results(tracker, query, filters, cursor).await?),
            };
            answer.map_err(CoreError::internal)
        })
    }
}

/// How the content of a section is generated.
enum CodeBody<'a> {
    /// The content is part of the description.
    Static,
    Tracker { page: &'a PageRef, section: &'a str, layout: Option<SeriesLayout> },
    Search { query: &'a str, filters: &'a HashMap<String, FilterValue>, layout: SeriesLayout, is_paginated: bool },
}

fn to_json(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(CoreError::internal)
}

fn generate_code(section: &Section, body: &CodeBody) -> Result<String> {
    let mut description = to_json(section)?;
    let object = description.as_object_mut().ok_or_else(section_not_found)?;
    for key in ["code", "tab", "optional"] {
        object.remove(key);
    }
    // Ids with a space belong to the app.
    object.insert("id".into(), section.id.replace(' ', "-").into());
    match (&section.placeholder, body) {
        (_, CodeBody::Static) => drop(object.remove("placeholder")),
        (Some(placeholder @ Component::Series(set)), _) if *placeholder == Component::series(set.layout, vec![]) => {
            object.remove("placeholder");
            if set.layout != SeriesLayout::Rail {
                object.insert("placeholder".into(), to_json(set.layout)?);
            }
        }
        _ => {}
    }
    match body {
        CodeBody::Static => {
            if let (Some(Component::Series(_)), Some(Value::Object(component))) = (&section.component, object.get_mut("component")) {
                let defaults = to_json(SeriesSet::default())?;
                component.retain(|key, value| defaults.get(key) != Some(value));
            }
        }
        _ => drop(object.remove("component")),
    }
    remove_empty_values(&mut description);
    let description = format!("export default {{\n  sections: {},\n", to_js_literal(&json!([description]), 2, false));
    let to_line = |value: Value| to_js_literal(&value, 4, true);
    let layout_name = |layout: &SeriesLayout| to_json(layout).map(|l| l.as_str().unwrap_or_default().to_owned());
    let body = match body {
        CodeBody::Static => String::new(),
        CodeBody::Tracker { page, section, layout } => {
            let page_json = if page.params.is_empty() { json!(page.id) } else { json!({ "id": page.id, "params": page.params }) };
            let mut lines = format!("    const content = await ctx.tracker.section({}, {}, selected, cursor);\n", to_line(page_json), to_line(json!(section)));
            if let Some(layout) = layout {
                let names = LAYOUTS.iter().map(layout_name).collect::<Result<Vec<_>>>()?.join(", ");
                lines += &format!("    // {names}\n    content.component.layout = {};\n", to_line(to_json(layout)?));
                lines += "    // Only some of them: content.component.items = content.component.items.slice(0, 10);\n";
            }
            lines + "    return content;\n"
        }
        CodeBody::Search { query, filters, layout, is_paginated } => {
            let mut filters = to_json(filters)?;
            remove_empty_values(&mut filters);
            let (pattern, next_cursor) = if *is_paginated { ("{ items, cursor: next }", ", cursor: next") } else { ("{ items }", "") };
            let names = LAYOUTS.iter().map(layout_name).collect::<Result<Vec<_>>>()?.join(", ");
            format!(
                "    const {pattern} = await ctx.tracker.search({}, {}, cursor);\n    // {names}\n    const layout = {};\n    return {{ component: {{ type: \"series\", layout, items }}{next_cursor} }};\n",
                to_line(json!(query)),
                to_line(filters),
                to_line(to_json(layout)?),
            )
        }
    };
    if body.is_empty() {
        return Ok(description + "};\n");
    }
    Ok(format!("{description}  async section(page, id, selected, cursor, ctx) {{\n{body}  }},\n}};\n"))
}

/// Removes empty values, which are the default.
fn remove_empty_values(value: &mut Value) {
    match value {
        Value::Object(object) => {
            // The value of a filter has a meaning even if it is empty.
            let is_filter = object.contains_key("value");
            object.values_mut().for_each(remove_empty_values);
            object.retain(|key, v| (is_filter && key == "value") || !(v.is_null() || *v == json!(false) || *v == json!([]) || *v == json!({})));
        }
        Value::Array(items) => items.iter_mut().for_each(remove_empty_values),
        _ => {}
    }
}

/// Writes a value like people write it: names without quotes, and short objects on one line.
fn to_js_literal(value: &Value, indent: usize, is_inline: bool) -> String {
    let is_identifier = |name: &str| name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let to_key = |name: &str| if is_identifier(name) { name.to_owned() } else { json!(name).to_string() };
    let parts = |indent, is_inline| -> Vec<String> {
        match value {
            Value::Object(entries) => {
                let first_keys = ["id", "type", "title"];
                let mut entries: Vec<_> = entries.iter().collect();
                entries.sort_by_key(|(k, _)| first_keys.iter().position(|first| first == k).unwrap_or(first_keys.len()));
                entries.into_iter().map(|(k, v)| format!("{}: {}", to_key(k), to_js_literal(v, indent, is_inline))).collect()
            }
            Value::Array(items) => items.iter().map(|v| to_js_literal(v, indent, is_inline)).collect(),
            _ => vec![],
        }
    };
    let (open, close, space) = match value {
        Value::Object(_) => ("{", "}", " "),
        Value::Array(_) => ("[", "]", ""),
        other => return other.to_string(),
    };
    let inline = parts(indent, true);
    if inline.is_empty() {
        return format!("{open}{close}");
    }
    let inline = format!("{open}{space}{}{space}{close}", inline.join(", "));
    if is_inline || inline.chars().count() + indent <= 72 {
        return inline;
    }
    let padding = " ".repeat(indent + 2);
    let lines: String = parts(indent + 2, false).iter().map(|p| format!("{padding}{p},\n")).collect();
    format!("{open}\n{lines}{}{close}", " ".repeat(indent))
}

pub(super) fn section_not_found() -> CoreError {
    CoreError::internal(t::page_editor::THIS_SECTION_IS_GONE.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    const TRACKER: &str = "export default {
        page: () => ({ sections: [
            { id: 'top', title: 'Top', placeholder: 'ranking', selectors: [{ id: 'days', options: [{ id: '7', title: 'Week' }, { id: '30', title: 'Month' }] }] },
            { id: 'links', title: 'Links', component: { type: 'buttons', buttons: [{ title: 'Go', action: { type: 'openUrl', url: 'https://a.example' } }] } },
        ] }),
        section: (page, id, selected) => ({ component: { type: 'series', layout: 'ranking', items: ['a', 'b', 'c'].map((x) => ({ id: x, title: x + selected.days })) } }),
        search: { query: (text, filters) => ({ items: [{ id: 'x', title: text + JSON.stringify(Object.entries(filters).sort((a, b) => a[0] < b[0] ? -1 : 1)) }] }) },
    }";

    fn home() -> PageRef {
        PageRef { id: "home".into(), title: None, params: HashMap::new() }
    }
    fn tracker() -> String {
        "test".into()
    }
    fn series(content: SectionContent) -> (SeriesLayout, Vec<String>) {
        let Component::Series(list) = content.component else { panic!("{content:?}") };
        (list.layout, list.items.into_iter().map(|i| i.title).collect())
    }

    #[test]
    fn generated_code_shows_the_same_section_until_it_is_changed() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(tracker(), None).await.unwrap();
            let before = core.fetch_page(tracker(), home()).await.unwrap();
            let days = || HashMap::from([("days".to_owned(), "30".to_owned())]);
            let content = || core.fetch_section(tracker(), home(), "top".into(), days(), None);
            let original = content().await.unwrap();

            let code = core.section_code(tracker(), home(), "top".into()).unwrap();
            assert!(code.contains(r#"ctx.tracker.section("home", "top", selected, cursor)"#), "{code}");
            assert!(code.contains(r#"content.component.layout = "ranking""#) && code.contains(r#"placeholder: "ranking""#), "{code}");
            // Unchanged code only changes where the section comes from.
            core.set_section_code(tracker(), home(), Some("top".into()), code.clone()).await.unwrap();
            let unchanged_page = core.cached_page(tracker(), home()).unwrap().value;
            assert!(unchanged_page.sections[0].code.is_some() && !core.editable_sections(tracker(), home()).unwrap()[1].has_custom_code);
            assert_eq!(Section { code: None, ..unchanged_page.sections[0].clone() }, before.sections[0]);
            assert_eq!(content().await.unwrap(), original);
            assert_eq!(core.cached_section(tracker(), home(), "top".into(), days()).unwrap().value, original);

            // Only the most recently used plugins stay loaded.
            for n in 0..20 {
                core.set_section_code(tracker(), home(), Some("top".into()), format!("{code}// {n}")).await.unwrap();
            }
            assert!(core.running.count() < 10, "{}", core.running.count());

            let changed = code.replace("layout = \"ranking\"", "layout = \"grid\"").replace("// Only some of them: ", "").replace("10", "2").replace("\"Top\"", "\"Two\"");
            core.set_section_code(tracker(), home(), Some("top".into()), changed.clone()).await.unwrap();
            let page = core.fetch_page(tracker(), home()).await.unwrap();
            assert_ne!(page.sections[0].code, unchanged_page.sections[0].code, "or apps would keep what they show");
            assert_eq!(page.sections[0].title.as_deref(), Some("Two"));
            assert_eq!(series(content().await.unwrap()), (SeriesLayout::Grid, vec!["a30".into(), "b30".into()]));
            assert_eq!(core.section_code(tracker(), home(), "top".into()).unwrap(), changed.trim());

            // The changed code as a new section next to the tracker's.
            let ids = core.set_section_code(tracker(), home(), None, changed.clone()).await.unwrap();
            assert_eq!(ids, ["own 1"]);
            core.reset_section_code(tracker(), home(), "top".into()).unwrap();
            let page = core.fetch_page(tracker(), home()).await.unwrap();
            assert_eq!(page.sections.iter().map(|s| (s.id.as_str(), s.title.as_deref().unwrap())).collect::<Vec<_>>(), [("own 1", "Two"), ("top", "Top"), ("links", "Links")]);
            assert_eq!(series(core.fetch_section(tracker(), home(), "own 1".into(), days(), None).await.unwrap()).1.len(), 2);
            assert!(!core.editable_sections(tracker(), home()).unwrap()[1].has_custom_code);
            core.remove_section(tracker(), home(), "own 1".into()).unwrap();
            assert_eq!(core.fetch_page(tracker(), home()).await.unwrap(), before);
        });
    }

    #[test]
    fn generated_code_works_for_every_kind_of_section() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(tracker(), None).await.unwrap();
            core.fetch_page(tracker(), home()).await.unwrap();
            let filters = HashMap::from([("only".to_owned(), FilterValue::Toggle { value: false }), ("in-list".to_owned(), FilterValue::MultiSelect { include: vec!["a".into()], exclude: vec![] })]);
            for source in [
                SectionSource::Search { query: "so \"lo\"".into(), filters, layout: SearchLayout::Grid },
                SectionSource::Library { kind: LibraryRailKind::History },
                SectionSource::OtherPage { page: home(), section: "top".into() },
                SectionSource::OtherPage { page: home(), section: "links".into() },
            ] {
                core.add_section(tracker(), home(), "Mine".into(), source).unwrap();
            }
            for section in core.editable_sections(tracker(), home()).unwrap() {
                let content = async |section: Section| match section.component {
                    Some(component) => SectionContent::new(component, None),
                    None => core.fetch_section(tracker(), home(), section.id, HashMap::from([("days".to_owned(), "7".to_owned())]), None).await.unwrap(),
                };
                let found = || core.cached_page(tracker(), home()).unwrap().value.sections.into_iter().find(|s| s.id == section.id).unwrap();
                let before = content(found()).await;
                let code = core.section_code(tracker(), home(), section.id.clone()).unwrap();
                core.set_section_code(tracker(), home(), Some(section.id.clone()), code.clone()).await.unwrap_or_else(|e| panic!("{e}\n{code}"));
                assert_eq!(content(found()).await, before, "{code}");
            }
            // The built-in tracker has no website, but its sections can have code as well.
            let json = r#"{ "id": "hi", "title": "Hi", "component": { "type": "notice", "text": "Hello" } }"#;
            core.set_section_code(BUILT_IN.into(), home(), None, json.into()).await.unwrap();
        });
    }

    #[test]
    fn code_with_errors_is_not_saved() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(tracker(), None).await.unwrap();
            let before = core.fetch_page(tracker(), home()).await.unwrap();
            for text in [
                "",
                "{ nope",
                "[]",
                "export default {}",
                "export default { sections: () => { throw new Error('no') } }",
                "export default { sections: [{ id: 'a' }] }",
                "export default { sections: [{ id: 'a' }], section: () => { throw new Error('no') } }",
                "export default { sections: [{ id: 'a' }], section: () => ({ component: 3 }) }",
            ] {
                assert!(core.set_section_code(tracker(), home(), None, text.into()).await.is_err(), "{text}");
            }
            assert_eq!(core.fetch_page(tracker(), home()).await.unwrap(), before);
            // Several sections at once keep their order.
            let code = r#"[{ "id": "a", "title": "A", "component": { "type": "notice", "text": "1" } }, { "id": "b", "title": "B", "component": { "type": "notice", "text": "2" } }]"#;
            let ids = core.set_section_code(tracker(), home(), None, code.into()).await.unwrap();
            let page = core.fetch_page(tracker(), home()).await.unwrap();
            assert_eq!(page.sections[..2].iter().map(|s| s.title.as_deref().unwrap()).collect::<String>(), "AB");
            // Each section uses its own part of the code.
            core.set_section_code(tracker(), home(), Some(ids[1].clone()), code.replace("\"B\"", "\"C\"")).await.unwrap();
            assert_eq!(core.fetch_page(tracker(), home()).await.unwrap().sections[1].title.as_deref(), Some("C"));
        });
    }
}
