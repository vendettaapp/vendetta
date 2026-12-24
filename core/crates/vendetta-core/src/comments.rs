//! What people say about a series or a chapter. It comes from a plugin of its own kind, so that every tracker can show it,
//! also those whose site has no comments.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::empty;
use crate::backup::import::{ImportMatch, LIKELY, fit, links};
use crate::model::*;
use crate::series::chapters::{Chapter, add_tab};
use crate::store::InstalledTracker;
use crate::t;
use crate::trackers::existing;
use crate::trackers::manifest::{Manifest, PluginKind};
use crate::{AvailableTracker, CachedPage, CachedSection, CoreError, Result, Vendetta};

/// The id of the page about a chapter. On the page of a series, the section's id goes on with the series.
const PAGE: &str = "app.comments";
/// Which plugins don't show where.
pub(crate) const SETTING: &str = "comments";
/// The choice between several of them on the page of a series.
const SELECTOR: &str = "provider";
/// The choice between those that most people like and the newest.
const SORT: &str = "sort";
const NEWEST: &str = "newest";

/// What comments can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CommentPlace {
    Series,
    Chapters,
}

/// Those that the reader turned off. New ones show right away.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Off {
    series: Vec<String>,
    chapters: Vec<String>,
}
impl Off {
    fn at(&mut self, place: CommentPlace) -> &mut Vec<String> {
        match place {
            CommentPlace::Series => &mut self.series,
            CommentPlace::Chapters => &mut self.chapters,
        }
    }
}

/// Where comments come from.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommentsProvider {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub icon_path: Option<String>,
    /// Whether its comments show on series. Nothing if it has none about them.
    pub on_series: Option<bool>,
    /// The same for chapters.
    pub on_chapters: Option<bool>,
}

/// What a provider needs to find a chapter of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AboutChapter {
    number: Option<String>,
    volume: Option<String>,
    title: Option<String>,
    language: Option<String>,
}

/// What the plugin's `thread` returns.
#[derive(Debug, Deserialize)]
struct Thread {
    id: String,
    /// The same one, but with the newest first.
    #[serde(default)]
    newest: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    count: Option<u32>,
}
#[derive(Debug, Deserialize)]
struct Answer {
    comments: Vec<Comment>,
    #[serde(default)]
    cursor: Option<String>,
}

/// The series as the provider calls it.
enum Place {
    /// `matched` when it was found by its name, which can be wrong.
    Known { id: String, matched: bool },
    Unsure,
    Missing,
}

#[uniffi::export]
impl Vendetta {
    /// All that were added, whether they show or not.
    pub fn comments_providers(&self) -> Result<Vec<CommentsProvider>> {
        let mut off = self.comments_off()?;
        Ok(self.installed(PluginKind::Comments)?.into_iter().map(|(_, m)| self.described_provider(m, &mut off)).collect())
    }
    /// Turns the comments of one on or off, for series and chapters apart.
    pub fn show_comments(&self, provider: String, place: CommentPlace, on: bool) -> Result<()> {
        let mut off = self.comments_off()?;
        off.at(place).retain(|id| *id != provider);
        if !on {
            off.at(place).push(provider);
        }
        self.store_options(SETTING, &off)
    }
    /// Those that can be added.
    pub fn available_comments_providers(&self) -> Result<Vec<AvailableTracker>> {
        self.available(PluginKind::Comments)
    }
    /// Its comments show from then on.
    pub async fn install_comments_provider(&self, id: String, repository: Option<String>) -> Result<CommentsProvider> {
        let manifest = self.install(&id, repository, Some(PluginKind::Comments)).await?;
        Ok(self.described_provider(manifest, &mut self.comments_off()?))
    }
    pub async fn remove_comments_provider(&self, id: String) -> Result<()> {
        self.remove_tracker(id.clone()).await?;
        // Whoever adds it again wants to see it.
        for place in [CommentPlace::Series, CommentPlace::Chapters] {
            self.show_comments(id.clone(), place, true)?;
        }
        Ok(())
    }

