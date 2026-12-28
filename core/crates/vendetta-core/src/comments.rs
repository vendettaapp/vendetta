//! Comments about series and chapters. They come from a separate kind of plugin, so that every tracker can show them, even if its own site
//! has no comments.

pub(crate) mod filters;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::empty_section;
use crate::backup::import::{ImportMatch, MIN_LIKELY_SCORE, title_match_score, page_urls};
use crate::log::LogArea;
use crate::model::*;
use crate::series::chapters::{Chapter, add_tab};
use crate::store::InstalledTracker;
use crate::t;
use crate::trackers::path_if_exists;
use crate::trackers::manifest::{Manifest, PluginKind};
use crate::browse::is_fresh;
use crate::{AvailableTracker, CachedPage, CachedSection, CoreError, Result, Vendetta};

/// The id of the page with the comments on a chapter. The section on a series page has this id followed by the id of the series.
const PAGE: &str = "app.comments";
/// The key of the stored `CommentSettings`.
pub(crate) const SETTING: &str = "comments";
/// The id of the selector for the provider on a series page.
const SELECTOR: &str = "provider";
/// The id of the selector for the order: best or newest first.
const SORT: &str = "sort";
const NEWEST: &str = "newest";

/// What comments can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CommentTarget {
    Series,
    Chapters,
}

/// What the user turned off or hid. The comments of a new provider show right away.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct CommentSettings {
    #[serde(rename = "series")]
    disabled_on_series: Vec<String>,
    #[serde(rename = "chapters")]
    disabled_on_chapters: Vec<String>,
    #[serde(rename = "words")]
    hidden_words: Vec<String>,
    #[serde(rename = "people")]
    hidden_authors: Vec<String>,
}
impl CommentSettings {
    fn disabled_providers(&mut self, target: CommentTarget) -> &mut Vec<String> {
        match target {
            CommentTarget::Series => &mut self.disabled_on_series,
            CommentTarget::Chapters => &mut self.disabled_on_chapters,
        }
    }
}

/// An installed plugin that provides comments.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommentsProvider {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub icon_path: Option<String>,
    /// Whether its comments show on series. `None` if it has none for series.
    pub shows_on_series: Option<bool>,
    /// Whether its comments show on chapters. `None` if it has none for chapters.
    pub shows_on_chapters: Option<bool>,
}

/// What a provider needs to know to find a chapter on its own site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChapterQuery {
    number: Option<String>,
    volume: Option<String>,
    title: Option<String>,
    language: Option<String>,
}

/// What the plugin's function `thread` returns.
#[derive(Debug, Deserialize)]
struct Thread {
    id: String,
    /// The id of the same thread with the newest comments first.
    #[serde(default)]
    newest: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    count: Option<u32>,
}
#[derive(Debug, Deserialize)]
struct CommentPage {
    comments: Vec<Comment>,
    #[serde(default)]
    cursor: Option<String>,
}

/// The result of looking for a series on the provider's site.
enum SeriesMatch {
    /// `is_guess` is true when the series was found by its title, which can be wrong.
    Known { id: String, is_guess: bool },
    Ambiguous,
    NotFound,
}

#[uniffi::export]
impl Vendetta {
    /// All installed providers, including those whose comments are turned off.
    pub fn comments_providers(&self) -> Result<Vec<CommentsProvider>> {
        let mut settings = self.comment_settings()?;
        Ok(self.installed_plugins(PluginKind::Comments)?.into_iter().map(|(_, manifest)| self.provider_info(manifest, &mut settings)).collect())
    }
    /// Turns the comments of a provider on or off, separately for series and chapters.
    pub fn set_comments_enabled(&self, provider: String, target: CommentTarget, is_enabled: bool) -> Result<()> {
        let mut settings = self.comment_settings()?;
        settings.disabled_providers(target).retain(|id| *id != provider);
        if !is_enabled {
            settings.disabled_providers(target).push(provider);
        }
        self.store_json(SETTING, &settings)
    }
    /// The providers that can be installed.
    pub fn fetch_available_comments_providers(&self) -> Result<Vec<AvailableTracker>> {
        self.available(PluginKind::Comments)
    }
    /// Installs a provider. Its comments show right away.
    pub async fn install_comments_provider(&self, id: String, repository: Option<String>) -> Result<CommentsProvider> {
        let manifest = self.install(&id, repository, Some(PluginKind::Comments)).await?;
        Ok(self.provider_info(manifest, &mut self.comment_settings()?))
    }
    pub async fn remove_comments_provider(&self, id: String) -> Result<()> {
        self.remove_tracker(id.clone()).await?;
        // If the user installs it again, its comments should show.
        for target in [CommentTarget::Series, CommentTarget::Chapters] {
            self.set_comments_enabled(id.clone(), target, true)?;
        }
        Ok(())
    }

