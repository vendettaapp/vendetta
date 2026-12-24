//! The code of a section, which the reader can look at, change, and make new sections from. It is a small plugin with one
//! section. What the tracker's own section shows can be asked for from inside, so changing a little takes a few lines.

use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::arranging::*;
use super::own_sections::Later;
use crate::all_sources::BUILT_IN;
use crate::model::*;
use crate::net::Net;
use crate::t;
use crate::trackers::install::sha256;
use crate::trackers::manifest::Manifest;
use crate::trackers::plugin::{Host, Plugin};
use crate::{CoreError, Result, Vendetta};

const LAYOUTS: [SeriesLayout; 10] = [
    SeriesLayout::Rail, SeriesLayout::Grid, SeriesLayout::Large, SeriesLayout::Full, SeriesLayout::Focus, SeriesLayout::Columns, SeriesLayout::Compact,
    SeriesLayout::Rows, SeriesLayout::Ranking, SeriesLayout::Updates,
];

/// What the reader wrote for a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Code {
    pub(super) text: String,
    /// As the code describes it, so that pages don't have to run it first.
    pub(super) section: Section,
}
impl Code {
    /// In place of what was there.
    pub(super) fn over(&self, old: &Section) -> Section {
        Section { id: old.id.clone(), tab: old.tab.clone(), optional: old.optional, code: Some(sha256(self.text.as_bytes())), ..self.section.clone() }
    }
    pub(super) async fn content(&self, core: &Vendetta, tracker: &str, page: &PageRef, selected: &HashMap<String, String>, cursor: &Option<String>) -> Result<SectionContent> {
        if let Some(component) = &self.section.component {
            return Ok(SectionContent { component: component.clone(), cursor: None });
        }
        let selected: BTreeMap<_, _> = selected.iter().collect();
        core.code(tracker, &self.text).await?.call("section", (page, &self.section.id, selected, cursor), &core.environment(tracker)?).await
    }
}

/// How to find the running code of a tracker's sections.
pub(crate) fn running_key(tracker: &str) -> String {
    format!("code:{tracker}:")
}

/// What was written or pasted, as a module that the plugin runtime takes. JSON is fine for fixed content.
pub(super) fn module(text: &str) -> Result<String> {
    if !text.starts_with(['{', '[']) {
        return Ok(text.to_owned());
    }
    let value: Value = serde_json::from_str(text).map_err(|e| CoreError::plugin(t::page_editor::json_mistake(e)))?;
    let sections = match value {
        Value::Array(_) => value,
        Value::Object(ref all) if all.contains_key("sections") => all["sections"].clone(),
        one => Value::Array(vec![one]),
    };
    Ok(format!("export default {{ sections: {sections} }}"))
}