    /// Looks for the series where the comments are. What was picked before comes first.
    pub async fn match_comments(&self, provider: String, tracker: String, series: String) -> Result<ImportMatch> {
        let (own, series) = self.real(tracker, series);
        let picked = self.store.comment_series(&provider, &own, &series)?;
        let (mut found, _) = self.find_comments(&provider, own, series).await?;
        if let Some(picked) = picked {
            found.candidates.retain(|c| c.id != picked.id);
            found.candidates.insert(0, picked);
            found.is_certain = true;
        }
        Ok(found)
    }
    pub async fn search_comments(&self, provider: String, query: String) -> Result<Vec<SeriesItem>> {
        self.series_named(&provider, query).await
    }
    pub fn picked_comments(&self, provider: String, tracker: String, series: String) -> Result<Option<SeriesItem>> {
        let (own, series) = self.real(tracker, series);
        self.store.comment_series(&provider, &own, &series)
    }
    /// Nothing makes the app look for it again.
    pub fn pick_comments(&self, provider: String, tracker: String, series: String, item: Option<SeriesItem>) -> Result<()> {
        let (own, series) = self.real(tracker, series);
        self.store.save_comment_series(&provider, &own, &series, item.as_ref())?;
        self.store.clear_cache(Some(&provider))
    }
}

/// The page with what readers say about a chapter. `series` is as the app calls it.
#[uniffi::export]
pub fn chapter_comments(provider: String, series: String, chapter: &Chapter) -> PageRef {
    let title = if chapter.number.is_some() { None } else { chapter.title.clone() };
    let known = [("provider", Some(provider)), ("series", Some(series)), ("number", chapter.number.clone()), ("volume", chapter.volume.clone()), ("title", title), ("language", Some(chapter.language.clone()).filter(|l| !l.is_empty()))];
    PageRef {
        id: PAGE.into(),
        title: Some(t::comments::on_provider(&chapter.name)),
        params: known.into_iter().filter_map(|(key, value)| Some((key.to_owned(), value?))).collect(),
    }
}

impl Vendetta {
    fn comments_off(&self) -> Result<Off> {
        self.stored_options(SETTING)
    }
    fn described_provider(&self, m: Manifest, off: &mut Off) -> CommentsProvider {
        let mut on = |place: CommentPlace| m.comments_on.contains(&place).then(|| !off.at(place).contains(&m.id));
        let (on_series, on_chapters) = (on(CommentPlace::Series), on(CommentPlace::Chapters));
        let icon_path = existing(self.trackers_dir.join(&m.id).join("icon.png"));
        CommentsProvider { icon_path, on_series, on_chapters, id: m.id, name: m.name, description: m.description, version: m.version.to_string() }
    }
    /// The plugins of one kind that work.
    pub(crate) fn installed(&self, kind: PluginKind) -> Result<Vec<(InstalledTracker, Manifest)>> {
        let mut found = vec![];
        for installed in self.store.trackers()? {
            match self.manifest(&installed.id) {
                Ok(m) if m.kind == kind => found.push((installed, m)),
                Ok(_) => {}
                Err(e) => self.platform.log(format!("skipping {}: {e}", installed.id)),
            }
        }
        Ok(found)
    }

    // Where they show

    /// Those that show on the series of a tracker, with the ones from its own site first.
    fn series_providers(&self, tracker: &str) -> Result<Vec<Manifest>> {
        let off = self.comments_off()?;
        let mut all: Vec<_> = self.installed(PluginKind::Comments)?.into_iter().map(|(_, m)| m).filter(|m| m.comments_on.contains(&CommentPlace::Series) && !off.series.contains(&m.id)).collect();
        all.sort_by_key(|m| !m.series_of.iter().any(|t| t == tracker));
        Ok(all)
    }

    /// `tracker` is where the page comes from.
    pub(crate) fn with_comments(&self, tracker: &str, mut page: SeriesPage) -> SeriesPage {
        let shown = self.series_providers(tracker).unwrap_or_default();
        if !shown.is_empty() && !page.page.tabs.iter().any(|t| t.id == "comments") {
            let end = add_tab(&mut page.page, None, "comments", t::comments::COMMENTS.get());
            let sorts = shown.iter().any(|m| m.sorts_comments);
            let options: Vec<_> = shown.into_iter().map(|p| Choice { id: p.id, title: p.name }).collect();
            // With only one there is nothing to choose.
            let mut selectors = if options.len() > 1 { vec![Selector { id: SELECTOR.into(), options, selected: None, style: SelectorStyle::Tabs }] } else { vec![] };
            selectors.extend(sorts.then(sort_choice));
            page.page.sections.push(Section { tab: Some(end), selectors, placeholder: Some(Component::Comments(CommentSet::default())), ..empty(&format!("{PAGE} {}", page.info.id)) });
        }
        page
    }
    pub(crate) fn comments_page(&self, page: &PageRef) -> Option<CachedPage> {
        let sorts = page.params.get("provider").and_then(|id| self.manifest(id).ok()).is_some_and(|m| m.sorts_comments);
        let section = Section { selectors: sorts.then(sort_choice).into_iter().collect(), placeholder: Some(Component::Comments(CommentSet::default())), ..empty(PAGE) };
        (page.id == PAGE).then(|| CachedPage { value: Page { title: page.title.clone(), tabs: vec![], sections: vec![section] }, age_seconds: 0 })
    }

