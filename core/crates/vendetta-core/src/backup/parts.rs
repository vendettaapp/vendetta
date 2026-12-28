//! The parts of a backup that the user can choose to restore.

use std::collections::{BTreeMap, HashSet};

use crate::backup::{Backup, BackupTables};
use crate::t;

/// Every row of a backup belongs to one of these, except for those that the others refer to: trackers, and the series on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BackupPart {
    /// Also categories, and what the user set for single series, except for reader options.
    Library,
    History,
    Bookmarks,
    Sources,
    Settings,
}

/// A part that a backup contains, shown before it is restored.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackupPartSummary {
    pub part: BackupPart,
    pub label: String,
    /// What the backup has, and what of it this device doesn't have yet.
    pub detail: String,
}

/// How much a backup or a library contains.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BackupCounts {
    pub series_count: u32,
    /// The number of finished chapters.
    pub read_chapter_count: u32,
    pub source_link_count: u32,
    pub bookmark_count: u32,
    pub category_count: u32,
}

impl BackupPart {
    pub(super) const ALL: [Self; 5] = [Self::Library, Self::History, Self::Bookmarks, Self::Sources, Self::Settings];

    pub(super) fn summary(self, contents: &BackupCounts, additions: &BackupCounts) -> BackupPartSummary {
        let label = match self {
            Self::Library => t::library::LIBRARY,
            Self::History => t::library::HISTORY,
            Self::Bookmarks => t::history::BOOKMARKS,
            Self::Sources => t::sources::SOURCES,
            Self::Settings => t::settings::SETTINGS,
        };
        let detail = match (self, self.describe(contents), self.describe(additions)) {
            (Self::Settings, ..) => t::backup::REPLACES_SETTINGS.get().to_owned(),
            (_, contents, additions) if additions.is_empty() => contents,
            (_, contents, additions) => format!("{contents}\n{}", t::backup::adds(additions)),
        };
        BackupPartSummary { part: self, label: label.get().to_owned(), detail }
    }
    /// Such as "12 series · 3 categories", without what there is none of.
    fn describe(self, counts: &BackupCounts) -> String {
        let texts = match self {
            Self::Library => vec![(counts.series_count, t::counts::series as fn(u64) -> String), (counts.category_count, t::counts::categories)],
            Self::History => vec![(counts.read_chapter_count, t::counts::read_chapters as _)],
            Self::Bookmarks => vec![(counts.bookmark_count, t::counts::bookmarks as _)],
            Self::Sources => vec![(counts.source_link_count, t::counts::linked_sources as _)],
            Self::Settings => vec![],
        };
        texts.into_iter().filter(|(count, _)| *count > 0).map(|(count, text)| text(count.into())).collect::<Vec<_>>().join(" · ")
    }
}

impl Backup {
    /// Removes the contents of a part, and returns whether there were any. The patterns name all fields, so that the compiler reports a new one that has no part.
    pub(super) fn clear(&mut self, part: BackupPart) -> bool {
        fn clear<T>(rows: &mut Vec<T>) -> bool {
            !std::mem::take(rows).is_empty()
        }
        let Backup { format: _, version: _, created_at: _, trackers: _, repositories: _, extension_repositories, extensions, settings, app_settings, tables } = self;
        let BackupTables {
            members: _, library, links, chapter_matches, chapter_marks, readings, categories, group_rules, bookmarks, covers, series_options, chapter_offsets, ignored_series,
            hidden_pages, comment_series, favorite_pages, page_marks, series_settings, history, unread, times,
        } = tables;
        let cleared = match part {
            BackupPart::Library => vec![
                clear(library), clear(categories), clear(covers), clear(series_options), clear(chapter_offsets), clear(ignored_series), clear(group_rules), clear(comment_series), clear(page_marks),
                clear(hidden_pages),
            ],
            BackupPart::History => vec![clear(chapter_marks), clear(readings), clear(history), clear(unread), clear(times)],
            BackupPart::Bookmarks => vec![clear(bookmarks), clear(favorite_pages)],
            BackupPart::Sources => vec![clear(links), clear(chapter_matches), clear(extension_repositories), clear(extensions)],
            BackupPart::Settings => vec![clear(settings), clear(app_settings), clear(series_settings)],
        };
        cleared.contains(&true)
    }

