//! Which sources don't work, so that nobody has to find out one series at a time.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::sources::catalogue::{FilterChange, Listing, RawFilter, SourceDetails};
use crate::store::{Store, now};
use crate::t;
use super::*;

const PROBLEMS: &str = "source-problems";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Problem {
    reason: String,
    since: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceProblem {
    pub place: SourcePlace,
    /// The source's id.
    pub source: String,
    pub name: String,
    pub reason: String,
    /// Seconds since 1970. Nothing for one that isn't installed anymore.
    pub since: Option<i64>,
    pub is_missing: bool,
    /// How many series are linked to it.
    pub series: u32,
}

fn key(place: SourcePlace, source: &str) -> String {
    format!("{} {source}", place.name())
}

impl Store {
    fn problems(&self) -> Result<BTreeMap<String, Problem>> {
        Ok(self.setting(PROBLEMS)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    /// Without a reason, it works again.
    fn note_problem(&self, place: SourcePlace, source: &str, reason: Option<String>) -> Result<()> {
        let (mut all, key) = (self.problems()?, key(place, source));
        let known = all.get(&key);
        match reason {
            None if known.is_none() => return Ok(()),
            None => drop(all.remove(&key)),
            Some(reason) if known.is_some_and(|k| k.reason == reason) => return Ok(()),
            Some(reason) => {
                let since = known.map_or_else(now, |k| k.since);
                all.insert(key, Problem { reason, since });
            }
        }
        self.set_setting(PROBLEMS, Some(&serde_json::to_string(&all).map_err(CoreError::internal)?))
    }
}

/// Whether it says something about the source, and not about the connection or the reader.
fn is_its_own(place: SourcePlace, e: &CoreError) -> bool {
    match e {
        _ if place == SourcePlace::Files => false,
        // A server that can't be reached fails for all of its sources.
        CoreError::Network { offline, .. } => !offline && place == SourcePlace::Device,
        CoreError::Http { .. } | CoreError::Challenge { .. } | CoreError::Plugin { .. } | CoreError::Internal { .. } => true,
        _ => false,
    }
}

/// Passes everything on, and remembers how it went.
pub(crate) struct Watched {
    pub provider: Arc<dyn SourceProvider>,
    pub place: SourcePlace,
    pub store: Arc<Store>,
}
impl Watched {
    fn note<T>(&self, source: &str, result: Result<T>) -> Result<T> {
        let noted = match &result {
            Ok(_) => self.store.note_problem(self.place, source, None),
            Err(e) if is_its_own(self.place, e) => self.store.note_problem(self.place, source, Some(e.to_string())),
            Err(_) => Ok(()),
        };
        result.and_then(|r| noted.map(|()| r))
    }
}

#[async_trait::async_trait]
impl SourceProvider for Watched {
    async fn check(&self) -> Result<()> {
        self.provider.check().await
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        self.provider.sources().await
    }
    async fn extensions(&self, refresh: bool) -> Result<Vec<Extension>> {
        self.provider.extensions(refresh).await
    }
    async fn change_extension(&self, id: &str, change: ExtensionChange) -> Result<()> {
        self.provider.change_extension(id, change).await
    }
    async fn repositories(&self) -> Result<Vec<ExtensionRepository>> {
        self.provider.repositories().await
    }
    async fn add_repository(&self, url: &str) -> Result<()> {
        self.provider.add_repository(url).await
    }
    async fn remove_repository(&self, url: &str) -> Result<()> {
        self.provider.remove_repository(url).await
    }
    async fn settings(&self, source: &str) -> Result<Vec<SourceSetting>> {
        self.provider.settings(source).await
    }
    async fn change_setting(&self, source: &str, position: u32, value: SettingValue) -> Result<Vec<SourceSetting>> {
        self.provider.change_setting(source, position, value).await
    }
    async fn find(&self, source: &str, query: &str, filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        self.note(source, self.provider.find(source, query, filters, page).await)
    }
    async fn list(&self, source: &str, listing: Listing, page: u32) -> Result<SourceResults> {
        self.note(source, self.provider.list(source, listing, page).await)
    }
    async fn filters(&self, source: &str) -> Result<Vec<RawFilter>> {
        self.provider.filters(source).await
    }
    async fn details(&self, link: &SourceLink) -> Result<SourceDetails> {
        // One series that is gone says nothing about the others.
        self.provider.details(link).await
    }
    async fn chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        self.note(&link.source, self.provider.chapters(link).await)
    }
    async fn pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        self.note(source, self.provider.pages(source, chapter).await)
    }
    async fn site(&self, link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        self.provider.site(link, chapter).await
    }
}

#[uniffi::export]
impl Vendetta {
    /// Sources that failed the last time they were asked, and those that series are linked to but that aren't there anymore.
    /// The ones that most series need come first.
    pub async fn source_problems(&self, place: SourcePlace) -> Result<Vec<SourceProblem>> {
        let sources = self.reading_sources(place).await?;
        let mut linked: HashMap<String, (String, u32)> = HashMap::new();
        for tracker in self.all_trackers()? {
            for (_, link) in self.store.all_links(&tracker)?.into_iter().filter(|(_, l)| l.place == place) {
                let one = linked.entry(link.source).or_default();
                *one = (if one.0.is_empty() { link.source_name } else { std::mem::take(&mut one.0) }, one.1 + 1);
            }
        }
        let noted = self.store.problems()?;
        let hidden = self.app_options()?.hidden_sources;
        let mut found: Vec<_> = sources.iter().filter(|s| !hidden.contains(&s.id)).filter_map(|s| {
            let problem = noted.get(&key(place, &s.id))?;
            Some(SourceProblem {
                place, source: s.id.clone(), name: s.name.clone(), reason: problem.reason.clone(), since: Some(problem.since), is_missing: false,
                series: linked.get(&s.id).map_or(0, |l| l.1),
            })
        }).collect();
        found.extend(linked.into_iter().filter(|(id, _)| !sources.iter().any(|s| s.id == *id)).map(|(source, (name, series))| SourceProblem {
            place, name: if name.is_empty() { source.clone() } else { name }, source, reason: t::everything::THIS_SOURCE_ISNT_INSTALLED_ANYMORE.get().to_owned(), since: None, is_missing: true, series,
        }));
        found.sort_by(|a, b| b.series.cmp(&a.series).then_with(|| a.name.cmp(&b.name)));
        Ok(found)
    }
    /// Asks the source for something small. Whatever comes of it is noted.
    pub async fn check_source(&self, place: SourcePlace, source: String) -> Result<()> {
        self.provider(place)?.search(&source, "", 1).await.map(drop)
    }
    /// Until it fails again.
    pub fn forget_source_problem(&self, place: SourcePlace, source: String) -> Result<()> {
        self.store.note_problem(place, &source, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn problems_stay_until_it_works_again() {
        let core = Fixture::new().open();
        let note = |reason: Option<&str>| core.store.note_problem(SourcePlace::Device, "1", reason.map(str::to_owned)).unwrap();
        note(Some("down"));
        note(Some("down"));
        core.store.note_problem(SourcePlace::Server, "1", Some("other".into())).unwrap();
        assert_eq!(core.store.problems().unwrap().keys().collect::<Vec<_>>(), ["device 1", "server 1"]);
        note(None);
        assert_eq!(core.store.problems().unwrap().keys().collect::<Vec<_>>(), ["server 1"]);
        let offline = |offline| CoreError::Network { reason: String::new(), offline };
        assert_eq!([is_its_own(SourcePlace::Device, &offline(true)), is_its_own(SourcePlace::Device, &offline(false)), is_its_own(SourcePlace::Server, &offline(false))], [false, true, false]);
        assert!(!is_its_own(SourcePlace::Device, &CoreError::Cancelled));
    }
}