    // What they are

    pub(crate) async fn comments_section(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>, cursor: &Option<String>) -> Result<Option<SectionContent>> {
        let Some((series, chapter)) = about(page, section) else { return Ok(None) };
        let Some(provider) = self.asked_provider(tracker, page, selected, &series) else { return Ok(Some(note(None, t::comments::COMMENTS_ARE_TURNED_OFF.get().into(), vec![]))) };
        // Later pages know which thread they go on with.
        if let Some(cursor) = cursor {
            let (thread, cursor): (String, String) = serde_json::from_str(cursor).map_err(CoreError::internal)?;
            let answer: Answer = self.call(&provider.id, "comments", (&thread, cursor)).await?;
            return Ok(Some(SectionContent { cursor: further(&thread, &answer), component: Component::Comments(CommentSet { items: answer.comments, ..Default::default() }) }));
        }
        let content = self.first_comments(&provider, tracker, &series, chapter.as_ref(), is_newest(selected)).await?;
        self.remember_answer(&provider.id, PAGE, (tracker, &series, &chapter, is_newest(selected)), &content)?;
        Ok(Some(content))
    }
    pub(crate) fn cached_comments(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>) -> Option<Option<CachedSection>> {
        let (series, chapter) = about(page, section)?;
        let provider = self.asked_provider(tracker, page, selected, &series)?;
        Some(self.cached(&provider.id, PAGE, (tracker, &series, &chapter, is_newest(selected))).map(|(value, age_seconds)| CachedSection { value, age_seconds }))
    }

    /// A chapter's page says whose comments it shows, and on a series the reader chooses.
    fn asked_provider(&self, tracker: &str, page: &PageRef, selected: &HashMap<String, String>, series: &str) -> Option<Manifest> {
        match page.params.get("provider").filter(|_| page.id == PAGE).or_else(|| selected.get(SELECTOR)) {
            Some(id) => self.installed(PluginKind::Comments).ok()?.into_iter().map(|(_, m)| m).find(|m| m.id == *id),
            None => self.series_providers(&self.real(tracker.to_owned(), series.to_owned()).0).ok()?.into_iter().next(),
        }
    }

    async fn first_comments(&self, provider: &Manifest, tracker: &str, listed: &str, chapter: Option<&AboutChapter>, newest: bool) -> Result<SectionContent> {
        let name = &provider.name;
        let note_of = |text: String, buttons| note(Some(provider), text, buttons);
        let choose = |title: &str| ActionButton { title: title.into(), icon: Some("search".into()), prominent: false, action: Action::ChooseCommentSeries { provider: provider.id.clone(), series: listed.into() } };
        let (own, series) = self.real(tracker.to_owned(), listed.to_owned());
        let (id, matched) = match self.place(&provider.id, own, series).await? {
            Place::Known { id, matched } => (id, matched),
            Place::Unsure => return Ok(note_of(t::comments::unsure(name), vec![choose(t::comments::CHOOSE_SERIES.get())])),
            Place::Missing => return Ok(note_of(t::comments::missing_series(name), vec![choose(t::comments::LOOK_FOR_IT.get())])),
        };
        let wrong = matched.then(|| choose(t::comments::WRONG_SERIES.get()));
        let Some(thread) = self.call::<Option<Thread>>(&provider.id, "thread", (&id, chapter)).await? else {
            return Ok(note_of(if chapter.is_some() { t::comments::no_chapter(name) } else { t::comments::no_series(name) }, wrong.into_iter().collect()));
        };
        let write = thread.url.map(|url| ActionButton { title: t::comments::WRITE_A_COMMENT.get().into(), icon: Some("pencil".into()), prominent: false, action: Action::OpenUrl { url } });
        let buttons = write.into_iter().chain(wrong).collect();
        let id = thread.newest.filter(|_| newest).unwrap_or(thread.id);
        let answer: Answer = self.call(&provider.id, "comments", (&id, None::<String>)).await?;
        if answer.comments.is_empty() {
            return Ok(note_of(t::comments::none_yet(name), buttons));
        }
        let heading = match thread.count.filter(|n| *n > 0) {
            Some(n) => t::comments::count_on_provider(n.into(), name),
            None => t::comments::on_provider(name),
        };
        Ok(SectionContent { cursor: further(&id, &answer), component: Component::Comments(CommentSet { provider: Some(provider.id.clone()), items: answer.comments, heading: Some(heading), buttons, ..Default::default() }) })
    }

