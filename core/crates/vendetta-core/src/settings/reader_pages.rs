//! The pages of the reader's settings.

use std::sync::atomic::Ordering;

use crate::Vendetta;
use crate::error::Result;
use crate::model::ReadingDirection;
use crate::reader::long_strips::MAX_MARGIN;
use crate::reader::chapter_transitions::ChapterTransitionStyle;
use crate::reader::inputs::InputAction;
use crate::t;
use super::form::*;
use super::layers::{Layers, ALL_KIND_SCOPES, ALL_SERIES_SCOPES, READER_PREFIX, ReaderScope};
use super::options::*;
use super::reader::*;

/// The settings that `on_eink` replaces, so they aren't shown there.
const SET_BY_EINK: [&str; 6] = ["backdrop", "animatesTurns", "dim", "warmth", "contrast", "inverts"];

/// The note below the tap zones. Custom zones are the same for all series, so they can only be changed in the settings for all.
fn zones_note(zones: TapZones, is_global: bool) -> &'static str {
    match zones {
        TapZones::Custom if is_global => "",
        TapZones::Custom => t::settings::OWN_ZONES_ARE_IN_SETTINGS.get(),
        _ => t::settings::BLUE_GOES_ON_ORANGE_GOES_BACK.get(),
    }
}

fn brightness(o: &ReaderOptions) -> Vec<Option<FormRow>> {
    vec![
        switch("ownBrightness", t::settings::OWN_BRIGHTNESS.get(), o.custom_brightness),
        percent("brightness", t::settings::BRIGHTNESS.get(), o.brightness, (0.0, 1.0)).filter(|_| o.custom_brightness),
    ]
}

fn side_margins(o: &ReaderOptions) -> Option<FormRow> {
    percent("padding", t::settings::SIDE_MARGINS.get(), o.side_padding, (0.0, MAX_MARGIN))
}

impl ReaderSettingsPage {
    /// All pages without duplicate settings.
    pub(crate) const PAGES: [Self; 8] = [Self::Main, Self::Pages, Self::LongStrip, Self::Taps, Self::Screen, Self::Colors, Self::Chapters, Self::Erasing];
    /// The pages that the reader's settings link to, in groups.
    const LINKS: [&[Self]; 2] = [&[Self::Pages, Self::LongStrip, Self::Taps], &[Self::Screen, Self::Colors, Self::Chapters, Self::Erasing]];

    /// The row that opens this page.
    fn link(self) -> Option<FormRow> {
        row(&format!("part.{}", stored_name(&self)), &self.label(), FormControl::Page { part: self })
    }

