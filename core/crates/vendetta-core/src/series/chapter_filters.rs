//! Which chapters the list of a series shows, in which order, and under which volumes.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::browse::filters::included_and_excluded;
use crate::library::text_search::parse_number;
use crate::model::{Filter, FilterOption, FilterValue};
use crate::series::chapters::Chapter;
use crate::settings::options::choices;
use crate::{Result, SeriesOptions, Vendetta, t};

choices! {
    /// By what the chapters of a series are sorted. As the source lists them is the way of all versions so far, where it was called "number".
    ChapterSort { #[default] #[serde(rename = "number")] Source = t::chapter_sort::SOURCE, #[serde(rename = "byNumber")] Number = t::chapter_sort::NUMBER, Date = t::chapter_sort::DATE }
    ChapterLayout { #[default] List = t::chapter_layout::LIST, Grid = t::chapter_layout::GRID }
}

/// How the chapters of a series are listed. The user's choice for a series, or for all series without one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct ChapterListOptions {
    /// The value of `chapter_filter()`.
    pub chapter_filter: Option<FilterValue>,
    pub chapter_sort: ChapterSort,
    #[serde(rename = "oldestFirst")]
    pub is_oldest_first: bool,
    /// Whether the chapters are below the title of their volume.
    pub groups_by_volume: bool,
    /// In a grid, every chapter is only a tile with its number.
    #[serde(rename = "chapterLayout")]
    pub layout: ChapterLayout,
}

const UNREAD: &str = "unread";
const DOWNLOADED: &str = "downloaded";
const BOOKMARKED: &str = "bookmarked";
const EXTRAS: &str = "extras";

/// Which chapters show. Each option can be asked for or excluded, and all of them must be true for a chapter.
#[uniffi::export]
pub fn chapter_filter() -> Filter {
    let options = [(UNREAD, t::chapter_filter::UNREAD), (DOWNLOADED, t::chapter_filter::DOWNLOADED), (BOOKMARKED, t::chapter_filter::BOOKMARKED), (EXTRAS, t::chapter_filter::EXTRAS)];
    let options = options.map(|(id, title)| FilterOption { id: id.into(), title: title.get().into(), group: None }).to_vec();
    Filter::MultiSelect { id: "chapters".into(), title: t::chapter_options::SHOW.get().into(), options, can_exclude: true }
}

#[uniffi::export]
impl ChapterListOptions {
    /// Whether a new download can change the list.
    pub fn depends_on_downloads(&self) -> bool {
        self.requirement(DOWNLOADED).is_some()
    }
}

impl ChapterListOptions {
    /// Whether chapters must have the property or must not have it, or nothing if both are shown.
    fn requirement(&self, property: &str) -> Option<bool> {
        let (included, excluded) = included_and_excluded(self.chapter_filter.clone());
        let contains = |properties: Vec<String>| properties.iter().any(|p| p == property);
        contains(included).then_some(true).or(contains(excluded).then_some(false))
    }
    pub(super) fn hides_extras(&self) -> bool {
        self.requirement(EXTRAS) == Some(false)
    }
    pub(super) fn is_sorted_by_date(&self) -> bool {
        self.chapter_sort == ChapterSort::Date
    }
    pub(super) fn is_grid(&self) -> bool {
        self.layout == ChapterLayout::Grid
    }
    /// Whether every chapter is in the list, apart from extras, so that a missing number is a missing chapter.
    pub(super) fn is_complete(&self) -> bool {
        [UNREAD, DOWNLOADED, BOOKMARKED].iter().all(|property| self.requirement(property).is_none()) && self.requirement(EXTRAS) != Some(true) && !self.is_sorted_by_date()
    }
    /// What the empty list says.
    pub(super) fn empty_text(&self) -> String {
        let only_unread = Some(FilterValue::MultiSelect { include: vec![UNREAD.into()], exclude: vec![] });
        match &self.chapter_filter {
            None => t::chapters::ONLY_HIDDEN_GROUPS,
            filter if *filter == only_unread => t::chapters::ALL_READ,
            Some(_) => t::chapters::NONE_MATCH,
        }.get().into()
    }
}

/// What the filter asks about a chapter.
pub(super) struct ChapterProperties {
    pub is_unread: bool,
    pub is_downloaded: bool,
    pub is_bookmarked: bool,
    pub is_extra: bool,
}
impl ChapterProperties {
    pub fn match_filter(&self, options: &ChapterListOptions) -> bool {
        [(UNREAD, self.is_unread), (DOWNLOADED, self.is_downloaded), (BOOKMARKED, self.is_bookmarked), (EXTRAS, self.is_extra)]
            .into_iter().all(|(property, value)| options.requirement(property).is_none_or(|required| required == value))
    }
}

/// Finds the chapters between two numbers, such as 19.5, and those without a number. If a source divides chapter 10 into 10.1 and 10.2 and has
/// no 10, these are the chapter itself.
pub(super) fn extra_ids(chapters: &[Chapter]) -> HashSet<&str> {
    let whole_numbers: HashSet<_> = chapters.iter().filter_map(|c| Some((&c.volume, parse_number(c.number.as_deref()).filter(|n| n.fract() == 0.0)? as i64))).collect();
    chapters.iter().filter(|c| match parse_number(c.number.as_deref()) {
        Some(n) => n.fract() != 0.0 && whole_numbers.contains(&(&c.volume, n.floor() as i64)),
        // A series can also consist of a single chapter without a number.
        None => (c.number.is_some() || c.volume.is_none()) && !whole_numbers.is_empty(),
    }).map(|c| c.id.as_str()).collect()
}

/// Sorts by volume and number, newest first. A chapter without a number stays below the one that it follows in the list.
pub(super) fn sorted_by_number<'a>(chapters: &[&'a Chapter]) -> Vec<&'a Chapter> {
    let mut last = (f64::INFINITY, f64::INFINITY);
    let mut keyed: Vec<_> = chapters.iter().map(|chapter| {
        if let Some(number) = parse_number(chapter.number.as_deref()) {
            // Only has a volume if the numbers restart in each. The first one can lack it.
            last = (parse_number(chapter.volume.as_deref()).unwrap_or(0.0), number);
        }
        (last, *chapter)
    }).collect();
    keyed.sort_by(|((volume_a, number_a), _), ((volume_b, number_b), _)| volume_b.total_cmp(volume_a).then(number_b.total_cmp(number_a)));
    keyed.into_iter().map(|(_, chapter)| chapter).collect()
}