    async fn place(&self, provider: &str, own: String, series: String) -> Result<Place> {
        if let Some(picked) = self.store.comment_series(provider, &own, &series)? {
            return Ok(Place::Known { id: picked.id, matched: true });
        }
        let same = self.manifest(provider)?.series_of;
        if same.contains(&own) {
            return Ok(Place::Known { id: series, matched: false });
        }
        // The reader said that it is the same one.
        if let Some(twin) = self.store.twins(&own, &series)?.into_iter().find(|t| same.contains(&t.tracker)) {
            return Ok(Place::Known { id: twin.item.id, matched: false });
        }
        let (found, is_likely) = self.find_comments(provider, own.clone(), series.clone()).await?;
        match found.candidates.into_iter().next() {
            Some(item) if found.is_certain => {
                self.store.save_comment_series(provider, &own, &series, Some(&item))?;
                Ok(Place::Known { id: item.id, matched: true })
            }
            Some(_) if is_likely => Ok(Place::Unsure),
            // Sites also find what only shares a word.
            _ => Ok(Place::Missing),
        }
    }
    /// And whether the first one is at least called something like it.
    async fn find_comments(&self, provider: &str, own: String, series: String) -> Result<(ImportMatch, bool)> {
        let page = match self.cached_series(own.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => self.series(own, series).await?,
        };
        let titles: Vec<_> = [&page.info.title].into_iter().chain(&page.info.alt_titles).cloned().collect();
        let pages: Vec<_> = links(&page).into_iter().map(str::to_owned).chain(page.info.url.clone()).collect();
        let found = self.find_series(provider, &titles, &pages).await?;
        let is_likely = found.candidates.first().is_some_and(|c| fit(c, &titles) >= LIKELY);
        Ok((found, is_likely))
    }
}

fn sort_choice() -> Selector {
    let options = [("best", t::comments::BEST), (NEWEST, t::comments::NEWEST)].map(|(id, title)| Choice { id: id.into(), title: title.get().into() });
    Selector { id: SORT.into(), options: options.into(), selected: None, style: SelectorStyle::Menu }
}
fn is_newest(selected: &HashMap<String, String>) -> bool {
    selected.get(SORT).is_some_and(|s| s == NEWEST)
}