    /// The sections for a mode. Without one, settings for both paged and long strip modes are included.
    fn sections(self, o: &ReaderOptions, mode: Option<ReaderMode>, is_global: bool) -> Vec<FormSection> {
        let (has_pages, has_strips) = (mode.is_none_or(|m| !m.is_long_strip()), mode.is_none_or(|m| m.is_long_strip()));
        // Several pages in one image look like a long strip, so the switch is needed there, too, unless the user wants a strip.
        let rebuilds_pages = || section("", t::settings::SEPARATE_PAGES_NOTE.get(), vec![switch("rebuildsPages", t::settings::SEPARATE_PAGES.get(), o.rebuilds_pages)]);
        match self {
            Self::Main | Self::Quick => vec![],
            Self::Pages => {
                let in_pairs = mode != Some(ReaderMode::Vertical);
                let pages = section("", "", vec![
                    illustrated::<PageFit>(choice!("fit", t::settings::SIZE.get(), o.fit, PageFit)),
                    choice!("landscapeFit", t::settings::LANDSCAPE_FIT.get(), o.landscape_fit, LandscapeFit),
                    illustrated::<WidePages>(choice!("wide", t::settings::WIDE_PAGES.get(), o.wide_pages, WidePages)),
                    switch("splitsBackwards", t::settings::SWAP_THE_HALVES.get(), o.splits_in_reverse).filter(|_| o.wide_pages == WidePages::Split),
                    switch("keepsDrawings", t::settings::KEEP_DRAWINGS_WHOLE.get(), o.keeps_spreads_whole).filter(|_| o.wide_pages == WidePages::Split),
                    illustrated::<TwoPageMode>(choice!("spread", t::settings::TWO_PAGES.get(), o.two_page_mode, TwoPageMode)).filter(|_| in_pairs),
                    switch("coverAlone", t::settings::FIRST_PAGE_ALONE.get(), o.shows_cover_alone).filter(|_| in_pairs && o.two_page_mode != TwoPageMode::Never),
                    switch("cropsPages", t::settings::CROP_BORDERS.get(), o.crops_pages),
                    choice!("pageCropStrength", t::settings::CROP_STRENGTH.get(), o.page_crop_strength, CropStrength).filter(|_| o.crops_pages),
                    switch("cropsAlike", t::settings::CROP_ALL_PAGES_ALIKE.get(), o.crops_alike).filter(|_| o.crops_pages && o.page_crop_strength != CropStrength::Custom),
                    choice!("pageTurn", t::settings::PAGE_TURNS.get(), o.page_turn, PageTurn),
                    switch("readsPanels", t::settings::PANEL_BY_PANEL.get(), o.reads_panels),
                    switch("keepsZoom", t::settings::KEEP_ZOOM.get(), o.keeps_zoom).filter(|_| !o.reads_panels),
                ]);
                vec![pages, rebuilds_pages()]
            }
            Self::LongStrip => [Some(section("", if o.disables_zoom_out { "" } else { t::settings::PINCH_CHANGES_MARGINS.get() }, vec![
                side_margins(o),
                choice!("paddingUse", t::settings::USE_THEM.get(), o.side_padding_usage, MarginUsage).filter(|_| o.side_padding > 0.0),
                switch("disablesZoomOut", t::settings::DISABLE_ZOOM_OUT.get(), o.disables_zoom_out),
                row("stripGap", t::settings::GAPS_BETWEEN_PAGES.get(), FormControl::Slider { value: o.long_strip_gap, min: 4.0, max: 60.0, step: 2.0, text: format!("{:.0}", o.long_strip_gap) })
                    .filter(|_| mode != Some(ReaderMode::LongStrip)),
                choice!("stripWide", t::settings::WIDE_PAGES.get(), o.long_strip_wide_pages, LongStripWidePages),
                switch("cropsStrips", t::settings::CROP_BORDERS.get(), o.crops_long_strips),
                choice!("stripCropStrength", t::settings::CROP_STRENGTH.get(), o.long_strip_crop_strength, CropStrength).filter(|_| o.crops_long_strips),
                switch("cutsGaps", t::settings::SHORTEN_EMPTY_STRETCHES.get(), o.shortens_gaps),
            ])), (mode.is_some() && o.mode == ReaderMode::Automatic).then(rebuilds_pages)].into_iter().flatten().collect(),
            Self::Taps => {
                let touches = || InputAction::TAP_ACTIONS.iter().map(|o| (stored_name(o), o.label()));
                let gestures = section(t::settings::GESTURES.get(), if o.double_tap == InputAction::Nothing { "" } else { t::settings::TURNS_DONT_WAIT.get() }, vec![
                    picker("doubleTapZooms", t::settings::DOUBLE_TAP.get(), stored_name(&o.double_tap), touches()),
                    picker("hold", t::settings::HOLD.get(), stored_name(&o.long_press), InputAction::LONG_PRESS_ACTIONS.iter().map(|o| (stored_name(o), o.label()))),
                    picker("twoFingers", t::settings::TWO_FINGERS.get(), stored_name(&o.two_finger_tap), touches()),
                    switch("swipeCloses", t::settings::SWIPE_DOWN_TO_CLOSE.get(), o.swipe_closes).filter(|_| has_pages && mode != Some(ReaderMode::Vertical)),
                    choice!("volumeKeys", t::settings::VOLUME_KEYS.get(), o.volume_keys, VolumeKeys).filter(|_| cfg!(any(target_os = "android", test))),
                    choice!("iphoneVolumeKeys", t::settings::VOLUME_KEYS.get(), o.iphone_volume_keys, VolumeKeys).filter(|_| cfg!(target_os = "ios")),
                    switch("animatesTurns", t::settings::ANIMATE_TAPS.get(), o.animates_turns),
                ]);
                let shape = mode.unwrap_or(ReaderMode::LeftToRight);
                let on_pages = || section(if mode.is_none() { t::settings::TAPS_ON_PAGES.get() } else { t::settings::TAPS.get() }, zones_note(o.page_tap_zones, is_global), vec![
                    tap_zones(choice!("pageTaps", t::settings::TAP_ZONES.get(), o.page_tap_zones, TapZones), o, shape),
                    row("pageZones", t::settings::OWN_ZONES.get(), FormControl::Link { destination: SettingsLink::PageTapZones, detail: None }).filter(|_| is_global && o.page_tap_zones == TapZones::Custom),
                    tap_sizes(choice!("pageTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.page_tap_size, TapSize), o, shape),
                    tap_inversions(choice!("pageInvert", t::settings::SWAP_SIDES.get(), o.page_tap_inversion, TapInversion), o, shape).filter(|_| !matches!(o.page_tap_zones, TapZones::Off | TapZones::Custom)),
                ]);
                let on_strips = || section(if mode.is_none() { t::settings::TAPS_ON_STRIPS.get() } else { t::settings::TAPS.get() }, zones_note(o.long_strip_tap_zones, is_global), vec![
                    tap_zones(choice!("stripTaps", t::settings::TAP_ZONES.get(), o.long_strip_tap_zones, TapZones), o, ReaderMode::LongStrip),
                    row("stripZones", t::settings::OWN_ZONES.get(), FormControl::Link { destination: SettingsLink::LongStripTapZones, detail: None }).filter(|_| is_global && o.long_strip_tap_zones == TapZones::Custom),
                    tap_sizes(choice!("stripTapSize", t::settings::SIZE_OF_THE_ZONES.get(), o.long_strip_tap_size, TapSize), o, ReaderMode::LongStrip),
                    tap_inversions(choice!("stripInvert", t::settings::SWAP_SIDES.get(), o.long_strip_tap_inversion, TapInversion), o, ReaderMode::LongStrip).filter(|_| !matches!(o.long_strip_tap_zones, TapZones::Off | TapZones::Custom)),
                    picker("tapScroll", t::settings::A_TAP_SCROLLS.get(), o.long_strip_tap.stored(), o.long_strip_tap.choices().into_iter().map(|tap| (tap.stored(), tap.label())))
                        .filter(|_| o.long_strip_tap_zones != TapZones::Off),
                ]);
                let buttons = || section("", "", vec![row("buttons", t::settings::READER_BUTTONS.get(), FormControl::Link { destination: SettingsLink::ReaderButtons, detail: None })]);
                [has_pages.then(on_pages), has_strips.then(on_strips), Some(gestures), is_global.then(buttons)].into_iter().flatten().collect()
            }
            Self::Screen => vec![
                section("", "", vec![
                    illustrated::<ReaderBackground>(choice!("backdrop", t::settings::BACKGROUND.get(), o.background, ReaderBackground)),
                    choice!("rotation", t::settings::ORIENTATION.get(), o.rotation, ReaderRotation),
                    switch("showsBehindCamera", t::settings::SHOW_BEHIND_CAMERA.get(), o.shows_behind_camera),
                    choice!("keepsAwake", t::settings::KEEP_SCREEN_ON.get(), o.screen_timeout, ScreenTimeout),
                    switch("showsProgress", t::settings::THIN_PROGRESS_LINE.get(), o.shows_progress),
                ]),
                section(t::settings::LINE_AT_THE_BOTTOM.get(), "", vec![
                    switch("showsPageNumber", t::settings::PAGE_NUMBER.get(), o.shows_page_number),
                    switch("showsPercent", t::settings::PERCENT.get(), o.shows_percent),
                    switch("showsChapter", t::settings::CHAPTER.get(), o.shows_chapter),
                    switch("showsTimeLeft", t::settings::TIME_LEFT_IN_THE_CHAPTER.get(), o.shows_time_left),
                    switch("showsClock", t::settings::CLOCK_AND_BATTERY.get(), o.shows_clock),
                    illustrated::<StatusLinePosition>(choice!("linePlace", t::settings::LINE_PLACE.get(), o.status_line_position, StatusLinePosition)).filter(|_| o.has_status_line()),
                    choice!("lineSize", t::settings::LINE_SIZE.get(), o.status_line_size, StatusLineSize).filter(|_| o.has_status_line()),
                ]),
                section(t::settings::AUTOMATIC_READING.get(), t::settings::ITS_SPEED_CHANGES_WHILE_IT_RUNS.get(), vec![choice!("stopAfter", t::settings::STOP_AFTER.get(), o.auto_stop_delay, AutoStopDelay)]),
            ],
            Self::Colors => {
                let darkens = o.custom_brightness || o.dimming > 0.0 || o.warmth > 0.0 || o.color_inversion != ColorInversion::Off;
                let has_night = darkens && o.dimming_schedule == DimmingSchedule::Night;
                let hour = |id: &str, label: String, value| row(id, &label, FormControl::Stepper { value, min: 0, max: 23 }).filter(|_| has_night);
                let mut rows = if is_global { brightness(o) } else { vec![] };
                rows.extend([
                    percent("dim", t::settings::DIM.get(), o.dimming, (0.0, 0.8)),
                    percent("warmth", t::settings::WARMTH.get(), o.warmth, (0.0, 1.0)),
                    percent("contrast", t::settings::CONTRAST.get(), o.contrast, (0.5, 1.5)),
                    switch("grayscale", t::settings::BLACK_AND_WHITE.get(), o.is_grayscale),
                    choice!("inverts", t::settings::INVERT.get(), o.color_inversion, ColorInversion),
                    choice!("darkenWhen", t::settings::DARKEN.get(), o.dimming_schedule, DimmingSchedule).filter(|_| darkens),
                    hour("nightFrom", t::settings::from_time(format!("{}:00", o.night_start_hour)), o.night_start_hour),
                    hour("nightTo", t::settings::until_time(format!("{}:00", o.night_end_hour)), o.night_end_hour),
                ]);
                vec![
                    section("", if darkens && o.dimming_schedule != DimmingSchedule::Always { t::settings::BRIGHTNESS_AND_INVERT_GO_BY_IT.get() } else { "" }, rows),
                    section(t::settings::QUALITY.get(), t::settings::VERY_LARGE_PAGES_ARE_MADE_SMALLER.get(), vec![
                        switch("cleansScans", t::settings::CLEAN_FADED_SCANS.get(), o.whitens_paper),
                        switch("sharpens", t::settings::SHARPEN.get(), o.sharpens_images),
                        switch("fullSize", t::settings::FULL_RESOLUTION.get(), o.full_size),
                    ]),
                ]
            }
            Self::Chapters => vec![
                section("", t::settings::WITHOUT_BREAKS_CHAPTERS_RUN_INTO_EACH.get(), vec![
                    illustrated::<ChapterTransitionStyle>(choice!("showsTurns", t::settings::CHAPTER_BREAKS.get(), o.chapter_transitions, ChapterTransitionStyle)),
                    switch("stopsAtBreaks", t::settings::STOP_AT_CHAPTER_ENDS.get(), o.stops_at_transitions).filter(|_| has_strips && o.chapter_transitions != ChapterTransitionStyle::Off),
                ]),
                section("", "", vec![
                    switch("skipsRead", t::settings::SKIP_READ_CHAPTERS.get(), o.skips_read),
                    switch("skipsFiltered", t::settings::SKIP_FILTERED_CHAPTERS.get(), o.skips_filtered),
                    choice!("readPoint", t::settings::COUNTS_AS_READ.get(), o.read_threshold, ReadThreshold),
                ]),
                section("", "", vec![
                    row("ahead", &t::settings::load_ahead(o.preload_page_count.into()), FormControl::Stepper { value: o.preload_page_count, min: 1, max: 30 }),
                    switch("aheadOnMobile", t::settings::LOAD_AHEAD_ON_MOBILE_DATA.get(), o.preloads_on_mobile_data),
                ]),
            ],
            Self::Erasing => vec![section("", t::settings::RUB_YOUR_FINGER.get(), vec![
                switch("rubsErase", t::settings::ERASE_BY_RUBBING.get(), o.erases_by_rubbing),
                switch("asksAboutRepeats", t::settings::ASK_ABOUT_REPEATS.get(), o.asks_about_repeated_pages),
                row("painter", t::settings::REPAINT_DRAWINGS.get(), FormControl::Link { destination: SettingsLink::Inpainting, detail: None }).filter(|_| is_global),
            ])],
        }
    }
}

#[uniffi::export]
impl Vendetta {
    /// `usual` is the mode that Automatic resolves to in the series. For other scopes it is the current mode, which limits the form to relevant
    /// settings, or Automatic for all settings. `reading` is the open series, if any.
    pub fn reader_form(&self, scope: ReaderScope, usual: ReaderMode, part: ReaderSettingsPage, reading: Option<ReaderScope>) -> Result<Vec<FormSection>> {
        let layers = self.layers(&scope)?;
        let mut options = layers.options();
        if let ReaderScope::Series { tracker, id } = &scope
            && options.rebuilds_pages
        {
            // The switch is off for a webtoon that is left out.
            let direction = match usual {
                ReaderMode::Automatic => None,
                mode if mode.is_long_strip() => Some(ReadingDirection::Vertical),
                _ => Some(ReadingDirection::RightToLeft),
            };
            options.rebuilds_pages = self.rebuilds_pages(tracker.clone(), id.clone(), direction)?;
        }
        let (is_series, is_global) = (matches!(scope, ReaderScope::Series { .. }), scope == ReaderScope::All);
        let is_known = usual != ReaderMode::Automatic;
        let mode = if options.mode == ReaderMode::Automatic || !is_known && is_global { Some(usual).filter(|_| is_known) } else { Some(options.mode) };
        let modes = ReaderMode::ALL.iter().map(|m| {
            (stored_name(m), if is_series && *m == ReaderMode::Automatic && is_known { t::settings::automatic_with(usual.label()) } else { m.label() })
        });
        let modes = illustrated::<ReaderMode>(picker("mode", t::settings::READING_MODE.get(), stored_name(&options.mode), modes));
        let footer = match scope {
            ReaderScope::All => t::settings::FOR_ALL_SERIES_EXCEPT_WHERE_ONE,
            ReaderScope::Kind { .. } => t::settings::ONLY_FOR_THIS_KIND,
            ReaderScope::Series { .. } => t::settings::ONLY_FOR_THIS_SERIES_WHAT_YOU,
        };
        let matters = |part: &&ReaderSettingsPage| mode.is_none_or(|m| **part != if m.is_long_strip() { ReaderSettingsPage::Pages } else { ReaderSettingsPage::LongStrip });
        let mut form = match part {
            ReaderSettingsPage::Quick => vec![
                section("", footer.get(), vec![modes, match mode {
                    Some(m) if m.is_long_strip() => side_margins(&options),
                    _ => illustrated::<PageFit>(choice!("fit", t::settings::SIZE.get(), options.fit, PageFit)),
                }]),
                section(if is_global { "" } else { t::reader::ALL_SERIES.get() }, "", brightness(&options)),
                section(t::common::MORE.get(), "", ReaderSettingsPage::LINKS.concat().iter().filter(matters).map(|p| p.link()).collect()),
                section("", "", self.reader_resets(&layers, &options, is_known)?),
            ],
            ReaderSettingsPage::Main => {
                let mut form = vec![section("", footer.get(), vec![modes])];
                form.extend(ReaderSettingsPage::LINKS.iter().map(|links| section("", "", links.iter().filter(matters).map(|p| p.link()).collect())));
                form.push(section("", "", self.reader_resets(&layers, &options, is_known)?));
                form
            }
            _ => part.sections(&options, mode, is_global),
        };
        let can_fold = self.can_fold.load(Ordering::Relaxed) || options.two_page_mode == TwoPageMode::Unfolded;
        let unavailable = [
            ("spread", stored_name(&TwoPageMode::Unfolded), !can_fold),
            // It can be chosen again once a page was cropped by hand.
            ("pageCropStrength", stored_name(&CropStrength::Custom), options.custom_crop.is_none()),
            ("stripCropStrength", stored_name(&CropStrength::Custom), true),
        ];
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            if let FormControl::Choice { options, .. } = &mut row.control {
                options.retain(|o| !unavailable.iter().any(|(id, value, is_unavailable)| *is_unavailable && row.id == *id && o.value == *value));
            }
        }
        if part == ReaderSettingsPage::Erasing && is_global {
            let hidden = self.hidden_pages()?.len();
            let list = row("hiddenPages", t::settings::HIDDEN_PAGES.get(), FormControl::Link { destination: SettingsLink::HiddenPages, detail: Some(hidden.to_string()) });
            form[0].rows.extend(list.filter(|_| hidden > 0));
        }
        if self.app_options()?.is_eink() {
            for section in &mut form {
                section.rows.retain(|r| !SET_BY_EINK.contains(&r.id.as_str()));
                // The zones have no colors there.
                if section.footer.as_deref() == Some(t::settings::BLUE_GOES_ON_ORANGE_GOES_BACK.get()) {
                    section.footer = Some(t::settings::DARK_GOES_ON_LIGHT_GOES_BACK.get().to_owned());
                }
            }
        }
        // Only while the series is open, as it needs a page.
        if is_series && reading.as_ref() == Some(&scope) {
            for section in &mut form {
                if let Some(place) = section.rows.iter().position(|r| r.id == "pageCropStrength") {
                    let by_hand = row("cropByHand", t::reader::CROP_BY_HAND.get(), FormControl::Action { is_destructive: false, question: None });
                    section.rows.splice(place + 1..place + 1, by_hand);
                }
            }
        }
        form.retain(|s| !s.rows.is_empty());
        self.add_override_notes(&mut form, &scope, usual, part, reading)?;
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            row.symbol = SYMBOLS.iter().find(|(id, _)| *id == row.id).map(|(_, symbol)| (*symbol).to_owned());
            let has_value = !matches!(row.control, FormControl::Page { .. } | FormControl::Link { .. } | FormControl::Action { .. });
            row.can_override = !is_global && has_value && !GLOBAL_ONLY.contains(&row.id.as_str());
            row.is_overridden = layers.overrides().is_some_and(|own| own.contains_key(&row.id));
        }
        Ok(form)
    }
}