#[uniffi::export]
impl Vendetta {
    /// The code of a section: what the reader made of it, or else what does the same as the section.
    pub fn section_code(&self, tracker: String, page: PageRef, section: String) -> Result<String> {
        let changes = self.arrangement(&tracker, &page.id)?;
        if let Some(code) = changes.code.get(&section) {
            return Ok(code.text.clone());
        }
        if let Some(own) = changes.own.iter().find(|o| o.id == section) {
            let mut sections = vec![];
            self.add_own(&tracker, &changes, &mut sections);
            let described = sections.into_iter().find(|s| s.id == section).ok_or_else(gone)?;
            return match &own.source {
                Some(SectionSource::Search { query, filters, layout }) => written(&described, &Body::Search { query, filters, layout: layout.into(), goes_on: layout.goes_on() }),
                Some(SectionSource::Borrowed { page, section }) => written(&described, &self.asking(&tracker, page, section, &described)),
                Some(SectionSource::Library { .. }) | None => written(&described, &Body::Fixed),
            };
        }
        let known = self.plain_page(&tracker, &page).and_then(|p| p.sections.into_iter().find(|s| s.id == section)).ok_or_else(gone)?;
        // What leads somewhere or tells something is easier to change as it is.
        let is_fixed = match &known.component {
            Some(Component::Series(set)) => set.library.is_some(),
            Some(component) => matches!(component, Component::Buttons(_) | Component::Text(_) | Component::Links(_) | Component::Chips(_)),
            None => false,
        };
        if is_fixed { written(&known, &Body::Fixed) } else { written(&known, &self.asking(&tracker, &page, &section, &known)) }
    }
    /// Tries it before it is kept. Without a `section`, each of those in the code is added at the top of the page. Returns their ids.
    pub async fn set_section_code(&self, tracker: String, page: PageRef, section: Option<String>, text: String) -> Result<Vec<String>> {
        let text = text.trim().to_owned();
        let plugin = self.load_code(&tracker, &text).await?;
        let described: Option<Vec<Value>> = plugin.call("sections?", (&page,), &self.environment(&tracker)?).await?;
        let described: Vec<Section> = described
            .unwrap_or_default()
            .into_iter()
            .map(|s| serde_json::from_value(s).map_err(|e| CoreError::plugin(t::page_editor::section_mistake(e))))
            .collect::<Result<_>>()?;
        let mut codes: Vec<_> = described.into_iter().map(|section| Code { text: text.clone(), section }).collect();
        let changes = self.arrangement(&tracker, &page.id)?;
        if let Some(section) = &section {
            let same = changes.code.get(section).map_or(section, |c| &c.section.id);
            let index = codes.iter().position(|c| c.section.id == *same).unwrap_or(0);
            codes = codes.into_iter().skip(index).take(1).collect();
        }
        if codes.is_empty() {
            return Err(CoreError::plugin(t::page_editor::THE_CODE_HAS_NO_SECTION.get()));
        }
        self.running.put(self.code_key(&tracker, &text), Arc::new(plugin));
        for code in &codes {
            let selected = code.section.selectors.iter().filter_map(|s| Some((s.id.clone(), s.selected.clone().or_else(|| Some(s.options.first()?.id.clone()))?))).collect();
            match code.content(self, &tracker, &page, &selected, &None).await {
                // That says nothing about the code.
                Ok(_) | Err(CoreError::Network { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        match section {
            Some(id) => {
                let code = codes.remove(0);
                self.rearrange(&tracker, &page.id, |a| drop(a.code.insert(id.clone(), code)))?;
                Ok(vec![id])
            }
            None => {
                let mut ids = vec![];
                // Each goes to the top.
                for code in codes.into_iter().rev() {
                    let title = code.section.title.clone().unwrap_or_default();
                    ids.insert(0, self.add(&tracker, &page, title, None, Some(code))?);
                }
                Ok(ids)
            }
        }
    }
    /// As it was before its code was changed.
    pub fn reset_section_code(&self, tracker: String, page: PageRef, section: String) -> Result<()> {
        self.rearrange(&tracker, &page.id, |a| drop(a.code.remove(&section)))
    }
}

impl Vendetta {
    fn asking<'a>(&self, tracker: &str, page: &'a PageRef, section: &'a str, described: &Section) -> Body<'a> {
        let selected = described.selectors.iter().filter_map(|s| Some((s.id.clone(), s.selected.clone().or_else(|| Some(s.options.first()?.id.clone()))?))).collect();
        let shown = described.component.clone().or_else(|| self.cached_tracker_section(tracker.to_owned(), page.clone(), section.to_owned(), selected).map(|c| c.value.component));
        let layout = shown.as_ref().or(described.placeholder.as_ref()).and_then(|c| match c {
            Component::Series(set) => Some(set.layout),
            _ => None,
        });
        Body::Tracker { page, section, layout }
    }
    fn code_key(&self, tracker: &str, text: &str) -> String {
        format!("{}{}", running_key(tracker), sha256(text.as_bytes()))
    }
    async fn code(&self, tracker: &str, text: &str) -> Result<Arc<Plugin>> {
        self.running.get(&self.code_key(tracker, text), self.load_code(tracker, text)).await
    }
    async fn load_code(&self, tracker: &str, text: &str) -> Result<Plugin> {
        // The built-in tracker has no website.
        let manifest = if tracker == BUILT_IN { nowhere()? } else { self.manifest(tracker)? };
        // Whoever wrote it may not be who runs it, so its own requests are never made for the account.
        let net = Net::new(self.platform.clone(), self.store.clone(), manifest, None);
        let host = Asked { core: self.me.get().cloned().unwrap_or_default(), tracker: tracker.to_owned() };
        Plugin::load(&format!("{tracker} code"), module(text)?, Arc::new(net), Some(Arc::new(host))).await
    }
}

fn nowhere() -> Result<Manifest> {
    let manifest = json!({ "formatVersion": 1, "id": BUILT_IN, "name": "", "version": "1.0.0", "minAppVersion": "0.0.1", "hosts": [] });
    serde_json::from_value(manifest).map_err(CoreError::internal)
}

/// `ctx.tracker`.
struct Asked {
    core: std::sync::Weak<Vendetta>,
    tracker: String,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Question {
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
impl Host for Asked {
    fn ask(&self, question: String) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
        let (core, tracker) = (self.core.upgrade(), self.tracker.clone());
        Box::pin(async move {
            let core = core.ok_or_else(gone)?;
            let answer = match serde_json::from_str(&question).map_err(CoreError::plugin)? {
                Question::Section { page, section, selected, cursor } => {
                    let there = core.plain_page(&tracker, &page).and_then(|p| p.sections.into_iter().find(|s| s.id == section)).and_then(|s| s.component);
                    let content = match there {
                        Some(component) => SectionContent { component, cursor: None },
                        None => {
                            let content: Later<Result<SectionContent>> = Box::pin(core.tracker_section(tracker, page, section, selected, cursor));
                            content.await?
                        }
                    };
                    serde_json::to_string(&content)
                }
                Question::Search { query, filters, cursor } => serde_json::to_string(&core.search(tracker, query, filters, cursor).await?),
            };
            answer.map_err(CoreError::internal)
        })
    }
}

/// What comes after the description of a section.
enum Body<'a> {
    /// The description has it all.
    Fixed,
    Tracker { page: &'a PageRef, section: &'a str, layout: Option<SeriesLayout> },
    Search { query: &'a str, filters: &'a HashMap<String, FilterValue>, layout: SeriesLayout, goes_on: bool },
}

fn plain(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(CoreError::internal)
}

fn written(section: &Section, body: &Body) -> Result<String> {
    let mut described = plain(section)?;
    let all = described.as_object_mut().ok_or_else(gone)?;
    for key in ["code", "tab", "optional"] {
        all.remove(key);
    }
    // Ids with a space are the app's.
    all.insert("id".into(), section.id.replace(' ', "-").into());
    match (&section.placeholder, body) {
        (_, Body::Fixed) => drop(all.remove("placeholder")),
        (Some(shape @ Component::Series(set)), _) if *shape == Component::series(set.layout, vec![]) => {
            all.remove("placeholder");
            if set.layout != SeriesLayout::Rail {
                all.insert("placeholder".into(), plain(set.layout)?);
            }
        }
        _ => {}
    }
    match body {
        Body::Fixed => {
            if let (Some(Component::Series(_)), Some(Value::Object(component))) = (&section.component, all.get_mut("component")) {
                let usual = plain(SeriesSet::default())?;
                component.retain(|key, value| usual.get(key) != Some(value));
            }
        }
        _ => drop(all.remove("component")),
    }
    tidy(&mut described);
    let described = format!("export default {{\n  sections: {},\n", literal(&json!([described]), 2, false));
    let line = |value: Value| literal(&value, 4, true);
    let name = |layout: &SeriesLayout| plain(layout).map(|l| l.as_str().unwrap_or_default().to_owned());
    let body = match body {
        Body::Fixed => String::new(),
        Body::Tracker { page, section, layout } => {
            let place = if page.params.is_empty() { json!(page.id) } else { json!({ "id": page.id, "params": page.params }) };
            let mut lines = format!("    const content = await ctx.tracker.section({}, {}, selected, cursor);\n", line(place), line(json!(section)));
            if let Some(layout) = layout {
                let names = LAYOUTS.iter().map(name).collect::<Result<Vec<_>>>()?.join(", ");
                lines += &format!("    // {names}\n    content.component.layout = {};\n", line(plain(layout)?));
                lines += "    // Only some of them: content.component.items = content.component.items.slice(0, 10);\n";
            }
            lines + "    return content;\n"
        }
        Body::Search { query, filters, layout, goes_on } => {
            let mut filters = plain(filters)?;
            tidy(&mut filters);
            let (found, next) = if *goes_on { ("{ items, cursor: next }", ", cursor: next") } else { ("{ items }", "") };
            let names = LAYOUTS.iter().map(name).collect::<Result<Vec<_>>>()?.join(", ");
            format!(
                "    const {found} = await ctx.tracker.search({}, {}, cursor);\n    // {names}\n    const layout = {};\n    return {{ component: {{ type: \"series\", layout, items }}{next} }};\n",
                line(json!(query)),
                line(filters),
                line(plain(layout)?),
            )
        }
    };
    if body.is_empty() {
        return Ok(described + "};\n");
    }
    Ok(format!("{described}  async section(page, id, selected, cursor, ctx) {{\n{body}  }},\n}};\n"))
}

/// Without what says nothing.
fn tidy(value: &mut Value) {
    match value {
        Value::Object(all) => {
            // The value of a filter means something, whatever it is.
            let is_filter = all.contains_key("value");
            all.values_mut().for_each(tidy);
            all.retain(|key, v| (is_filter && key == "value") || !(v.is_null() || *v == json!(false) || *v == json!([]) || *v == json!({})));
        }
        Value::Array(all) => all.iter_mut().for_each(tidy),
        _ => {}
    }
}

/// The way people write it: names without quotes, and short things in one line.
fn literal(value: &Value, indent: usize, in_line: bool) -> String {
    let is_name = |key: &str| key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let key = |key: &str| if is_name(key) { key.to_owned() } else { json!(key).to_string() };
    let parts = |indent, in_line| -> Vec<String> {
        match value {
            Value::Object(all) => {
                let first = ["id", "type", "title"];
                let mut all: Vec<_> = all.iter().collect();
                all.sort_by_key(|(k, _)| first.iter().position(|f| f == k).unwrap_or(first.len()));
                all.into_iter().map(|(k, v)| format!("{}: {}", key(k), literal(v, indent, in_line))).collect()
            }
            Value::Array(all) => all.iter().map(|v| literal(v, indent, in_line)).collect(),
            _ => vec![],
        }
    };
    let (open, close, space) = match value {
        Value::Object(_) => ("{", "}", " "),
        Value::Array(_) => ("[", "]", ""),
        other => return other.to_string(),
    };
    let short = parts(indent, true);
    if short.is_empty() {
        return format!("{open}{close}");
    }
    let short = format!("{open}{space}{}{space}{close}", short.join(", "));
    if in_line || short.chars().count() + indent <= 72 {
        return short;
    }
    let pad = " ".repeat(indent + 2);
    let lines: String = parts(indent + 2, false).iter().map(|p| format!("{pad}{p},\n")).collect();
    format!("{open}\n{lines}{}{close}", " ".repeat(indent))
}

pub(super) fn gone() -> CoreError {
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
    fn t() -> String {
        "test".into()
    }
    fn series(content: SectionContent) -> (SeriesLayout, Vec<String>) {
        let Component::Series(set) = content.component else { panic!("{content:?}") };
        (set.layout, set.items.into_iter().map(|i| i.title).collect())
    }

    #[test]
    fn code_does_what_the_section_does_until_it_is_changed() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(t(), None).await.unwrap();
            let before = core.page(t(), home()).await.unwrap();
            let days = || HashMap::from([("days".to_owned(), "30".to_owned())]);
            let content = || core.section(t(), home(), "top".into(), days(), None);
            let plain = content().await.unwrap();

            let code = core.section_code(t(), home(), "top".into()).unwrap();
            assert!(code.contains(r#"ctx.tracker.section("home", "top", selected, cursor)"#), "{code}");
            assert!(code.contains(r#"content.component.layout = "ranking""#) && code.contains(r#"placeholder: "ranking""#), "{code}");
            // As it is, it changes nothing but where the section comes from.
            core.set_section_code(t(), home(), Some("top".into()), code.clone()).await.unwrap();
            let same = core.cached_page(t(), home()).unwrap().value;
            assert!(same.sections[0].code.is_some() && !core.page_parts(t(), home()).unwrap()[1].has_own_code);
            assert_eq!(Section { code: None, ..same.sections[0].clone() }, before.sections[0]);
            assert_eq!(content().await.unwrap(), plain);
            assert_eq!(core.cached_section(t(), home(), "top".into(), days()).unwrap().value, plain);

            let changed = code.replace("layout = \"ranking\"", "layout = \"grid\"").replace("// Only some of them: ", "").replace("10", "2").replace("\"Top\"", "\"Two\"");
            core.set_section_code(t(), home(), Some("top".into()), changed.clone()).await.unwrap();
            let page = core.page(t(), home()).await.unwrap();
            assert_ne!(page.sections[0].code, same.sections[0].code, "or apps would keep what they show");
            assert_eq!(page.sections[0].title.as_deref(), Some("Two"));
            assert_eq!(series(content().await.unwrap()), (SeriesLayout::Grid, vec!["a30".into(), "b30".into()]));
            assert_eq!(core.section_code(t(), home(), "top".into()).unwrap(), changed.trim());

            // The same as another section, next to the tracker's.
            let ids = core.set_section_code(t(), home(), None, changed.clone()).await.unwrap();
            assert_eq!(ids, ["own 1"]);
            core.reset_section_code(t(), home(), "top".into()).unwrap();
            let page = core.page(t(), home()).await.unwrap();
            assert_eq!(page.sections.iter().map(|s| (s.id.as_str(), s.title.as_deref().unwrap())).collect::<Vec<_>>(), [("own 1", "Two"), ("top", "Top"), ("links", "Links")]);
            assert_eq!(series(core.section(t(), home(), "own 1".into(), days(), None).await.unwrap()).1.len(), 2);
            assert!(!core.page_parts(t(), home()).unwrap()[1].has_own_code);
            core.remove_section(t(), home(), "own 1".into()).unwrap();
            assert_eq!(core.page(t(), home()).await.unwrap(), before);
        });
    }

    #[test]
    fn every_kind_of_section_has_code_that_works() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(t(), None).await.unwrap();
            core.page(t(), home()).await.unwrap();
            let filters = HashMap::from([("only".to_owned(), FilterValue::Toggle { value: false }), ("in-list".to_owned(), FilterValue::MultiSelect { include: vec!["a".into()], exclude: vec![] })]);
            for source in [
                SectionSource::Search { query: "so \"lo\"".into(), filters, layout: SearchLayout::Grid },
                SectionSource::Library { show: LibraryRailKind::History },
                SectionSource::Borrowed { page: home(), section: "top".into() },
                SectionSource::Borrowed { page: home(), section: "links".into() },
            ] {
                core.add_section(t(), home(), "Mine".into(), source).unwrap();
            }
            for part in core.page_parts(t(), home()).unwrap() {
                let content = async |section: Section| match section.component {
                    Some(component) => SectionContent { component, cursor: None },
                    None => core.section(t(), home(), section.id, HashMap::from([("days".to_owned(), "7".to_owned())]), None).await.unwrap(),
                };
                let found = || core.cached_page(t(), home()).unwrap().value.sections.into_iter().find(|s| s.id == part.id).unwrap();
                let before = content(found()).await;
                let code = core.section_code(t(), home(), part.id.clone()).unwrap();
                core.set_section_code(t(), home(), Some(part.id.clone()), code.clone()).await.unwrap_or_else(|e| panic!("{e}\n{code}"));
                assert_eq!(content(found()).await, before, "{code}");
            }
            // The app's own tracker has no website, but sections all the same.
            let json = r#"{ "id": "hi", "title": "Hi", "component": { "type": "notice", "text": "Hello" } }"#;
            core.set_section_code(BUILT_IN.into(), home(), None, json.into()).await.unwrap();
        });
    }

    #[test]
    fn code_that_does_not_work_is_not_kept() {
        let fixture = Fixture::with(TRACKER);
        let core = fixture.open();
        futures_executor::block_on(async {
            core.install_tracker(t(), None).await.unwrap();
            let before = core.page(t(), home()).await.unwrap();
            for bad in [
                "",
                "{ nope",
                "[]",
                "export default {}",
                "export default { sections: () => { throw new Error('no') } }",
                "export default { sections: [{ id: 'a' }] }",
                "export default { sections: [{ id: 'a' }], section: () => { throw new Error('no') } }",
                "export default { sections: [{ id: 'a' }], section: () => ({ component: 3 }) }",
            ] {
                assert!(core.set_section_code(t(), home(), None, bad.into()).await.is_err(), "{bad}");
            }
            assert_eq!(core.page(t(), home()).await.unwrap(), before);
            // Several at once, in their order.
            let two = r#"[{ "id": "a", "title": "A", "component": { "type": "notice", "text": "1" } }, { "id": "b", "title": "B", "component": { "type": "notice", "text": "2" } }]"#;
            let ids = core.set_section_code(t(), home(), None, two.into()).await.unwrap();
            let page = core.page(t(), home()).await.unwrap();
            assert_eq!(page.sections[..2].iter().map(|s| s.title.as_deref().unwrap()).collect::<String>(), "AB");
            // Each stays the one it is.
            core.set_section_code(t(), home(), Some(ids[1].clone()), two.replace("\"B\"", "\"C\"")).await.unwrap();
            assert_eq!(core.page(t(), home()).await.unwrap().sections[1].title.as_deref(), Some("C"));
        });
    }
}