/// The series, as the app calls it, and the chapter that a section is about.
fn about(page: &PageRef, section: &str) -> Option<(String, Option<AboutChapter>)> {
    let rest = section.strip_prefix(PAGE)?;
    if let Some(series) = rest.strip_prefix(' ') {
        return Some((series.to_owned(), None));
    }
    let get = |key: &str| page.params.get(key).cloned();
    Some((get("series")?, Some(AboutChapter { number: get("number"), volume: get("volume"), title: get("title"), language: get("language") })))
}
fn note(provider: Option<&Manifest>, text: String, buttons: Vec<ActionButton>) -> SectionContent {
    SectionContent { component: Component::Comments(CommentSet { provider: provider.map(|p| p.id.clone()), note: Some(text), buttons, ..Default::default() }), cursor: None }
}
fn further(thread: &str, answer: &Answer) -> Option<String> {
    answer.cursor.as_ref().map(|c| serde_json::json!([thread, c]).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::series::chapters::group;
    use crate::tests::{Fixture, package_with, publish};
    use futures::executor::block_on;
    use serde_json::json;

    const TRACKER: &str = r#"
export default {
  series: (id) => ({ info: { id, title: { a: "The One", b: "Two Alike", c: "Nobody Knows It" }[id] }, page: { sections: [{ id: "x", component: { type: "expandableText", text: "x" } }] } }),
  chapters: () => ({ uploads: [{ id: "u", number: "7" }] }),
};"#;
    const PROVIDER: &str = r#"
const all = [{ id: "one", title: "The One" }, { id: "t1", title: "Two Alike" }, { id: "t2", title: "Two Alike" }];
export default {
  search: (query) => all.filter((s) => s.title === query),
  thread: (series, chapter) => chapter?.number === "404" ? null : { id: `${series}/${chapter?.number ?? ""}`, newest: `new ${series}`, url: "https://talk.example/x", count: 2 },
  comments: (thread, cursor) => ({ comments: [{ author: "A", text: `${thread} ${cursor}` }], cursor: cursor ? null : "2" }),
};"#;

    /// "test" needs "talk", which comes along.
    fn fixture() -> Fixture {
        let f = Fixture::new();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", TRACKER, json!({ "requires": ["talk"] })));
        let talk = package_with("1.0.0", PROVIDER, json!({ "id": "talk", "name": "Talk", "kind": "comments", "seriesOf": ["elsewhere"] }));
        add(&f, "talk", &talk);
        f
    }
    fn add(f: &Fixture, id: &str, package: &[u8]) {
        let index = f.repository().join("index.json");
        let mut known: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
        let file = format!("{id}.vtracker");
        std::fs::write(f.repository().join(&file), package).unwrap();
        let sha256 = crate::trackers::install::sha256(package);
        known["plugins"].as_array_mut().unwrap().push(json!({ "id": id, "name": "Talk", "kind": "comments", "versions": [{ "version": "1.0.0", "minAppVersion": "0.1.0", "url": file, "sha256": sha256 }] }));
        std::fs::write(index, known.to_string()).unwrap();
    }
    fn text(content: &SectionContent) -> (Vec<&str>, Option<&str>, Vec<&str>) {
        let Component::Comments(CommentSet { items, note, buttons, .. }) = &content.component else { panic!("{content:?}") };
        (items.iter().map(|c| c.text.as_str()).collect(), note.as_deref(), buttons.iter().map(|b| b.title.as_str()).collect())
    }

    #[test]
    fn comments_come_along_with_a_tracker_and_show_on_all_of_them() {
        let f = fixture();
        let core = f.open();
        let t = || "test".to_owned();
        block_on(async {
            assert_eq!(core.available_trackers().unwrap().len(), 1, "it is no tracker");
            core.install_tracker(t(), None).await.unwrap();
            let provider = || core.comments_providers().unwrap().remove(0);
            assert_eq!((provider().name.as_str(), provider().on_series, provider().on_chapters), ("Talk", Some(true), Some(true)));
            assert_eq!(core.trackers().unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>(), ["test", BUILT_IN]);

            let page = core.series(t(), "a".into()).await.unwrap().page;
            assert_eq!(page.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().last(), Some(&"comments"));
            let section = page.sections.last().unwrap().id.clone();
            let series = PageRef { id: "series".into(), title: None, params: HashMap::new() };
            let first = core.section(t(), series.clone(), section.clone(), HashMap::new(), None).await.unwrap();
            assert_eq!(text(&first), (vec!["one/ null"], None, vec!["Write a Comment", "Wrong Series?"]));
            assert!(core.cached_section(t(), series.clone(), section.clone(), HashMap::new()).is_some());
            let more = core.section(t(), series, section, HashMap::new(), first.cursor).await.unwrap();
            assert_eq!((text(&more).0, more.cursor.as_deref()), (vec!["one/ 2"], None));

            let about = |series: &str, number: &str| {
                let chapter = Chapter { language: "en".into(), ..group(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": number }] })).unwrap()).remove(0) };
                chapter_comments("talk".into(), series.into(), &chapter)
            };
            let chapter = about("a", "7");
            assert_eq!(chapter.title.as_deref(), Some("Comments on Chapter 7"));
            assert_eq!(core.page(t(), chapter.clone()).await.unwrap().sections[0].id, PAGE);
            let ask = async |tracker: &str, page: PageRef| core.section(tracker.to_owned(), page, PAGE.into(), HashMap::new(), None).await.unwrap();
            assert_eq!(text(&ask("test", chapter).await).0, ["one/7 null"]);
            assert_eq!(text(&ask("test", about("a", "404")).await).1, Some("Talk doesn't have this chapter."));
            assert_eq!(text(&ask(BUILT_IN, about("@test/a", "8")).await).0, ["one/8 null"], "in the combined list too");
            assert_eq!(text(&ask("elsewhere", about("own", "8")).await), (vec!["own/8 null"], None, vec!["Write a Comment"]), "its ids are known");

            assert_eq!(text(&ask("test", about("c", "1")).await).2, ["Look for It…"]);
            assert_eq!(text(&ask("test", about("b", "1")).await).2, ["Choose Series…"]);
            let options = core.match_comments("talk".into(), t(), "b".into()).await.unwrap();
            assert!(!options.is_certain && options.candidates.len() == 2);
            core.pick_comments("talk".into(), t(), "b".into(), Some(options.candidates[1].clone())).unwrap();
            assert_eq!(text(&ask("test", about("b", "1")).await).0, ["t2/1 null"]);

            let tabs = async || core.series(t(), "a".into()).await.unwrap().page.tabs.len();
            let with = tabs().await;
            core.show_comments("talk".into(), CommentPlace::Series, false).unwrap();
            assert_eq!((provider().on_series, provider().on_chapters, tabs().await), (Some(false), Some(true), with - 1));
            core.remove_comments_provider("talk".into()).await.unwrap();
            assert_eq!(core.available_comments_providers().unwrap().iter().filter(|p| !p.installed).count(), 1);
            core.install_comments_provider("talk".into(), None).await.unwrap();
            assert_eq!(provider().on_series, Some(true));

            // On its own, without the tracker that would bring it.
            core.remove_tracker("test".into()).await.unwrap();
            let file = core.make_backup().unwrap();
            core.remove_comments_provider("talk".into()).await.unwrap();
            assert_eq!(core.restore_backup(file).await.unwrap(), Vec::<String>::new());
            assert_eq!(provider().on_series, Some(true), "a backup brings it back");
        });
    }

    #[test]
    fn several_of_them_stand_beside_each_other() {
        let f = fixture();
        let other = package_with("1.0.0", PROVIDER, json!({ "id": "other", "name": "Other", "kind": "comments", "commentsOn": ["series"], "seriesOf": ["test"], "sortsComments": true }));
        add(&f, "other", &other);
        let core = f.open();
        block_on(async {
            core.install_tracker("test".into(), None).await.unwrap();
            assert!(core.series("test".into(), "a".into()).await.unwrap().page.sections.last().unwrap().selectors.is_empty());
            let other = core.install_comments_provider("other".into(), None).await.unwrap();
            assert_eq!((other.on_series, other.on_chapters), (Some(true), None));
            let section = core.series("test".into(), "a".into()).await.unwrap().page.sections.pop().unwrap();
            let options: Vec<_> = section.selectors[0].options.iter().map(|o| o.id.clone()).collect();
            assert_eq!(options, ["other", "talk"], "the site's own come first");
            assert_eq!(section.selectors[1].options.len(), 2);
            let page = PageRef { id: "series".into(), title: None, params: HashMap::new() };
            let newest = core.section("test".into(), page, section.id.clone(), HashMap::from([(SORT.into(), NEWEST.into())]), None).await.unwrap();
            assert_eq!(text(&newest).0, ["new a null"]);
            for id in options {
                let page = PageRef { id: "series".into(), title: None, params: HashMap::new() };
                let found = core.section("test".into(), page, section.id.clone(), HashMap::from([(SELECTOR.into(), id.clone())]), None).await.unwrap();
                let Component::Comments(set) = found.component else { panic!() };
                assert_eq!(set.provider, Some(id));
            }
        });
    }

    #[test]
    fn an_update_brings_only_what_it_newly_needs() {
        let f = fixture();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", TRACKER, json!({})));
        let core = f.open();
        block_on(core.install_tracker("test".into(), None)).unwrap();
        assert!(core.comments_providers().unwrap().is_empty());
        drop(core);
        let newer = |version: &str| {
            publish(&f.repository(), version, &package_with(version, TRACKER, json!({ "requires": ["talk"] })));
            add(&f, "talk", &package_with("1.0.0", PROVIDER, json!({ "id": "talk", "name": "Talk", "kind": "comments" })));
            f.open()
        };
        let core = newer("1.1.0");
        assert_eq!(core.comments_providers().unwrap().len(), 1);
        block_on(core.remove_comments_provider("talk".into())).unwrap();
        drop(core);
        assert!(newer("1.2.0").comments_providers().unwrap().is_empty(), "someone removed it");
    }
}