impl Vendetta {
    /// Notes on each row when the open series or its kind overrides the value, because changing it then has no visible effect there.
    fn add_override_notes(&self, form: &mut [FormSection], scope: &ReaderScope, usual: ReaderMode, part: ReaderSettingsPage, reading: Option<ReaderScope>) -> Result<()> {
        let Some(series) = reading.filter(|series| series != scope) else { return Ok(()) };
        let above = self.layers(&series)?;
        let theirs: Vec<_> = self.reader_form(series.clone(), usual, part, None)?.into_iter().flat_map(|s| s.rows).collect();
        let kind = match &series {
            ReaderScope::Series { tracker, id } => self.series_kind(tracker.clone(), id.clone())?.map(|kind| kind.label()),
            _ => None,
        };
        for row in form.iter_mut().flat_map(|s| &mut s.rows) {
            let Some(value) = theirs.iter().find(|r| r.id == row.id).and_then(|r| r.control.value_text()) else { continue };
            row.note = if above.overrides().is_some_and(|own| own.contains_key(&row.id)) {
                Some(t::reader::this_series_uses(value))
            } else if *scope == ReaderScope::All && above.has_inherited_override(&row.id) {
                kind.clone().map(|kind| t::reader::kind_uses(kind, value))
            } else {
                None
            };
        }
        Ok(())
    }
    /// The rows that reset settings.
    fn reader_resets(&self, layers: &Layers, options: &ReaderOptions, is_reading: bool) -> Result<Vec<Option<FormRow>>> {
        let reset = |label: &str, enabled| {
            let question = FormQuestion { title: label.to_owned(), message: String::new(), button: t::settings::RESET.get().to_owned() };
            row("reset", label, FormControl::Action { is_destructive: true, question: Some(question) }).map(|r| FormRow { is_enabled: enabled, ..r })
        };
        if let Some(own) = layers.overrides() {
            if layers.scope.starts_with("kind:") {
                return Ok(vec![reset(t::settings::RESET_THIS_KIND.get(), !own.is_empty())]);
            }
            let use_for_all = row("useForAll", t::settings::USE_FOR_ALL_SERIES.get(), FormControl::Action {
                is_destructive: false,
                question: Some(FormQuestion {
                    title: t::settings::USE_FOR_ALL_SERIES_QUESTION.get().to_owned(),
                    message: t::settings::OTHERS_KEEP_THEIR_OWN.get().to_owned(),
                    button: t::settings::USE_FOR_ALL.get().to_owned(),
                }),
            });
            return Ok(vec![use_for_all.map(|r| FormRow { is_enabled: !own.is_empty(), ..r }), reset(t::settings::RESET_THIS_SERIES.get(), !own.is_empty())]);
        }
        // Resetting everything is only possible in the settings, so that nobody does it by accident while reading.
        if is_reading {
            return Ok(vec![]);
        }
        let own = row("resetSeries", t::settings::RESET_ALL_SERIES.get(), FormControl::Action {
            is_destructive: true,
            question: Some(FormQuestion {
                title: t::settings::RESET_ALL_SERIES_2.get().to_owned(),
                message: t::settings::THOSE_WITH_SETTINGS_OF_THEIR_OWN.get().to_owned(),
                button: t::settings::RESET.get().to_owned(),
            }),
        });
        let has_own = self.store.has_settings(ALL_SERIES_SCOPES, READER_PREFIX)? || self.store.has_settings(ALL_KIND_SCOPES, READER_PREFIX)?;
        Ok(vec![reset(t::settings::RESET_READER_SETTINGS.get(), *options != ReaderOptions::default()), own.map(|r| FormRow { is_enabled: has_own, ..r })])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::reader::chapter_crop::CropMargins;
    use crate::reader::cropping::CropRect;
    use crate::reader::long_strips::LongStripTap;
    use crate::settings::app::GLOBAL_SCOPE;
    use crate::SeriesKind;
    use crate::tests::Fixture;
    use serde_json::json;

    fn rows(form: &[FormSection]) -> Vec<FormRow> {
        form.iter().flat_map(|s| s.rows.clone()).collect()
    }
    fn every_row(core: &Vendetta, scope: ReaderScope, usual: ReaderMode) -> Vec<FormRow> {
        ReaderSettingsPage::PAGES.iter().flat_map(|part| rows(&core.reader_form(scope.clone(), usual, *part, None).unwrap())).collect()
    }

    #[test]
    fn pages_only_start_over_for_what_changes_them() {
        // All other settings are drawn over the pages or only affect input.
        const DRAWN: [&str; 28] = ["mode", "backdrop", "fullSize", "sharpens", "cleansScans", "inverts", "fit", "landscapeFit", "pageTurn", "readsPanels", "keepsZoom", "wide", "splitsBackwards",
            "keepsDrawings", "spread", "coverAlone", "cropsPages", "pageCropStrength", "cropsAlike", "padding", "paddingUse", "stripGap", "stripWide", "cropsStrips", "stripCropStrength", "cutsGaps", "showsTurns", "rebuildsPages"];
        let usual = ReaderOptions::default();
        let with_all_rows = ReaderOptions { side_padding: 0.1, wide_pages: WidePages::Split, crops_pages: true, crops_long_strips: true, ..usual.clone() };
        for row in ReaderSettingsPage::PAGES.iter().flat_map(|p| rows(&p.sections(&with_all_rows, None, true))) {
            let changes: Vec<_> = match row.control {
                FormControl::Switch { is_on: on, .. } => vec![FormValue::Toggle { is_on: !on }],
                FormControl::Choice { options, .. } => options.into_iter().map(|o| FormValue::Text { text: o.value }).collect(),
                FormControl::Slider { min, max, .. } => vec![FormValue::Number { number: min }, FormValue::Number { number: max }],
                FormControl::Stepper { min, max, .. } => vec![FormValue::Number { number: min.into() }, FormValue::Number { number: max.into() }],
                _ => continue,
            };
            let is_new = changes.into_iter().any(|value| with_changed_setting(&with_all_rows, &row.id, value).unwrap().page_layout_options() != with_all_rows.page_layout_options());
            assert_eq!(is_new, DRAWN.contains(&row.id.as_str()), "{}", row.id);
        }
        // Inverting all pages is a filter over them. Only inverting pages with a white background changes the bitmaps.
        assert_eq!(ReaderOptions { color_inversion: ColorInversion::All, ..usual.clone() }.page_layout_options(), usual.page_layout_options());
    }
    #[test]
    fn choices_that_do_nothing_here_are_left_out() {
        let core = Fixture::new().open();
        let one = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let choices = |scope: ReaderScope, usual, part, id: &str| {
            let row = rows(&core.reader_form(scope, usual, part, None).unwrap()).into_iter().find(|r| r.id == id).unwrap();
            if let FormControl::Choice { options, .. } = row.control { options.into_iter().map(|o| o.value).collect::<Vec<_>>() } else { vec![] }
        };
        let two_pages = |scope| choices(scope, ReaderMode::RightToLeft, ReaderSettingsPage::Pages, "spread");
        assert_eq!(two_pages(ReaderScope::All), ["never", "landscape", "always"]);
        core.change_reader(one(), "spread".into(), FormValue::Text { text: "unfolded".into() }).unwrap();
        assert_eq!(two_pages(one()).len(), 4, "what is chosen can be seen, such as after a backup from another device");
        core.set_can_fold();
        assert_eq!(two_pages(ReaderScope::All).len(), 4);

        core.change_reader(ReaderScope::All, "cropsPages".into(), FormValue::Toggle { is_on: true }).unwrap();
        core.change_reader(ReaderScope::All, "cropsStrips".into(), FormValue::Toggle { is_on: true }).unwrap();
        let strengths = |scope| choices(scope, ReaderMode::RightToLeft, ReaderSettingsPage::Pages, "pageCropStrength");
        assert_eq!(strengths(one()), ["light", "medium", "strong"]);
        let offers_crop = |scope, reading| {
            let rows = rows(&core.reader_form(scope, ReaderMode::RightToLeft, ReaderSettingsPage::Pages, reading).unwrap());
            rows.iter().position(|r| r.id == "cropByHand").map(|place| rows[place - 1].id.clone())
        };
        assert_eq!(offers_crop(one(), Some(one())).as_deref(), Some("pageCropStrength"));
        assert_eq!((offers_crop(one(), None), offers_crop(ReaderScope::All, Some(one()))), (None, None), "it needs an open page and is for its series");
        core.crop_by_hand(one(), CropRect { x: 10.0, y: 0.0, width: 90.0, height: 200.0 }, 100.0, 200.0).unwrap();
        assert_eq!((strengths(one()).len(), strengths(ReaderScope::All).len()), (4, 3), "only this series");
        assert_eq!(choices(one(), ReaderMode::LongStrip, ReaderSettingsPage::LongStrip, "stripCropStrength").len(), 3);
        let of = || core.reader_options(one()).unwrap();
        assert_eq!((of().crops_pages, of().page_crop_strength, of().custom_crop), (true, CropStrength::Custom, Some(CropMargins { left: 100, ..Default::default() })));
        // Another strength keeps the crop, so that the user can return to it.
        core.change_reader(one(), "pageCropStrength".into(), FormValue::Text { text: "light".into() }).unwrap();
        assert!(of().page_crop_strength == CropStrength::Light && strengths(one()).len() == 4);
        core.change_reader(one(), "reset".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(of().custom_crop, None);
    }
    #[test]
    fn one_setting_says_how_far_a_tap_scrolls() {
        let core = Fixture::new().open();
        let choices = || {
            let row = rows(&core.reader_form(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Taps, None).unwrap()).into_iter().find(|r| r.id == "tapScroll").unwrap();
            if let FormControl::Choice { value, options } = row.control { (value, options.into_iter().map(|o| o.value).collect::<Vec<_>>()) } else { panic!() }
        };
        let of = || core.reader_options(ReaderScope::All).unwrap().long_strip_tap;
        let usual = ["0.25", "0.5", "0.75", "0.9", "1.0", "page", "fitting"].map(str::to_owned).to_vec();
        assert_eq!((of(), choices()), (LongStripTap::ScreenPart { share: 0.75 }, ("0.75".to_owned(), usual.clone())));
        // Earlier versions had a slider.
        core.change_reader(ReaderScope::All, "tapScroll".into(), FormValue::Number { number: 0.6 }).unwrap();
        assert_eq!((of(), choices().0, choices().1[2].clone()), (LongStripTap::ScreenPart { share: 0.6 }, "0.6".to_owned(), "0.6".to_owned()), "it stays, and can be seen");
        for (text, tap) in [("page", LongStripTap::Page), ("fitting", LongStripTap::FittingPage), ("1.0", LongStripTap::ScreenPart { share: 1.0 })] {
            core.change_reader(ReaderScope::All, "tapScroll".into(), FormValue::Text { text: text.into() }).unwrap();
            assert_eq!((of(), choices()), (tap, (text.to_owned(), usual.clone())));
        }
        let stored = serde_json::to_value(core.reader_options(ReaderScope::All).unwrap()).unwrap();
        assert_eq!(stored["tapScroll"], serde_json::json!(1.0), "as earlier versions stored it");
        assert!(core.change_reader(ReaderScope::All, "tapScroll".into(), FormValue::Text { text: "far".into() }).is_err());
    }
    #[test]
    fn the_sheet_has_what_changes_while_reading() {
        let core = Fixture::new().open();
        let one = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let ids = |scope, usual, part| rows(&core.reader_form(scope, usual, part, None).unwrap()).into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(one(), ReaderMode::RightToLeft, ReaderSettingsPage::Quick)[..4], ["mode", "fit", "ownBrightness", "part.pages"]);
        assert_eq!(ids(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick)[..4], ["mode", "padding", "ownBrightness", "part.strips"]);
        // The form changes with the mode, also in the settings for all series.
        core.set_reader_mode(ReaderScope::All, Some(ReaderMode::LeftToRight)).unwrap();
        assert_eq!(ids(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick)[1], "fit");
        let more = ids(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick);
        assert!(more.contains(&"part.pages".into()) && !more.contains(&"part.strips".into()), "{more:?}");
        let main = ids(ReaderScope::All, ReaderMode::Automatic, ReaderSettingsPage::Main);
        assert!(["part.pages", "part.strips", "resetSeries"].iter().all(|id| main.contains(&(*id).into())), "everything can be set there: {main:?}");

        // The brightness is the same for all series.
        core.change_reader(one(), "ownBrightness".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert!(core.reader_options(ReaderScope::All).unwrap().custom_brightness);
        assert_eq!(ids(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick)[2..4], ["ownBrightness", "brightness"]);
        let all = core.reader_form(ReaderScope::All, ReaderMode::LongStrip, ReaderSettingsPage::Quick, None).unwrap();
        assert!(all.iter().all(|s| !s.rows.is_empty()), "no gap where nothing can be reset");
        // Custom zones can only be opened in the settings for all series. Other scopes have a note about that.
        core.change_reader(ReaderScope::All, "pageTaps".into(), FormValue::Text { text: "own".into() }).unwrap();
        let below = |scope| core.reader_form(scope, ReaderMode::LeftToRight, ReaderSettingsPage::Taps, None).unwrap()[0].footer.clone();
        assert_eq!((below(ReaderScope::All), below(one()).as_deref()), (None, Some(t::settings::OWN_ZONES_ARE_IN_SETTINGS.get())));
    }
    #[test]
    fn settings_that_eink_replaces_are_hidden() {
        let core = Fixture::new().open();
        let shown = || ReaderSettingsPage::PAGES.iter().flat_map(|p| rows(&core.reader_form(ReaderScope::All, ReaderMode::Automatic, *p, None).unwrap())).map(|r| r.id).collect::<Vec<_>>();
        let changes = |id: &str| {
            let usual = ReaderOptions::default();
            let other = |value| with_changed_setting(&usual, id, value).ok().filter(|o| *o != usual);
            let values = [FormValue::Number { number: 0.6 }, FormValue::Toggle { is_on: !usual.animates_turns }, FormValue::Text { text: "gray".into() }, FormValue::Text { text: "all".into() }];
            values.into_iter().find_map(other).unwrap_or_else(|| panic!("{id}")).on_eink(1.2) == usual.on_eink(1.2)
        };
        let before = shown();
        assert!(SET_BY_EINK.iter().all(|id| before.iter().any(|r| r == id) && changes(id)));
        core.set_app_options(crate::AppOptions { uses_eink: Some(true), ..Default::default() }).unwrap();
        assert_eq!(before.into_iter().filter(|id| !shown().contains(id)).collect::<Vec<_>>().len(), SET_BY_EINK.len());
    }
    #[test]
    fn settings_for_all_say_where_the_series_on_the_screen_differs() {
        let core = Fixture::new().open();
        let one = || ReaderScope::Series { tracker: "test".into(), id: "a".into() };
        let note = |id: &str, part| rows(&core.reader_form(ReaderScope::All, ReaderMode::LongStrip, part, Some(one())).unwrap()).into_iter().find(|r| r.id == id).unwrap().note;
        assert_eq!(note("padding", ReaderSettingsPage::Quick), None);
        core.change_reader(one(), "padding".into(), FormValue::Number { number: 0.2 }).unwrap();
        core.change_reader(one(), "cropsStrips".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(note("padding", ReaderSettingsPage::Quick), Some(t::reader::this_series_uses("20%")));
        assert_eq!(note("cropsStrips", ReaderSettingsPage::LongStrip), Some(t::reader::this_series_uses(t::settings::ON.get())));
        assert_eq!(note("cutsGaps", ReaderSettingsPage::LongStrip), None);
        let own = rows(&core.reader_form(one(), ReaderMode::LongStrip, ReaderSettingsPage::Quick, Some(one())).unwrap());
        assert!(own.iter().all(|r| r.note.is_none()), "it says so itself");
    }
    #[test]
    fn series_read_differently() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let named = |tracker: &str, id: &str| ReaderScope::Series { tracker: tracker.to_owned(), id: id.to_owned() };
        let one = |series: &str| named("test", series);
        let of = |series: &str| core.reader_options(one(series)).unwrap();
        let change = |series: Option<&str>, id: &str, value| core.change_reader(series.map_or(ReaderScope::All, one), id.to_owned(), value).unwrap();
        core.set_reader_mode(one("a"), Some(ReaderMode::LongStrip)).unwrap();
        assert_eq!((of("a").mode, of("b").mode), (ReaderMode::LongStrip, ReaderMode::Automatic));
        let mode_in = |tracker: &str, id: &str| core.reader_options(named(tracker, id)).unwrap().mode;
        assert_eq!(mode_in("other", "a"), ReaderMode::Automatic, "another series that has the same id");
        assert_eq!(mode_in(BUILT_IN, "@test/a"), ReaderMode::LongStrip, "the same one in the list of all");
        change(None, "dim", FormValue::Number { number: 0.5 });
        assert_eq!(of("a").dimming, 0.5);
        change(Some("a"), "dim", FormValue::Number { number: 0.0 });
        assert_eq!((of("a").dimming, of("b").dimming), (0.0, 0.5));
        let own = || every_row(&core, one("a"), ReaderMode::Vertical).into_iter().filter(|r| r.is_overridden).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(own(), ["mode", "dim"]);
        change(Some("a"), "dim", FormValue::Default);
        assert_eq!((of("a").dimming, own()), (0.5, vec!["mode".to_owned()]));
        assert!(core.change_reader(one("a"), "dim".to_owned(), FormValue::Text { text: "x".to_owned() }).is_err());
        change(Some("a"), "reset", FormValue::Toggle { is_on: true });
        assert_eq!(of("a").mode, ReaderMode::Automatic);
        assert_eq!(of("a").dimming, 0.5);
    }
    #[test]
    fn kinds_of_series_read_differently() {
        let core = Fixture::new().open();
        let t = || "test".to_owned();
        for (id, country) in [("a", "KR"), ("b", "KR"), ("c", "JP")] {
            core.cache_response("test", "series", (id,), &json!({ "id": id, "title": id, "country": country })).unwrap();
        }
        let item = crate::SeriesItem { id: "saved".into(), title: "x".into(), country: Some("HK".into()), ..Default::default() };
        core.set_tracking(t(), item, Some(crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() })).unwrap();
        assert_eq!(["a", "c", "saved", "x"].map(|id| core.series_kind(t(), id.into()).unwrap()), [Some(SeriesKind::Manhwa), Some(SeriesKind::Manga), Some(SeriesKind::Manhua), None]);

        let one = |id: &str| ReaderScope::Series { tracker: t(), id: id.into() };
        let manhwa = || ReaderScope::Kind { kind: SeriesKind::Manhwa };
        let dims = || ["a", "b", "c"].map(|id| core.reader_options(one(id)).unwrap().dimming);
        let set = |scope, dim| core.change_reader(scope, "dim".into(), FormValue::Number { number: dim }).unwrap();
        set(one("b"), 0.3);
        set(manhwa(), 0.5);
        set(ReaderScope::All, 0.1);
        assert_eq!(dims(), [0.5, 0.3, 0.1]);
        let own = |scope| every_row(&core, scope, ReaderMode::LongStrip).into_iter().filter(|r| r.is_overridden).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!((own(manhwa()), own(one("a")), own(one("b"))), (vec!["dim".to_owned()], vec![], vec!["dim".to_owned()]));

        // The button in the reader deletes an override with the inherited value.
        core.change_reader(manhwa(), "cropsStrips".into(), FormValue::Toggle { is_on: true }).unwrap();
        core.set_reader_crop(one("a"), ReaderMode::LongStrip, false).unwrap();
        assert!(!core.reader_options(one("a")).unwrap().crops_long_strips);
        core.set_reader_crop(one("a"), ReaderMode::LongStrip, true).unwrap();
        assert_eq!(own(one("a")), [""; 0]);

        core.change_reader(manhwa(), "reset".into(), FormValue::Toggle { is_on: true }).unwrap();
        assert_eq!(dims(), [0.1, 0.3, 0.1]);
    }
    #[test]
    fn the_settings_of_a_series_can_become_those_of_all() {
        let core = Fixture::new().open();
        core.cache_response("test", "series", ("a",), &json!({ "id": "a", "title": "a", "country": "KR" })).unwrap();
        let one = |id: &str| ReaderScope::Series { tracker: "test".into(), id: id.into() };
        let set = |scope, id: &str, value| core.change_reader(scope, id.into(), value).unwrap();
        let of = |scope| { let o = core.reader_options(scope).unwrap(); (o.mode, o.dimming, o.skips_read) };
        let row_of = |id: &str| every_row(&core, one("a"), ReaderMode::LongStrip).into_iter().find(|r| r.id == id).unwrap();
        assert!(!row_of("useForAll").is_enabled, "nothing to use for all");
        set(ReaderScope::Kind { kind: SeriesKind::Manhwa }, "dim", FormValue::Number { number: 0.5 });
        set(ReaderScope::All, "skipsRead", FormValue::Toggle { is_on: true });
        set(one("a"), "skipsRead", FormValue::Toggle { is_on: false });
        set(one("a"), "dim", FormValue::Number { number: 0.2 });
        set(one("a"), "mode", FormValue::Text { text: stored_name(&ReaderMode::LongStrip) });
        set(one("b"), "mode", FormValue::Text { text: stored_name(&ReaderMode::Vertical) });
        assert!(row_of("useForAll").is_enabled);
        let before = of(one("a"));
        set(one("a"), "useForAll", FormValue::Toggle { is_on: true });
        assert_eq!((of(one("a")), of(ReaderScope::All)), (before, before));
        assert_eq!(of(one("b")).0, ReaderMode::Vertical, "with a setting of its own");
        assert!(!core.store.settings(GLOBAL_SCOPE, READER_PREFIX).unwrap().contains_key("skipsRead"), "default values aren't stored");
        assert_eq!(["mode", "dim", "skipsRead"].map(|id| row_of(id).is_overridden), [false, true, false], "only where the kind has its own");
    }
    #[test]
    fn reader_settings_have_symbols_and_drawings() {
        let fixture = Fixture::new();
        let all = every_row(&fixture.open(), ReaderScope::All, ReaderMode::Automatic);
        assert!(all.iter().all(|r| r.symbol.is_some()), "{:?}", all.iter().find(|r| r.symbol.is_none()));
        for row in all {
            if let FormControl::Choice { options, .. } = row.control {
                assert!(options.iter().all(|o| o.illustration.is_some() == options[0].illustration.is_some()), "{}", row.id);
            }
        }
    }
}