    /// Finds series on the provider's site that may be this one. The series that the user chose before comes first.
    pub async fn match_comment_series(&self, provider: String, tracker: String, series: String) -> Result<ImportMatch> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let chosen = self.store.comment_series(&provider, &tracker, &series)?;
        let (mut result, _) = self.find_series_candidates(&provider, tracker, series).await?;
        if let Some(chosen) = chosen {
            result.candidates.retain(|c| c.id != chosen.id);
            result.candidates.insert(0, chosen);
            result.is_certain = true;
        }
        Ok(result)
    }
    pub async fn search_comment_series(&self, provider: String, query: String) -> Result<Vec<SeriesItem>> {
        self.search_plugin(&provider, query).await
    }
    pub fn comment_series(&self, provider: String, tracker: String, series: String) -> Result<Option<SeriesItem>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        self.store.comment_series(&provider, &tracker, &series)
    }
    /// Saves which series on the provider's site this one is. `None` makes the app search for it again.
    pub fn set_comment_series(&self, provider: String, tracker: String, series: String, item: Option<SeriesItem>) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        self.store.save_comment_series(&provider, &tracker, &series, item.as_ref())?;
        self.store.clear_cache(Some(&provider))
    }
}

/// The page with the comments on a chapter. `series` is the id that the app uses.
#[uniffi::export]
pub fn chapter_comments_page(provider: String, series: String, chapter: &Chapter) -> PageRef {
    let title = if chapter.number.is_some() { None } else { chapter.title.clone() };
    let params = [("provider", Some(provider)), ("series", Some(series)), ("number", chapter.number.clone()), ("volume", chapter.volume.clone()), ("title", title), ("language", Some(chapter.language.clone()).filter(|l| !l.is_empty()))];
    PageRef {
        id: PAGE.into(),
        title: Some(t::comments::on_provider(&chapter.name)),
        params: params.into_iter().filter_map(|(key, value)| Some((key.to_owned(), value?))).collect(),
    }
}

impl Vendetta {
    fn comment_settings(&self) -> Result<CommentSettings> {
        self.load_json(SETTING)
    }
    fn provider_info(&self, manifest: Manifest, settings: &mut CommentSettings) -> CommentsProvider {
        let mut shows_on = |target: CommentTarget| manifest.comments_on.contains(&target).then(|| !settings.disabled_providers(target).contains(&manifest.id));
        let (on_series, on_chapters) = (shows_on(CommentTarget::Series), shows_on(CommentTarget::Chapters));
        let icon_path = path_if_exists(self.trackers_dir.join(&manifest.id).join("icon.png"));
        CommentsProvider { icon_path, shows_on_series: on_series, shows_on_chapters: on_chapters, id: manifest.id, name: manifest.name, description: manifest.description, version: manifest.version.to_string() }
    }
    /// The installed plugins of one kind whose manifest can be read.
    pub(crate) fn installed_plugins(&self, kind: PluginKind) -> Result<Vec<(InstalledTracker, Manifest)>> {
        let mut plugins = vec![];
        for plugin in self.store.trackers()? {
            match self.manifest(&plugin.id) {
                Ok(manifest) if manifest.kind == kind => plugins.push((plugin, manifest)),
                Ok(_) => {}
                Err(e) => self.platform.log_problem(LogArea::Trackers, format!("The plugin {} is left out: {}", plugin.id, e.log_text())),
            }
        }
        Ok(plugins)
    }

