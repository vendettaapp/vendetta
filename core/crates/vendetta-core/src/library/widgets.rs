//! The contents of home screen widgets and app shortcuts. Other people can see them, so they follow the privacy rules.

use crate::deep_links::{reading_url, series_url};
use crate::library::privacy::{Disclosure, PrivacyRules, Surface};
use crate::model::LibraryRailKind;
use crate::t;
use crate::{Result, SeriesItem, Vendetta};

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum WidgetKind {
    /// The series that were read last.
    Reading,
    /// Series with unread chapters.
    NewChapters,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WidgetContent {
    pub title: String,
    pub series: Vec<WidgetSeries>,
    /// Shown if there are no series.
    pub empty_text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WidgetSeries {
    pub title: String,
    /// A text such as the chapter.
    pub subtitle: String,
    /// `None` if the user wants it blurred, which widgets can't do.
    pub cover: Option<String>,
    /// The URL that a tap opens, see `door`.
    pub link: String,
}

/// A shortcut in the menu of the app's icon.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AppShortcut {
    pub title: String,
    /// A text such as the chapter.
    pub subtitle: Option<String>,
    pub kind: AppShortcutKind,
    /// The URL that a tap opens, see `door`.
    pub link: String,
}
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum AppShortcutKind {
    Reading,
    Library,
    Search,
}

/// The number of series that fit on the widest screen.
const MAX_WIDGET_SERIES: usize = 8;

#[uniffi::export]
impl Vendetta {
    pub fn widget(&self, tracker: String, kind: WidgetKind) -> Result<WidgetContent> {
        let rules = self.privacy_rules()?;
        let title = match kind {
            WidgetKind::Reading => t::lists::CONTINUE_READING,
            WidgetKind::NewChapters => t::settings::NEW_CHAPTERS,
        };
        if rules.is_app_locked() {
            // Without this, the library would be visible without unlocking the app.
            return Ok(WidgetContent { title: title.into(), series: vec![], empty_text: t::widgets::LOCKED.into() });
        }
        let (items, empty_text): (Vec<(SeriesItem, String)>, _) = match kind {
            WidgetKind::Reading => (self.series_to_continue(&tracker, &rules)?, t::history::NOTHING_READ_YET),
            WidgetKind::NewChapters => {
                let rail = self.library_rail(tracker.clone(), LibraryRailKind::NewChapters)?;
                (rail.into_iter().map(|i| { let subtitle = i.subtitle.clone().unwrap_or_default(); (i, subtitle) }).collect(), t::widgets::NO_NEW_CHAPTERS)
            }
        };
        let series = items.into_iter().filter_map(|(item, subtitle)| match self.disclosure(&rules, Surface::Widget, &tracker, &item) {
            Disclosure::Named { cover } => Some((item, subtitle, cover)),
            Disclosure::Hidden | Disclosure::Unnamed => None,
        }).take(MAX_WIDGET_SERIES).map(|(item, subtitle, cover)| WidgetSeries {
            subtitle,
            cover,
            link: match kind {
                WidgetKind::Reading => reading_url(&tracker, &item.id),
                WidgetKind::NewChapters => series_url(&tracker, &item.id),
            },
            title: item.title,
        }).collect();
        Ok(WidgetContent { title: title.into(), series, empty_text: empty_text.into() })
    }

    /// Up to two recent series, then the library and the search. iPhones show at most four shortcuts.
    pub fn app_shortcuts(&self, tracker: String) -> Result<Vec<AppShortcut>> {
        let shortcut = |title: &str, subtitle, kind, url: &str| AppShortcut { title: title.to_owned(), subtitle, kind, link: url.to_owned() };
        let unnamed_shortcut = |url: &str| shortcut(t::lists::CONTINUE_READING.get(), None, AppShortcutKind::Reading, url);
        let rules = self.privacy_rules()?;
        let mut shortcuts = if rules.is_app_locked() { vec![unnamed_shortcut("vendetta://resume")] } else {
            self.series_to_continue(&tracker, &rules)?.into_iter().enumerate().filter_map(|(index, (item, subtitle))| {
                let url = reading_url(&tracker, &item.id);
                match self.disclosure(&rules, Surface::AppShortcut, &tracker, &item) {
                    Disclosure::Hidden => None,
                    Disclosure::Unnamed => (index == 0).then(|| unnamed_shortcut(&url)),
                    Disclosure::Named { .. } => Some(shortcut(&item.title, Some(subtitle), AppShortcutKind::Reading, &url)),
                }
            }).take(2).collect()
        };
        shortcuts.push(shortcut(t::tab_bar::LIBRARY.get(), None, AppShortcutKind::Library, "vendetta://library"));
        shortcuts.push(shortcut(t::tab_bar::SEARCH.get(), None, AppShortcutKind::Search, "vendetta://search"));
        Ok(shortcuts)
    }
}

impl Vendetta {
    /// The recently read series that still have something to read, newest first, each with the name of its last chapter.
    fn series_to_continue(&self, tracker: &str, rules: &PrivacyRules) -> Result<Vec<(SeriesItem, String)>> {
        let library = self.library(tracker.to_owned())?;
        let history = self.history_with_locked(tracker, "", true, 0, 4 * MAX_WIDGET_SERIES as u32)?;
        Ok(history.into_iter().filter_map(|e| {
            let entry = library.iter().find(|l| l.item.id == e.item.id);
            let is_done = e.progress.is_finished && entry.is_some_and(|l| l.unread_count == Some(0));
            // Hidden series are removed here, because the first series gets a shortcut even without its title. An entry can have several series ids.
            let is_excluded = self.disclosure(rules, Surface::AppShortcut, tracker, &e.item) == Disclosure::Hidden
                || entry.is_some_and(|l| self.is_restricted(&rules.restricted, tracker, l));
            // The library has the current title and cover.
            (!is_done && !is_excluded).then(|| (entry.map_or(e.item, |l| l.item.clone()), e.progress.name))
        }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{AppOptions, CategoryRule};
    use serde_json::json;

    #[test]
    fn widgets_list_readable_series() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let t = || "test".to_owned();
        core.store.save_tracker("test", "1.0.0", "", "", "").unwrap();
        let item = |id: &str| -> SeriesItem { serde_json::from_value(json!({ "id": id, "title": id, "chapter": "2", "cover": "https://site.example/c", "mature": id == "c" })).unwrap() };
        let empty = core.widget(t(), WidgetKind::Reading).unwrap();
        assert_eq!((empty.title.as_str(), empty.empty_text.as_str(), empty.series.len()), ("Continue Reading", "Nothing Read Yet", 0));
        for (id, chapter) in [("a", "1"), ("b", "2"), ("c", "1")] {
            core.set_tracking(t(), item(id), serde_json::from_value(json!({ "status": "reading", "chapter": chapter })).unwrap()).unwrap();
            let reading = serde_json::from_value(json!({ "chapter": chapter, "name": format!("Ch. {chapter}"), "page": 9, "offset": 0.0, "pages": 10, "finished": true, "read_at": 0 })).unwrap();
            core.record_reading(t(), item(id), reading, 5).unwrap();
        }
        let shown = |kind| {
            let mut series: Vec<_> = core.widget(t(), kind).unwrap().series.into_iter().map(|s| (s.title, s.subtitle)).collect();
            series.sort();
            series
        };
        let line = |id: &str, line: &str| (id.to_owned(), line.to_owned());
        assert_eq!(shown(WidgetKind::Reading), [line("a", "Ch. 1"), line("c", "Ch. 1")], "b has nothing left to read");
        assert_eq!(shown(WidgetKind::NewChapters), [line("a", "Ch. 2 · 1 new"), line("c", "Ch. 2 · 1 new")]);
        let change_options = |change: fn(&mut AppOptions)| {
            let mut options = core.app_options().unwrap();
            change(&mut options);
            core.set_app_options(options).unwrap();
        };
        change_options(|o| o.blurs_mature = true);
        let series = core.widget(t(), WidgetKind::NewChapters).unwrap().series;
        assert_eq!(series.iter().find(|s| s.title == "c").unwrap().cover, None);
        assert!(matches!(core.resolve_link(series[0].link.clone(), None).unwrap(), crate::DeepLink::Series { .. }));
        core.add_category(t(), "Own".into()).unwrap();
        core.set_category_membership(t(), "Own".into(), vec!["c".into()], true).unwrap();
        core.set_category_rule(t(), "Own".into(), CategoryRule::Hidden).unwrap();
        assert_eq!((shown(WidgetKind::Reading).len(), shown(WidgetKind::NewChapters).len()), (1, 1));
        // A private series stays in the history, but isn't shown in widgets.
        core.set_series_options(t(), "a".into(), crate::SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        assert_eq!((shown(WidgetKind::Reading).len(), shown(WidgetKind::NewChapters).len()), (0, 0));
        assert_eq!(core.app_shortcuts(t()).unwrap().len(), 2, "only the library and the search");
        core.set_series_options(t(), "a".into(), Default::default()).unwrap();
        change_options(|o| o.uses_app_lock = true);
        let locked = core.widget(t(), WidgetKind::Reading).unwrap();
        assert_eq!((locked.series.len(), locked.empty_text.as_str()), (0, "Vendetta is locked"));
    }

    #[test]
    fn app_shortcuts_name_recent_series() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let shortcuts = || core.app_shortcuts("test".into()).unwrap().into_iter().map(|e| e.title).collect::<Vec<_>>();
        let read = |id: &str, mature: bool, read_at: i64| {
            let reading = serde_json::from_value(json!({ "chapter": "1", "name": "Ch. 1", "page": 1, "offset": 0.0, "pages": 10, "finished": false, "read_at": read_at })).unwrap();
            core.store.record_reading("test", &serde_json::from_value(json!({ "id": id, "title": id, "mature": mature })).unwrap(), &reading, 5).unwrap();
        };
        assert_eq!(shortcuts(), ["Library", "Search"]);
        read("a", false, 100);
        read("b", false, 200);
        read("c", true, 300);
        assert_eq!(shortcuts(), ["Continue Reading", "b", "Library", "Search"], "c is mature");
        read("d", false, 400);
        assert_eq!(shortcuts(), ["d", "b", "Library", "Search"]);
        core.set_app_options(AppOptions { uses_app_lock: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(shortcuts(), ["Continue Reading", "Library", "Search"]);
    }
}