/// The heading above the first chapter of a volume.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VolumeHeading {
    /// "Volume 4"
    pub title: String,
    /// "Chapters 25–33"
    pub range: String,
    /// The chapters of the volume that are in the list, in display order.
    pub chapter_ids: Vec<String>,
}

/// The volume that the tracker or a source names for the chapter.
fn named_volume(chapter: &Chapter) -> Option<&str> {
    chapter.volume.as_deref().or_else(|| chapter.uploads.iter().find_map(|upload| upload.volume.as_deref())).filter(|volume| !volume.is_empty())
}

/// Whether enough chapters name their volume to group them.
pub(super) fn has_volumes(chapters: &[&Chapter]) -> bool {
    let named_count = chapters.iter().filter(|c| named_volume(c).is_some()).count();
    // The newest chapters usually have no volume yet.
    named_count > 1 && named_count * 3 >= chapters.len()
}

/// The headings, each with the position of the chapter below it. `chapters` are the visible ones in display order.
pub(super) fn volume_headings(chapters: &[&Chapter]) -> Vec<(usize, VolumeHeading)> {
    let volumes: Vec<_> = (0..chapters.len()).map(|index| named_volume(chapters[index]).or_else(|| {
        // A chapter between two of the same volume belongs to it too, even if nobody says so.
        let before = chapters[..index].iter().rev().find_map(|c| named_volume(c))?;
        let after = chapters[index + 1..].iter().find_map(|c| named_volume(c))?;
        (before == after).then_some(before)
    })).collect();
    let mut start = 0;
    volumes.chunk_by(|a, b| a == b).map(|same| {
        let group = &chapters[start..start + same.len()];
        let numbers = || group.iter().filter_map(|c| c.number.as_deref()).filter(|n| parse_number(Some(n)).is_some());
        let mut ends = [numbers().next(), numbers().last()];
        ends.sort_by(|a, b| parse_number(*a).partial_cmp(&parse_number(*b)).unwrap_or(std::cmp::Ordering::Equal));
        let heading = VolumeHeading {
            title: same[0].map_or_else(|| t::chapters::NO_VOLUME.get().into(), t::chapters::volume),
            range: match ends {
                [Some(first), Some(last)] if first == last => t::chapters::chapter(first),
                [Some(first), Some(last)] => t::chapters::chapter_range(first, last),
                _ => String::new(),
            },
            chapter_ids: group.iter().map(|c| c.id.clone()).collect(),
        };
        let position = start;
        start += same.len();
        (position, heading)
    }).collect()
}

