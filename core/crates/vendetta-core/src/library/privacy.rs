//! Decides what may be shown about a series outside of the app, such as in notifications and widgets. Pages of the app that combine libraries use the
//! same rules, so that a locked series doesn't appear anywhere.

use std::collections::HashSet;

use crate::library::organization::RestrictedSeries;
use crate::settings::options::NotificationNames;
use crate::{AppOptions, Result, SeriesItem, Vendetta};

/// A place where series are shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Surface {
    Notification,
    Widget,
    /// A shortcut in the menu of the app's icon.
    AppShortcut,
    /// Any page in the app except the shelf of a locked category.
    App,
}

/// What may be shown of a series.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Disclosure {
    Hidden,
    /// The series is shown without its title and cover.
    Unnamed,
    /// The cover is `None` if the user wants it blurred, which only works in the app.
    Named { cover: Option<String> },
}

/// The settings and series that `disclosure` depends on, loaded once for a list.
pub(crate) struct PrivacyRules {
    options: AppOptions,
    pub restricted: RestrictedSeries,
    /// Series that are private on their tracker or in this app, by tracker and id.
    private: HashSet<(String, String)>,
}

impl PrivacyRules {
    pub fn is_app_locked(&self) -> bool {
        self.options.uses_app_lock
    }
}

impl Vendetta {
    pub(crate) fn privacy_rules(&self) -> Result<PrivacyRules> {
        Ok(PrivacyRules { options: self.app_options()?, restricted: self.restricted_series()?, private: self.private_series()? })
    }

    /// What `surface` may show of a series.
    pub(crate) fn disclosure(&self, rules: &PrivacyRules, surface: Surface, tracker: &str, item: &SeriesItem) -> Disclosure {
        let options = &rules.options;
        let cover = item.cover.clone().filter(|_| !(item.mature && options.blurs_mature));
        if self.is_locked(&rules.restricted, tracker, &item.id) || rules.is_app_locked() && surface != Surface::App {
            return if surface == Surface::Notification { Disclosure::Unnamed } else { Disclosure::Hidden };
        }
        let is_private = options.hides_mature_reading && item.mature
            || !rules.private.is_empty() && rules.private.contains(&self.resolve_series(tracker.to_owned(), item.id.clone()));
        // Hidden categories promise that their series are only shown in them.
        let is_hidden = self.is_hidden(&rules.restricted, tracker, &item.id);
        let hides_name = options.notification_names == NotificationNames::Never || options.notification_names == NotificationNames::NotMature && item.mature;
        match surface {
            // Reading a private series isn't recorded. It can still be in the history from before it was private.
            Surface::Widget | Surface::AppShortcut if is_private || is_hidden => Disclosure::Hidden,
            Surface::Notification if is_private || is_hidden || hides_name => Disclosure::Unnamed,
            // The shortcut still works, but doesn't show the title.
            Surface::AppShortcut if item.mature => Disclosure::Unnamed,
            Surface::Notification | Surface::Widget | Surface::AppShortcut | Surface::App => Disclosure::Named { cover },
        }
    }
}

impl Vendetta {
    /// Whether a notification may contain the title of the series, for example while it is downloaded.
    pub(crate) fn can_name_in_notification(&self, tracker: String, item: SeriesItem) -> Result<bool> {
        Ok(matches!(self.disclosure(&self.privacy_rules()?, Surface::Notification, &tracker, &item), Disclosure::Named { .. }))
    }
}