    // Where comments show

    /// The providers that show comments on the series of a tracker. The provider that belongs to the tracker's site comes first.
    fn series_providers(&self, tracker: &str) -> Result<Vec<Manifest>> {
        let settings = self.comment_settings()?;
        let mut providers: Vec<_> = self.installed_plugins(PluginKind::Comments)?.into_iter().map(|(_, manifest)| manifest).filter(|manifest| manifest.comments_on.contains(&CommentTarget::Series) && !settings.disabled_on_series.contains(&manifest.id)).collect();
        providers.sort_by_key(|manifest| !manifest.series_of.iter().any(|id| id == tracker));
        Ok(providers)
    }

    /// Adds the comments tab to a series page. `tracker` is the one that the page comes from.
    pub(crate) fn with_comments_tab(&self, tracker: &str, mut page: SeriesPage) -> SeriesPage {
        let providers = self.series_providers(tracker).unwrap_or_default();
        if !providers.is_empty() && !page.page.tabs.iter().any(|t| t.id == "comments") {
            let tab = add_tab(&mut page.page, None, "comments", t::comments::COMMENTS.get());
            let has_sorting = providers.iter().any(|manifest| manifest.sorts_comments);
            let options: Vec<_> = providers.into_iter().map(|manifest| Choice { id: manifest.id, title: manifest.name }).collect();
            // With only one provider there is nothing to choose.
            let mut selectors = if options.len() > 1 { vec![Selector { id: SELECTOR.into(), options, selected: None, style: SelectorStyle::Tabs }] } else { vec![] };
            selectors.extend(has_sorting.then(sort_selector));
            page.page.sections.push(Section { tab: Some(tab), selectors, placeholder: Some(Component::Comments(CommentSet::default())), ..empty_section(&format!("{PAGE} {}", page.info.id)) });
        }
        page
    }
    pub(crate) fn comments_page(&self, page: &PageRef) -> Option<CachedPage> {
        let has_sorting = page.params.get("provider").and_then(|id| self.manifest(id).ok()).is_some_and(|manifest| manifest.sorts_comments);
        let section = Section { selectors: has_sorting.then(sort_selector).into_iter().collect(), placeholder: Some(Component::Comments(CommentSet::default())), ..empty_section(PAGE) };
        (page.id == PAGE).then(|| CachedPage { value: Page { title: page.title.clone(), tabs: vec![], sections: vec![section], follow: None }, age_seconds: 0 })
    }

    // Fetching comments

    pub(crate) async fn fetch_comments_section(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>, cursor: &Option<String>) -> Result<Option<SectionContent>> {
        let Some((series, chapter)) = section_target(page, section) else { return Ok(None) };
        let Some(provider) = self.selected_provider(tracker, page, selected, &series) else { return Ok(Some(message_section(None, t::comments::COMMENTS_ARE_TURNED_OFF.get().into(), vec![]))) };
        // The cursor of a later page contains the thread.
        if let Some(cursor) = cursor {
            let (thread, cursor): (String, String) = serde_json::from_str(cursor).map_err(CoreError::internal)?;
            let comments_page: CommentPage = self.call(&provider.id, "comments", (&thread, cursor)).await?;
            let next_page = next_cursor(&thread, &comments_page);
            return Ok(Some(SectionContent::new(Component::Comments(CommentSet { items: comments_page.comments, ..Default::default() }), next_page)));
        }
        let content = self.fetch_first_comments(&provider, tracker, &series, chapter.as_ref(), is_newest(selected)).await?;
        self.cache_response(&provider.id, PAGE, (tracker, &series, &chapter, is_newest(selected)), &content)?;
        Ok(Some(content))
    }
    pub(crate) fn cached_comments(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>) -> Option<Option<CachedSection>> {
        let (series, chapter) = section_target(page, section)?;
        let provider = self.selected_provider(tracker, page, selected, &series)?;
        Some(self.cached(&provider.id, PAGE, (tracker, &series, &chapter, is_newest(selected))).map(|(value, age_seconds)| CachedSection { value, age_seconds, is_fresh: is_fresh(age_seconds) }))
    }