#[uniffi::export]
impl Vendetta {
    /// The user's choice for the series, or the one for all series.
    pub fn chapter_list_options(&self, tracker: String, series: String) -> Result<ChapterListOptions> {
        match self.series_options(tracker, series)?.chapter_list {
            Some(options) => Ok(options),
            None => Ok(self.app_options()?.chapter_list),
        }
    }
    pub fn set_chapter_list_options(&self, tracker: String, series: String, options: ChapterListOptions) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        // Without a choice of its own, the series follows when the general one changes.
        let chapter_list = Some(options).filter(|options| self.app_options().is_ok_and(|app| app.chapter_list != *options));
        self.update_series_options(&tracker, &series, |current| SeriesOptions { chapter_list, ..current })
    }
    /// The chapters that the filter leaves out of the chapter list, for the reader.
    pub fn filtered_chapters(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<Vec<String>> {
        let options = self.chapter_list_options(tracker.clone(), series.clone())?;
        if options.chapter_filter.is_none() {
            return Ok(vec![]);
        }
        let list = self.chapter_list(tracker, series, chapters, options)?;
        let visible: HashSet<_> = list.items.iter().map(|item| &item.id).collect();
        Ok(list.readable_ids.iter().filter(|id| !visible.contains(id)).cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppOptions;
    use crate::series::chapters::group_uploads;
    use crate::tests::Fixture;
    use serde_json::json;

    fn chapters(uploads: serde_json::Value) -> Vec<Chapter> {
        group_uploads(serde_json::from_value(json!({ "uploads": uploads })).unwrap())
    }
    fn filter(include: &[&str], exclude: &[&str]) -> Option<FilterValue> {
        let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        Some(FilterValue::MultiSelect { include: owned(include), exclude: owned(exclude) })
    }

    #[test]
    fn filters_combine_and_stay_with_the_series() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let list = chapters(json!([{ "id": "4", "number": "4", "releasedAt": "2026-01-01" }, { "id": "3.5", "number": "3.5", "releasedAt": "2026-03-01" }, { "id": "3", "number": "3", "releasedAt": "2026-02-01" }, { "id": "2.1", "number": "2.1" }, { "id": "x", "title": "Afterword" }]));
        let bookmark = |id: &str| crate::Bookmark { item: serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap(), chapter: id.into(), name: String::new(), added_at: 0 };
        core.add_bookmark(tracker(), bookmark("c4")).unwrap();
        core.add_bookmark(tracker(), bookmark("c3")).unwrap();
        core.set_tracking(tracker(), bookmark("c3").item, Some(serde_json::from_value(json!({ "status": "reading", "chapter": "3" })).unwrap())).unwrap();
        let ids = |options: ChapterListOptions| {
            core.set_chapter_list_options(tracker(), series(), options).unwrap();
            let options = core.chapter_list_options(tracker(), series()).unwrap();
            core.chapter_list(tracker(), series(), list.clone(), options).unwrap().items.into_iter().map(|c| c.id).collect::<Vec<_>>().join(" ")
        };
        let only = |chapter_filter| ChapterListOptions { chapter_filter, ..Default::default() };
        assert_eq!(ids(only(filter(&["bookmarked"], &[]))), "c4 c3");
        assert_eq!(ids(only(filter(&["bookmarked", "unread"], &[]))), "c4");
        assert_eq!(ids(only(filter(&["bookmarked"], &["unread"]))), "c3");
        assert_eq!(ids(only(filter(&["downloaded"], &[]))), "");
        assert_eq!(ids(only(filter(&["extras"], &[]))), "c3.5 tAfterword");
        assert_eq!(ids(only(filter(&[], &["extras"]))), "c4 c3 c2.1", "a chapter that only exists in parts is no extra");
        let view = core.chapter_list(tracker(), series(), list.clone(), only(filter(&[], &["extras"]))).unwrap();
        assert_eq!(view.unread_ids, ["c4"], "reading continues without the extras");
        let filtered = |chapter_filter| {
            core.set_chapter_list_options(tracker(), series(), only(chapter_filter)).unwrap();
            core.filtered_chapters(tracker(), series(), list.clone()).unwrap()
        };
        assert_eq!(filtered(filter(&["bookmarked"], &[])), ["c3.5", "c2.1", "tAfterword"]);
        assert_eq!(filtered(None), Vec::<String>::new());

        assert_eq!(ids(ChapterListOptions { chapter_sort: ChapterSort::Date, ..Default::default() }), "c3.5 c3 c4 c2.1 tAfterword");
        assert_eq!(core.series_options(tracker(), series()).unwrap().chapter_list.unwrap().chapter_sort, ChapterSort::Date);
        let by_date = core.chapter_list_options(tracker(), series()).unwrap();
        core.set_app_options(AppOptions { chapter_list: by_date.clone(), ..core.app_options().unwrap() }).unwrap();
        core.set_chapter_list_options(tracker(), series(), by_date).unwrap();
        assert_eq!(core.chapter_list_options(tracker(), "other".into()).unwrap().chapter_sort, ChapterSort::Date);
        assert_eq!(core.series_options(tracker(), series()).unwrap().chapter_list, None, "the series follows the choice for all series");
    }

    #[test]
    fn chapters_can_be_sorted_by_number() {
        let list = chapters(json!([{ "id": "3", "number": "3" }, { "id": "x", "title": "Afterword" }, { "id": "10", "number": "10" }, { "id": "2.5", "number": "2.5" }, { "id": "9", "number": "9" }]));
        let ids = |chapters: Vec<&Chapter>| chapters.iter().map(|c| c.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids(sorted_by_number(&list.iter().collect::<Vec<_>>())), "c10 c9 c3 tAfterword c2.5");
        let volumes = group_uploads(serde_json::from_value(json!({ "volumesRestart": true, "uploads": ([("1", "2"), ("2", "1"), ("1", "1"), ("2", "2")].map(|(v, n)| json!({ "id": format!("{v}-{n}"), "volume": v, "number": n }))) })).unwrap());
        assert_eq!(sorted_by_number(&volumes.iter().collect::<Vec<_>>()).iter().map(|c| c.uploads[0].id.as_str()).collect::<Vec<_>>(), ["2-2", "2-1", "1-2", "1-1"]);
    }

    #[test]
    fn a_choice_from_before_keeps_its_meaning() {
        let options: ChapterListOptions = serde_json::from_value(json!({ "chapterSort": "number", "groupsByVolume": true })).unwrap();
        assert_eq!((options.chapter_sort, options.layout), (ChapterSort::Source, ChapterLayout::List));
    }

    #[test]
    fn a_settings_file_from_before_keeps_the_order() {
        let options: AppOptions = serde_json::from_value(json!({ "oldestFirst": true })).unwrap();
        assert!(options.chapter_list.is_oldest_first);
        assert_eq!(serde_json::to_value(&options).unwrap()["oldestFirst"], json!(true));
    }

    #[test]
    fn chapters_are_below_their_volumes() {
        let list = chapters(json!([
            { "id": "9", "number": "9" }, { "id": "8", "number": "8", "volume": "2" }, { "id": "7", "number": "7" }, { "id": "6", "number": "6", "volume": "2" },
            { "id": "5", "number": "5", "volume": "1" }, { "id": "x", "title": "Afterword" },
        ]));
        let visible: Vec<_> = list.iter().collect();
        assert!(has_volumes(&visible) && !has_volumes(&visible[..2]));
        let headings: Vec<_> = volume_headings(&visible).into_iter().map(|(position, h)| (position, h.title, h.range, h.chapter_ids.join(" "))).collect();
        let heading = |position, title: &str, range: &str, ids: &str| (position, title.to_owned(), range.to_owned(), ids.to_owned());
        assert_eq!(headings, [heading(0, "Without Volume", "Chapter 9", "c9"), heading(1, "Volume 2", "Chapters 6–8", "c8 c7 c6"), heading(4, "Volume 1", "Chapter 5", "c5"), heading(5, "Without Volume", "", "tAfterword")]);
    }
}