#[uniffi::export]
impl Vendetta {
    /// Whether the series is in a locked category. Its notifications don't name it, so the apps ask for the lock before they open it from one.
    pub fn is_series_locked(&self, tracker: String, series: String) -> Result<bool> {
        Ok(self.is_locked(&self.restricted_series()?, &tracker, &series))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{CategoryRule, SeriesOptions, Tracking, TrackingStatus};

    #[test]
    fn disclosure_follows_privacy_options() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = |id: &str, mature| SeriesItem { id: id.into(), title: id.into(), cover: Some("c".into()), mature, ..Default::default() };
        let reading = Tracking { status: TrackingStatus::Reading, ..Default::default() };
        for tracker in ["a", "b"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
        }
        for id in ["open", "hidden", "locked", "private", "quiet"] {
            core.set_tracking("a".into(), item(id, false), Some(Tracking { is_private: id == "private", ..reading.clone() })).unwrap();
        }
        core.set_series_options("a".into(), "quiet".into(), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        for id in ["private", "quiet"] {
            core.store.link_series(("a", &item(id, false)), ("b", &item(&format!("b-{id}"), false))).unwrap();
        }
        for (id, rule) in [("hidden", CategoryRule::Hidden), ("locked", CategoryRule::Locked)] {
            core.add_category("a".into(), id.into()).unwrap();
            core.set_category_membership("a".into(), id.into(), vec![id.into()], true).unwrap();
            core.set_category_rule("a".into(), id.into(), rule).unwrap();
            // The linked series on the other tracker has another id.
            core.store.link_series(("a", &item(id, false)), ("b", &item(&format!("b-{id}"), false))).unwrap();
        }
        let shown = |tracker: &str, id: &str, mature| {
            let rules = core.privacy_rules().unwrap();
            [Surface::Notification, Surface::Widget, Surface::AppShortcut, Surface::App].map(|surface| match core.disclosure(&rules, surface, tracker, &item(id, mature)) {
                Disclosure::Hidden => "hidden",
                Disclosure::Unnamed => "unnamed",
                Disclosure::Named { cover: None } => "named",
                Disclosure::Named { cover: Some(_) } => "cover",
            })
        };
        let change_options = |change: fn(&mut AppOptions)| {
            let mut options = core.app_options().unwrap();
            change(&mut options);
            core.set_app_options(options).unwrap();
        };
        assert_eq!(shown("a", "open", false), ["cover"; 4]);
        assert_eq!(shown("a", "open", true), ["cover", "cover", "unnamed", "cover"]);
        for (tracker, id_prefix) in [("a", ""), ("b", "b-"), ("app.sources", "@a/"), ("app.sources", "@b/b-")] {
            assert_eq!(shown(tracker, &format!("{id_prefix}hidden"), false), ["unnamed", "hidden", "hidden", "cover"], "{tracker} {id_prefix}");
            assert_eq!(shown(tracker, &format!("{id_prefix}locked"), false), ["unnamed", "hidden", "hidden", "hidden"], "{tracker} {id_prefix}");
            assert_eq!(["hidden", "locked", "private"].map(|id| core.is_series_locked(tracker.into(), format!("{id_prefix}{id}")).unwrap()), [false, true, false], "{tracker} {id_prefix}");
            for id in ["private", "quiet"] {
                assert_eq!(shown(tracker, &format!("{id_prefix}{id}"), false), ["unnamed", "hidden", "hidden", "cover"], "{tracker} {id_prefix}{id}");
            }
        }
        change_options(|o| o.hides_mature_reading = true);
        assert_eq!((shown("a", "open", true), shown("a", "open", false)), (["unnamed", "hidden", "hidden", "cover"], ["cover"; 4]));
        change_options(|o| o.hides_mature_reading = false);
        change_options(|o| (o.blurs_mature, o.notification_names) = (true, NotificationNames::NotMature));
        assert_eq!(shown("a", "open", true), ["unnamed", "named", "unnamed", "named"]);
        assert!(core.can_name_in_notification("a".into(), item("open", false)).unwrap());
        change_options(|o| o.uses_app_lock = true);
        assert_eq!(shown("a", "open", false), ["unnamed", "hidden", "hidden", "cover"], "pages are only visible in the unlocked app");
        assert!(!core.can_name_in_notification("a".into(), item("open", false)).unwrap());
    }
}