    /// A chapter's page names its provider. On a series page the user chooses one.
    fn selected_provider(&self, tracker: &str, page: &PageRef, selected: &HashMap<String, String>, series: &str) -> Option<Manifest> {
        match page.params.get("provider").filter(|_| page.id == PAGE).or_else(|| selected.get(SELECTOR)) {
            Some(id) => self.installed_plugins(PluginKind::Comments).ok()?.into_iter().map(|(_, manifest)| manifest).find(|manifest| manifest.id == *id),
            None => self.series_providers(&self.resolve_series(tracker.to_owned(), series.to_owned()).0).ok()?.into_iter().next(),
        }
    }

    async fn fetch_first_comments(&self, provider: &Manifest, tracker: &str, requested_series: &str, chapter: Option<&ChapterQuery>, newest_first: bool) -> Result<SectionContent> {
        let name = &provider.name;
        let message = |text: String, buttons| message_section(Some(provider), text, buttons);
        let choose_button = |title: &str| ActionButton { title: title.into(), icon: Some("search".into()), prominent: false, action: Action::ChooseCommentSeries { provider: provider.id.clone(), series: requested_series.into() } };
        let (tracker, series) = self.resolve_series(tracker.to_owned(), requested_series.to_owned());
        let (id, is_guess) = match self.find_provider_series(&provider.id, tracker, series).await? {
            SeriesMatch::Known { id, is_guess } => (id, is_guess),
            SeriesMatch::Ambiguous => return Ok(message(t::comments::unsure(name), vec![choose_button(t::comments::CHOOSE_SERIES.get())])),
            SeriesMatch::NotFound => return Ok(message(t::comments::missing_series(name), vec![choose_button(t::comments::LOOK_FOR_IT.get())])),
        };
        let wrong_series_button = is_guess.then(|| choose_button(t::comments::WRONG_SERIES.get()));
        let Some(thread) = self.call::<Option<Thread>>(&provider.id, "thread", (&id, chapter)).await? else {
            return Ok(message(if chapter.is_some() { t::comments::no_chapter(name) } else { t::comments::no_series(name) }, wrong_series_button.into_iter().collect()));
        };
        let write_button = thread.url.map(|url| ActionButton { title: t::comments::WRITE_A_COMMENT.get().into(), icon: Some("pencil".into()), prominent: false, action: Action::OpenUrl { url } });
        let buttons = write_button.into_iter().chain(wrong_series_button).collect();
        let id = thread.newest.filter(|_| newest_first).unwrap_or(thread.id);
        let comments_page: CommentPage = self.call(&provider.id, "comments", (&id, None::<String>)).await?;
        if comments_page.comments.is_empty() {
            return Ok(message(t::comments::none_yet(name), buttons));
        }
        let heading = match thread.count.filter(|count| *count > 0) {
            Some(count) => t::comments::count_on_provider(count.into(), name),
            None => t::comments::on_provider(name),
        };
        let next_page = next_cursor(&id, &comments_page);
        Ok(SectionContent::new(Component::Comments(CommentSet { provider: Some(provider.id.clone()), items: comments_page.comments, heading: Some(heading), buttons, ..Default::default() }), next_page))
    }