    /// Prepares restoring only some of the parts, after the others were cleared: leaves out the series that no row refers to, and returns the
    /// trackers that the rows need. Links between trackers belong to the library. Without it, series that this device knows aren't linked, except to
    /// the one that a row refers to, because the row would be about a series of its own otherwise.
    pub(super) fn leave_out_unused_series(&mut self, restores_library: bool, is_known: impl Fn(&str, &str) -> bool) -> HashSet<String> {
        let (mut series, mut trackers) = (HashSet::new(), HashSet::new());
        self.tables.for_each_series(|tracker, id| {
            trackers.insert(tracker.to_owned());
            if !id.is_empty() {
                series.insert((tracker.to_owned(), id.to_owned()));
            }
        });
        let mut groups: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for m in std::mem::take(&mut self.tables.members) {
            let is_used = series.contains(&(m.tracker.clone(), m.item.id.clone()));
            groups.entry(m.group.clone()).or_default().push((is_used, is_known(&m.tracker, &m.item.id), m));
        }
        for group in groups.into_values().filter(|group| group.iter().any(|(is_used, ..)| *is_used)) {
            let first_known = group.iter().position(|(_, is_known, _)| *is_known).filter(|_| !restores_library);
            for (i, (is_used, is_known, m)) in group.into_iter().enumerate() {
                if first_known.is_none_or(|first| i == first || is_used && !is_known) {
                    if !is_known {
                        trackers.insert(m.tracker.clone());
                    }
                    self.tables.members.push(m);
                }
            }
        }
        trackers
    }
}
impl BackupTables {
    /// Calls `f` with the tracker and the id of the series of each row, or an empty id if the row is about the whole tracker. The pattern names all
    /// fields, so that the compiler reports a new one.
    fn for_each_series(&self, mut f: impl FnMut(&str, &str)) {
        let Self {
            members: _, library, links, chapter_matches, chapter_marks, readings, categories, group_rules, bookmarks, covers, series_options, chapter_offsets, ignored_series,
            hidden_pages: _, comment_series, favorite_pages, page_marks, series_settings, history, unread, times,
        } = self;
        library.iter().for_each(|r| f(&r.tracker, &r.entry.item.id));
        links.iter().for_each(|r| f(&r.tracker, &r.series));
        chapter_matches.iter().for_each(|r| f(&r.tracker, &r.series));
        chapter_marks.iter().for_each(|r| f(&r.tracker, &r.series));
        readings.iter().for_each(|r| f(&r.tracker, &r.series));
        for r in categories {
            f(&r.tracker, "");
            r.series.iter().for_each(|id| f(&r.tracker, id));
        }
        group_rules.iter().for_each(|r| f(&r.tracker, &r.series));
        bookmarks.iter().for_each(|r| f(&r.tracker, &r.bookmark.item.id));
        covers.iter().for_each(|r| f(&r.tracker, &r.series));
        series_options.iter().for_each(|r| f(&r.tracker, &r.series));
        chapter_offsets.iter().for_each(|r| f(&r.tracker, &r.series));
        ignored_series.iter().for_each(|r| f(&r.tracker, &r.item.id));
        comment_series.iter().for_each(|r| f(&r.tracker, &r.series));
        favorite_pages.iter().for_each(|r| f(&r.tracker, &r.page.item.id));
        page_marks.iter().for_each(|r| f(&r.tracker, &r.series));
        series_settings.iter().for_each(|r| f(&r.tracker, &r.series));
        history.iter().for_each(|r| f(&r.tracker, &r.item.id));
        unread.iter().for_each(|r| f(&r.tracker, &r.series));
        times.iter().for_each(|r| f(&r.tracker, &r.series));
    }
}
