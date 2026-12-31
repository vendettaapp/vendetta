//! What a category decides about the new chapters of its series: whether sources are checked for them, whether notifications come, and how
//! many are downloaded automatically.
//!
//! The setting of a series has precedence over those of its categories, and these over the settings for all series. If a series is in several
//! categories, Off wins, and otherwise the highest number of chapters. Categories without a choice don't count. The general switch for
//! notifications still turns all of them off, and only series that the user is reading are downloaded and cause notifications. A series
//! without a category follows the settings for all series.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_id};
use crate::error::{CoreError, Result};
use crate::series::options::{NotificationRule, SeriesOptions};
use crate::settings::form::{FormSection, FormValue, picker, section, stored_name, switch};
use crate::store::begin_action;
use crate::t;
use crate::{AutoDownload, Vendetta};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryOptions {
    /// Sources aren't checked for new chapters, and nothing is downloaded or reported either.
    #[serde(skip_serializing_if = "is_default")]
    pub skips_checks: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub is_muted: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub auto_download: AutoDownload,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// The options that the categories of a series result in, by tracker and id.
pub(crate) type OptionsBySeries = HashMap<(String, String), CategoryOptions>;

impl CategoryOptions {
    /// The options of a series that is in two categories.
    fn combined_with(self, other: Self) -> Self {
        let auto_download = match (self.auto_download, other.auto_download) {
            (AutoDownload::Off, _) | (_, AutoDownload::Off) => AutoDownload::Off,
            (first, second) if first.chapter_limit() >= second.chapter_limit() => first,
            (_, second) => second,
        };
        Self { skips_checks: self.skips_checks || other.skips_checks, is_muted: self.is_muted || other.is_muted, auto_download }
    }
    /// Without the settings that have no effect while the sources aren't checked, because the form hides them then. They are still stored, and
    /// come back with the checks.
    pub(crate) fn effective(self) -> Self {
        if self.skips_checks { Self { skips_checks: true, ..Self::default() } } else { self }
    }
    /// What applies to a series without a setting of its own. `general` is the setting for all series.
    pub(crate) fn resolve_auto_download(self, general: AutoDownload) -> AutoDownload {
        match self.auto_download {
            _ if self.skips_checks => AutoDownload::Off,
            AutoDownload::Default => general,
            choice => choice,
        }
    }
    pub(crate) fn blocks_chapter_notifications(self) -> bool {
        self.is_muted || self.skips_checks
    }
}

#[uniffi::export]
impl Vendetta {
    /// The settings of a category for new chapters.
    pub fn category_form(&self, tracker: String, name: String) -> Result<Vec<FormSection>> {
        let (options, notifies) = (self.store.category_options(&tracker, &name)?, self.app_options()?.notifies_new_chapters);
        let is_checked = !options.skips_checks;
        let footer = if is_checked { t::categories::NEW_CHAPTERS_TEXT } else { t::categories::NOT_CHECKED_TEXT };
        let downloads = AutoDownload::ALL.iter().map(|o| (stored_name(o), o.label()));
        Ok(vec![section(t::settings::NEW_CHAPTERS.get(), footer.get(), vec![
            switch("checksChapters", t::categories::CHECK_FOR_NEW.get(), is_checked),
            switch("notifies", t::series::NOTIFICATIONS.get(), !options.is_muted).filter(|_| is_checked && notifies),
            picker("autoDownload", t::chapters::ALWAYS_KEEP_READY.get(), stored_name(&options.auto_download), downloads).filter(|_| is_checked),
        ])])
    }
    /// Changes a setting of `category_form`. Call `queue_auto_downloads` afterwards.
    pub fn change_category(&self, tracker: String, name: String, id: String, value: FormValue) -> Result<()> {
        let mut options = self.store.category_options(&tracker, &name)?;
        match (id.as_str(), value) {
            ("checksChapters", FormValue::Toggle { is_on }) => options.skips_checks = !is_on,
            ("notifies", FormValue::Toggle { is_on }) => options.is_muted = !is_on,
            ("autoDownload", value) => options.auto_download = serde_json::from_value(value.into_json()).map_err(CoreError::internal)?,
            _ => return Err(CoreError::internal(format!("A category has no setting {id}"))),
        }
        let _action = begin_action()?;
        self.store.set_category_options(&tracker, &name, options)
    }
}

impl Vendetta {
    /// The combined options of all series in categories that have any. Linked series are included.
    pub(crate) fn category_options_by_series(&self) -> Result<OptionsBySeries> {
        let mut by_series = OptionsBySeries::new();
        for (tracker, options, series) in self.store.categories_with_options()? {
            let options = options.effective();
            for id in series {
                let combined = by_series.entry(self.resolve_series(tracker.clone(), id)).or_default();
                *combined = combined.combined_with(options);
            }
        }
        if by_series.is_empty() {
            return Ok(by_series);
        }
        // The same series on another tracker can be in other categories.
        let numbers = self.store.series_numbers()?;
        let mut by_number: HashMap<i64, CategoryOptions> = HashMap::new();
        for (series, options) in &by_series {
            if let Some(number) = numbers.get(series) {
                let combined = by_number.entry(*number).or_default();
                *combined = combined.combined_with(*options);
            }
        }
        by_series.extend(numbers.into_iter().filter_map(|(series, number)| Some((series, *by_number.get(&number)?))));
        Ok(by_series)
    }
    /// The series whose sources aren't checked for new chapters. Series that are to be downloaded or reported by their own setting are
    /// checked nevertheless.
    pub(crate) fn unchecked_series(&self, tracker: &str) -> Result<HashSet<String>> {
        let mut unchecked: HashSet<String> = self.category_options_by_series()?.into_iter()
            .filter(|((owner, _), options)| owner == tracker && options.skips_checks).map(|((_, series), _)| series).collect();
        if !unchecked.is_empty() {
            let notifies = self.app_options()?.notifies_new_chapters;
            let is_reported = |o: &SeriesOptions| matches!(o.notification_rule(), NotificationRule::Each | NotificationRule::After { .. });
            let needs_check = |o: &SeriesOptions| o.auto_download.chapter_limit().is_some() || notifies && is_reported(o);
            let own_options = self.store.all_series_options(tracker)?;
            unchecked.retain(|series| !own_options.get(series).is_some_and(needs_check));
        }
        Ok(unchecked)
    }
    /// The ids of the series without any notifications.
    pub(crate) fn muted_series(&self, tracker: &str) -> Result<HashSet<String>> {
        self.series_muted_if(tracker, |category| category.is_muted)
    }
    /// The ids of the series without notifications for new chapters. Those that aren't checked can still have a sequel.
    pub(crate) fn series_without_chapter_notifications(&self, tracker: &str) -> Result<HashSet<String>> {
        self.series_muted_if(tracker, CategoryOptions::blocks_chapter_notifications)
    }
    fn series_muted_if(&self, tracker: &str, is_muted: impl Fn(CategoryOptions) -> bool) -> Result<HashSet<String>> {
        let mut muted: HashSet<String> = self.category_options_by_series()?.into_iter()
            .filter(|((owner, _), options)| owner == tracker && is_muted(*options)).map(|((_, series), _)| series).collect();
        for (series, options) in self.store.all_series_options(tracker)? {
            match options.notification_rule() {
                NotificationRule::Default => {}
                NotificationRule::Never => {
                    muted.insert(series);
                }
                NotificationRule::Each | NotificationRule::After { .. } => {
                    muted.remove(&series);
                }
            }
        }
        Ok(muted)
    }
    /// Collects series of a tracker, or of all trackers with their ids in the merged library.
    pub(crate) fn collect_listed_ids(&self, tracker: &str, find: impl Fn(&str) -> Result<HashSet<String>>) -> Result<HashSet<String>> {
        if tracker != BUILT_IN {
            return find(tracker);
        }
        let mut ids = HashSet::new();
        for owner in self.library_tracker_ids()? {
            ids.extend(find(&owner)?.iter().map(|id| listed_id(&owner, id)));
        }
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SeriesItem;
    use crate::store::Store;
    use crate::tests::Fixture;
    use crate::{Tracking, TrackingStatus};

    fn t() -> String {
        "one".into()
    }
    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: id.into(), chapter: Some("9".into()), ..Default::default() }
    }
    fn add_series(store: &Store, tracker: &str, id: &str) {
        store.save_edit(tracker, item(id), Some(Tracking { chapter: Some("1".into()), status: TrackingStatus::Reading, ..Default::default() })).unwrap();
    }
    fn add_category(core: &Vendetta, tracker: &str, name: &str, series: &[&str], options: CategoryOptions) {
        core.add_category(tracker.into(), name.into()).unwrap();
        core.set_category_membership(tracker.into(), name.into(), series.iter().map(|s| (*s).to_owned()).collect(), true).unwrap();
        core.store.set_category_options(tracker, name, options).unwrap();
    }
    const UNCHECKED: CategoryOptions = CategoryOptions { skips_checks: true, is_muted: false, auto_download: AutoDownload::Default };
    const MUTED: CategoryOptions = CategoryOptions { skips_checks: false, is_muted: true, auto_download: AutoDownload::Default };
    fn downloads(auto_download: AutoDownload) -> CategoryOptions {
        CategoryOptions { auto_download, ..Default::default() }
    }

    #[test]
    fn off_wins_in_several_categories_and_otherwise_the_highest_number() {
        let combined = |a: AutoDownload, b: AutoDownload| {
            let (one, other) = (downloads(a).combined_with(downloads(b)), downloads(b).combined_with(downloads(a)));
            assert_eq!(one, other, "the order of the categories doesn't matter");
            one.auto_download
        };
        assert_eq!(combined(AutoDownload::Next3, AutoDownload::Next10), AutoDownload::Next10);
        assert_eq!(combined(AutoDownload::All, AutoDownload::Next10), AutoDownload::All);
        assert_eq!(combined(AutoDownload::Off, AutoDownload::All), AutoDownload::Off);
        assert_eq!(combined(AutoDownload::Default, AutoDownload::Next3), AutoDownload::Next3);
        assert_eq!(combined(AutoDownload::Default, AutoDownload::Off), AutoDownload::Off);
        assert_eq!(UNCHECKED.combined_with(MUTED), CategoryOptions { skips_checks: true, is_muted: true, ..Default::default() });
        assert_eq!(UNCHECKED.combined_with(downloads(AutoDownload::All)).resolve_auto_download(AutoDownload::Next3), AutoDownload::Off);
    }

    #[test]
    fn categories_apply_to_the_same_series_on_other_trackers() {
        let core = Fixture::new().open();
        for id in ["a", "b", "c"] {
            add_series(&core.store, "one", id);
        }
        add_series(&core.store, "two", "x");
        core.store.link_series(("one", &item("a")), ("two", &item("x"))).unwrap();
        assert!(core.category_options_by_series().unwrap().is_empty());
        add_category(&core, "one", "Quiet", &["a", "b"], MUTED);
        // This is how a category of All Sources names a series of a tracker.
        add_category(&core, BUILT_IN, "Finished", &["@two/x"], UNCHECKED);
        add_category(&core, "one", "Plain", &["c"], CategoryOptions::default());

        let (all, both) = (core.category_options_by_series().unwrap(), UNCHECKED.combined_with(MUTED));
        let options = |tracker: &str, id: &str| all.get(&(tracker.to_owned(), id.to_owned())).copied();
        assert_eq!([options("one", "a"), options("two", "x"), options("one", "b"), options("one", "c")], [Some(both), Some(both), Some(MUTED), None]);
    }

    #[test]
    fn settings_of_a_series_have_precedence_over_its_categories() {
        let core = Fixture::new().open();
        let ids = ["counts", "each", "loads", "none", "never"];
        ids.iter().for_each(|id| add_series(&core.store, "one", id));
        add_category(&core, "one", "Off", &ids, UNCHECKED);
        add_category(&core, "one", "Quiet", &ids, MUTED);
        let set = |id: &str, options| core.set_series_options(t(), id.into(), options).unwrap();
        let rule = |rule| SeriesOptions::default().with_notification_rule(rule);
        set("each", rule(NotificationRule::Each));
        set("counts", rule(NotificationRule::After { count: 3 }));
        set("never", rule(NotificationRule::Never));
        set("loads", SeriesOptions { auto_download: AutoDownload::Next3, ..Default::default() });
        let sorted = |ids: HashSet<String>| { let mut ids: Vec<_> = ids.into_iter().collect(); ids.sort(); ids };
        assert_eq!(sorted(core.muted_series("one").unwrap()), ["loads", "never", "none"]);
        assert_eq!(sorted(core.unchecked_series("one").unwrap()), ["counts", "each", "never", "none"], "without notifications, only the downloads need a check");
        core.set_app_options(crate::AppOptions { notifies_new_chapters: true, ..Default::default() }).unwrap();
        assert_eq!(sorted(core.unchecked_series("one").unwrap()), ["never", "none"]);
        assert!(core.muted_series("two").unwrap().is_empty() && core.unchecked_series("two").unwrap().is_empty());

        // Series that aren't checked can still have a sequel.
        core.remove_category(t(), "Quiet".into()).unwrap();
        assert_eq!(sorted(core.muted_series("one").unwrap()), ["never"]);
        assert_eq!(sorted(core.series_without_chapter_notifications("one").unwrap()), ["loads", "never", "none"]);
        let silent = core.silent_series(t()).unwrap().into_iter().map(|s| (s.reason, s.items.len())).collect::<Vec<_>>();
        assert_eq!(silent, [(t::activity::MUTED.get().to_owned(), 1), (t::activity::OFF_FOR_CATEGORY.get().to_owned(), 2)]);
    }

    #[test]
    fn hidden_settings_of_a_category_have_no_effect() {
        let core = Fixture::new().open();
        add_series(&core.store, "one", "a");
        add_category(&core, "one", "Best", &["a"], CategoryOptions { is_muted: true, auto_download: AutoDownload::Next3, ..Default::default() });
        let muted = || core.muted_series("one").unwrap().len();
        assert_eq!((muted(), core.should_check_in_background().unwrap()), (1, true));
        let check = |is_on| core.change_category(t(), "Best".into(), "checksChapters".into(), FormValue::Toggle { is_on }).unwrap();
        check(false);
        assert_eq!((muted(), core.should_check_in_background().unwrap()), (0, false));
        assert_eq!(core.series_without_chapter_notifications("one").unwrap().len(), 1);
        check(true);
        assert_eq!((muted(), core.should_check_in_background().unwrap()), (1, true), "they are still stored");
        core.set_category_membership(t(), "Best".into(), vec!["a".into()], false).unwrap();
        assert!(!core.should_check_in_background().unwrap(), "a category without series needs no checks");
    }

    #[test]
    fn every_series_offers_its_current_notification_rule() {
        let core = Fixture::new().open();
        add_series(&core.store, "one", "a");
        let choices = || core.notification_choices(t(), "a".into()).unwrap();
        let set = |rule| core.set_series_options(t(), "a".into(), core.series_options(t(), "a".into()).unwrap().with_notification_rule(rule)).unwrap();
        assert_eq!((choices().len(), choices()[0].rule), (5, NotificationRule::Default), "nothing changes without categories");
        add_category(&core, "one", "Quiet", &["a"], MUTED);
        assert_eq!((choices().len(), choices()[0].rule, choices()[1].rule), (6, NotificationRule::Default, NotificationRule::Each));
        for _ in 0..2 {
            for choice in choices() {
                set(choice.rule);
                assert_eq!(core.series_options(t(), "a".into()).unwrap().notification_rule(), choice.rule);
                assert!(choices().iter().any(|c| c.rule == choice.rule));
            }
            set(NotificationRule::Each);
            // The rule stays when the category goes, and is still one of the choices.
            core.store.remove_category("one", "Quiet").unwrap();
            assert_eq!((choices().len(), choices()[0].rule), (5, NotificationRule::Each));
        }
    }

    #[test]
    fn category_form_hides_what_has_no_effect() {
        let core = Fixture::new().open();
        add_category(&core, "one", "Best", &[], CategoryOptions::default());
        let form = || core.category_form(t(), "Best".into()).unwrap().remove(0);
        let rows = || form().rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
        let change = |id: &str, value| core.change_category(t(), "Best".into(), id.into(), value).unwrap();
        assert_eq!(rows(), ["checksChapters", "autoDownload"], "notifications are off for the whole app");
        core.set_app_options(crate::AppOptions { notifies_new_chapters: true, ..Default::default() }).unwrap();
        assert_eq!(rows(), ["checksChapters", "notifies", "autoDownload"]);
        change("notifies", FormValue::Toggle { is_on: false });
        change("autoDownload", FormValue::Text { text: "next5".into() });
        assert_eq!(core.store.category_options("one", "Best").unwrap(), CategoryOptions { is_muted: true, auto_download: AutoDownload::Next5, ..Default::default() });
        let footer = form().footer;
        change("checksChapters", FormValue::Toggle { is_on: false });
        assert_eq!(rows(), ["checksChapters"]);
        assert_ne!(form().footer, footer);
        assert!(core.change_category(t(), "Best".into(), "other".into(), FormValue::Default).is_err());
    }

    #[test]
    fn options_follow_a_renamed_or_restored_category() {
        let core = Fixture::new().open();
        add_category(&core, "one", "Best", &["a"], CategoryOptions::default());
        core.change_category(t(), "Best".into(), "checksChapters".into(), FormValue::Toggle { is_on: false }).unwrap();
        let options = |name: &str| core.store.category_options("one", name).unwrap();
        core.rename_category(t(), "Best".into(), "Later".into()).unwrap();
        assert_eq!((options("Best"), options("Later")), (CategoryOptions::default(), UNCHECKED));
        let undo = core.remove_category(t(), "Later".into()).unwrap();
        assert!(core.category_options_by_series().unwrap().is_empty());
        core.undo(undo).unwrap();
        assert_eq!((options("Later"), core.category_options_by_series().unwrap().len()), (UNCHECKED, 1));
        // A new category with the name of a removed one starts with the defaults.
        core.remove_category(t(), "Later".into()).unwrap();
        core.add_category(t(), "Later".into()).unwrap();
        assert_eq!(options("Later"), CategoryOptions::default());
        // The default is always stored in the same way, so that it is found quickly.
        core.change_category(t(), "Later".into(), "checksChapters".into(), FormValue::Toggle { is_on: false }).unwrap();
        core.change_category(t(), "Later".into(), "checksChapters".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert!(core.store.categories_with_options().unwrap().is_empty());
    }
}