    async fn find_provider_series(&self, provider: &str, tracker: String, series: String) -> Result<SeriesMatch> {
        if let Some(chosen) = self.store.comment_series(provider, &tracker, &series)? {
            return Ok(SeriesMatch::Known { id: chosen.id, is_guess: true });
        }
        let series_of = self.manifest(provider)?.series_of;
        if series_of.contains(&tracker) {
            return Ok(SeriesMatch::Known { id: series, is_guess: false });
        }
        // The user said that these are the same series.
        if let Some(linked_series) = self.store.linked_series(&tracker, &series)?.into_iter().find(|linked_series| series_of.contains(&linked_series.tracker)) {
            return Ok(SeriesMatch::Known { id: linked_series.item.id, is_guess: false });
        }
        let (result, has_similar_title) = self.find_series_candidates(provider, tracker.clone(), series.clone()).await?;
        match result.candidates.into_iter().next() {
            Some(candidate) if result.is_certain => {
                self.store.save_comment_series(provider, &tracker, &series, Some(&candidate))?;
                Ok(SeriesMatch::Known { id: candidate.id, is_guess: true })
            }
            Some(_) if has_similar_title => Ok(SeriesMatch::Ambiguous),
            // Sites also return results that only share a word with the title.
            _ => Ok(SeriesMatch::NotFound),
        }
    }
    /// Also returns whether the title of the first result is similar.
    async fn find_series_candidates(&self, provider: &str, tracker: String, series: String) -> Result<(ImportMatch, bool)> {
        let page = match self.cached_series(tracker.clone(), series.clone()) {
            Some(cached) => cached.value,
            None => self.load_series(tracker, series).await?,
        };
        let titles: Vec<_> = [&page.info.title].into_iter().chain(&page.info.alt_titles).cloned().collect();
        let urls: Vec<_> = page_urls(&page).into_iter().map(str::to_owned).chain(page.info.url.clone()).collect();
        let result = self.match_series(provider, &titles, &urls).await?;
        let has_similar_title = result.candidates.first().is_some_and(|candidate| title_match_score(candidate, &titles) >= MIN_LIKELY_SCORE);
        Ok((result, has_similar_title))
    }
}

fn sort_selector() -> Selector {
    let options = [("best", t::comments::BEST), (NEWEST, t::comments::NEWEST)].map(|(id, title)| Choice { id: id.into(), title: title.get().into() });
    Selector { id: SORT.into(), options: options.into(), selected: None, style: SelectorStyle::Menu }
}
fn is_newest(selected: &HashMap<String, String>) -> bool {
    selected.get(SORT).is_some_and(|s| s == NEWEST)
}

/// The id of the series and the chapter that a section is about.
fn section_target(page: &PageRef, section: &str) -> Option<(String, Option<ChapterQuery>)> {
    let suffix = section.strip_prefix(PAGE)?;
    if let Some(series) = suffix.strip_prefix(' ') {
        return Some((series.to_owned(), None));
    }
    let param = |key: &str| page.params.get(key).cloned();
    Some((param("series")?, Some(ChapterQuery { number: param("number"), volume: param("volume"), title: param("title"), language: param("language") })))
}
fn message_section(provider: Option<&Manifest>, text: String, buttons: Vec<ActionButton>) -> SectionContent {
    SectionContent::new(Component::Comments(CommentSet { provider: provider.map(|manifest| manifest.id.clone()), note: Some(text), buttons, ..Default::default() }), None)
}
fn next_cursor(thread: &str, page: &CommentPage) -> Option<String> {
    page.cursor.as_ref().map(|cursor| serde_json::json!([thread, cursor]).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::series::chapters::group_uploads;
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

    /// The tracker "test" requires the provider "talk", which is installed with it.
    fn fixture() -> Fixture {
        let f = Fixture::new();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", TRACKER, json!({ "requires": ["talk"] })));
        let talk = package_with("1.0.0", PROVIDER, json!({ "id": "talk", "name": "Talk", "kind": "comments", "seriesOf": ["elsewhere"] }));
        add(&f, "talk", &talk);
        f
    }
    fn add(f: &Fixture, id: &str, package: &[u8]) {
        let index_path = f.repository().join("index.json");
        let mut index_json: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
        let file_name = format!("{id}.vtracker");
        std::fs::write(f.repository().join(&file_name), package).unwrap();
        let sha256 = crate::trackers::install::sha256(package);
        index_json["plugins"].as_array_mut().unwrap().push(json!({ "id": id, "name": "Talk", "kind": "comments", "versions": [{ "version": "1.0.0", "minAppVersion": "0.1.0", "url": file_name, "sha256": sha256 }] }));
        std::fs::write(index_path, index_json.to_string()).unwrap();
    }
    fn texts_of(content: &SectionContent) -> (Vec<&str>, Option<&str>, Vec<&str>) {
        let Component::Comments(CommentSet { items, note, buttons, .. }) = &content.component else { panic!("{content:?}") };
        (items.iter().map(|c| c.text.as_str()).collect(), note.as_deref(), buttons.iter().map(|b| b.title.as_str()).collect())
    }

    #[test]
    fn a_required_provider_is_installed_and_shows_on_every_tracker() {
        let f = fixture();
        let core = f.open();
        let tracker_id = || "test".to_owned();
        block_on(async {
            assert_eq!(core.fetch_available_trackers().unwrap().len(), 1, "a provider is no tracker");
            core.install_tracker(tracker_id(), None).await.unwrap();
            let provider = || core.comments_providers().unwrap().remove(0);
            assert_eq!((provider().name.as_str(), provider().shows_on_series, provider().shows_on_chapters), ("Talk", Some(true), Some(true)));
            assert_eq!(core.trackers().unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>(), ["test", BUILT_IN]);

            let page = core.fetch_series(tracker_id(), "a".into()).await.unwrap().page;
            assert_eq!(page.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().last(), Some(&"comments"));
            let section = page.sections.last().unwrap().id.clone();
            let series = PageRef { id: "series".into(), title: None, params: HashMap::new() };
            let first_page = core.fetch_section(tracker_id(), series.clone(), section.clone(), HashMap::new(), None).await.unwrap();
            assert_eq!(texts_of(&first_page), (vec!["one/ null"], None, vec!["Write a Comment", "Wrong Series?"]));
            assert!(core.cached_section(tracker_id(), series.clone(), section.clone(), HashMap::new()).is_some());
            let second_page = core.fetch_section(tracker_id(), series, section, HashMap::new(), first_page.cursor).await.unwrap();
            assert_eq!((texts_of(&second_page).0, second_page.cursor.as_deref()), (vec!["one/ 2"], None));

            let comments_on = |series: &str, number: &str| {
                let chapter = Chapter { language: "en".into(), ..group_uploads(serde_json::from_value(json!({ "uploads": [{ "id": "u", "number": number }] })).unwrap()).remove(0) };
                chapter_comments_page("talk".into(), series.into(), &chapter)
            };
            let chapter = comments_on("a", "7");
            assert_eq!(chapter.title.as_deref(), Some("Comments on Chapter 7"));
            assert_eq!(core.fetch_page(tracker_id(), chapter.clone()).await.unwrap().sections[0].id, PAGE);
            let fetch = async |tracker: &str, page: PageRef| core.fetch_section(tracker.to_owned(), page, PAGE.into(), HashMap::new(), None).await.unwrap();
            assert_eq!(texts_of(&fetch("test", chapter).await).0, ["one/7 null"]);
            assert_eq!(texts_of(&fetch("test", comments_on("a", "404")).await).1, Some("Talk doesn't have this chapter."));
            assert_eq!(texts_of(&fetch(BUILT_IN, comments_on("@test/a", "8")).await).0, ["one/8 null"], "also from the built-in tracker");
            assert_eq!(texts_of(&fetch("elsewhere", comments_on("own", "8")).await), (vec!["own/8 null"], None, vec!["Write a Comment"]), "the provider uses the ids of this tracker");

            assert_eq!(texts_of(&fetch("test", comments_on("c", "1")).await).2, ["Look for It…"]);
            assert_eq!(texts_of(&fetch("test", comments_on("b", "1")).await).2, ["Choose Series…"]);
            let matches = core.match_comment_series("talk".into(), tracker_id(), "b".into()).await.unwrap();
            assert!(!matches.is_certain && matches.candidates.len() == 2);
            core.set_comment_series("talk".into(), tracker_id(), "b".into(), Some(matches.candidates[1].clone())).unwrap();
            assert_eq!(texts_of(&fetch("test", comments_on("b", "1")).await).0, ["t2/1 null"]);

            let tab_count = async || core.fetch_series(tracker_id(), "a".into()).await.unwrap().page.tabs.len();
            let count_with_comments = tab_count().await;
            core.set_comments_enabled("talk".into(), CommentTarget::Series, false).unwrap();
            assert_eq!((provider().shows_on_series, provider().shows_on_chapters, tab_count().await), (Some(false), Some(true), count_with_comments - 1));
            core.remove_comments_provider("talk".into()).await.unwrap();
            assert_eq!(core.fetch_available_comments_providers().unwrap().iter().filter(|p| !p.is_installed).count(), 1);
            core.install_comments_provider("talk".into(), None).await.unwrap();
            assert_eq!(provider().shows_on_series, Some(true));

            // The provider is installed without the tracker that requires it.
            core.remove_tracker("test".into()).await.unwrap();
            let file = core.create_backup().unwrap();
            core.remove_comments_provider("talk".into()).await.unwrap();
            assert_eq!(core.restore_backup(file, None).await.unwrap(), Vec::<String>::new());
            assert_eq!(provider().shows_on_series, Some(true), "a backup restores the provider");
        });
    }

    #[test]
    fn the_user_chooses_between_several_providers() {
        let f = fixture();
        let other = package_with("1.0.0", PROVIDER, json!({ "id": "other", "name": "Other", "kind": "comments", "commentsOn": ["series"], "seriesOf": ["test"], "sortsComments": true }));
        add(&f, "other", &other);
        let core = f.open();
        block_on(async {
            core.install_tracker("test".into(), None).await.unwrap();
            assert!(core.fetch_series("test".into(), "a".into()).await.unwrap().page.sections.last().unwrap().selectors.is_empty());
            let other = core.install_comments_provider("other".into(), None).await.unwrap();
            assert_eq!((other.shows_on_series, other.shows_on_chapters), (Some(true), None));
            let section = core.fetch_series("test".into(), "a".into()).await.unwrap().page.sections.pop().unwrap();
            let options: Vec<_> = section.selectors[0].options.iter().map(|o| o.id.clone()).collect();
            assert_eq!(options, ["other", "talk"], "the provider of the tracker's site comes first");
            assert_eq!(section.selectors[1].options.len(), 2);
            let page = PageRef { id: "series".into(), title: None, params: HashMap::new() };
            let newest = core.fetch_section("test".into(), page, section.id.clone(), HashMap::from([(SORT.into(), NEWEST.into())]), None).await.unwrap();
            assert_eq!(texts_of(&newest).0, ["new a null"]);
            for id in options {
                let page = PageRef { id: "series".into(), title: None, params: HashMap::new() };
                let content = core.fetch_section("test".into(), page, section.id.clone(), HashMap::from([(SELECTOR.into(), id.clone())]), None).await.unwrap();
                let Component::Comments(set) = content.component else { panic!() };
                assert_eq!(set.provider, Some(id));
            }
        });
    }

    #[test]
    fn an_update_installs_only_newly_required_providers() {
        let f = fixture();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", TRACKER, json!({})));
        let core = f.open();
        block_on(core.install_tracker("test".into(), None)).unwrap();
        assert!(core.comments_providers().unwrap().is_empty());
        drop(core);
        let publish_and_open = |version: &str| {
            publish(&f.repository(), version, &package_with(version, TRACKER, json!({ "requires": ["talk"] })));
            add(&f, "talk", &package_with("1.0.0", PROVIDER, json!({ "id": "talk", "name": "Talk", "kind": "comments" })));
            f.open()
        };
        let core = publish_and_open("1.1.0");
        assert_eq!(core.comments_providers().unwrap().len(), 1);
        block_on(core.remove_comments_provider("talk".into())).unwrap();
        drop(core);
        assert!(publish_and_open("1.2.0").comments_providers().unwrap().is_empty(), "the user removed it");
    }
}
