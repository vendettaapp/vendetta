package party.cleo.vendetta.series

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.browse.OptionChips
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.ChapterListContent
import party.cleo.vendetta.core.ChapterLayout
import party.cleo.vendetta.core.ChapterSort
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.GroupSetting
import party.cleo.vendetta.core.chapterFilter
import party.cleo.vendetta.core.findChapter
import party.cleo.vendetta.core.groupSetting
import party.cleo.vendetta.core.idsByName
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings

private val GroupSetting.label
    get() = when (this) {
        GroupSetting.SHOW -> T.chapterOptions.show
        GroupSetting.PREFER -> T.chapterOptions.prefer
        GroupSetting.HIDE -> T.common.hide
        GroupSetting.PREFER_EVERYWHERE -> T.chapterOptions.preferEverywhere
        GroupSetting.HIDE_EVERYWHERE -> T.chapterOptions.hideEverywhere
    }

/** What the chapter list shows, and the preferred groups. */
// parity: chapters.options, chapters.missing
@Composable
fun ChapterOptionsSheet(model: ChapterListModel, view: ChapterListContent?, onClosed: () -> Unit) {
    val core = app.core
    val tracker = app.tracker.id
    val series = model.item.id
    fun known() = core.logErrors { groupRules(tracker, series) }.orEmpty()
    var rules by remember { mutableStateOf(known()) }
    // The groups that made most of it come first.
    val groups = remember(model.chapters) {
        model.chapters.orEmpty().flatMap { chapter -> chapter.uploads.flatMap { it.groups }.map { it.name }.distinct() }.groupingBy { it }.eachCount()
            .let { counts -> idsByName(counts.mapValues { it.key }).map { it to counts.getValue(it) } }.sortedByDescending { it.second }
    }
    fun set(standing: GroupSetting, group: String) {
        core.showErrors { setGroupSetting(tracker, series, group, standing) }
        rules = known()
        model.groupSettingsChanged()
    }
    var text by remember { mutableStateOf("") }
    val found = remember(text) { findChapter(model.chapters.orEmpty(), text) }
    Sheet(onClosed) { close ->
        fun go(chapter: String) {
            model.scrollTo(chapter)
            close()
        }
        SheetBar(T.chapterOptions.chapters, trailing = { BarTextButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group(footer = found.note) {
                row {
                    FormRowLayout {
                        Field(
                            text, { text = it }, T.chapterOptions.goToChapterByNumber, Modifier.weight(1f), keyboard = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Go),
                            onSubmit = { found.id?.let(::go) },
                        )
                        if (text.isNotEmpty()) BarTextButton(T.chapterOptions.go, found.id != null) { found.id?.let(::go) }
                    }
                }
                view?.resume?.let { next -> row { ButtonRow(T.chapterOptions.goToWhereYouAre) { go(next.id) } } }
            }
            val options = model.options
            group(T.chapterOptions.thisSeries, T.chapterOptions.filterText) {
                (chapterFilter() as? Filter.MultiSelect)?.let { filter -> row { OptionChips(filter, options.chapterFilter) { model.change(options.copy(chapterFilter = it)) } } }
                row { ChoiceRow(T.library.sortBy2, options.chapterSort, ChapterSort.entries.map { it to Texts.observed(it.label()) }) { model.change(options.copy(chapterSort = it)) } }
                row { ChoiceRow(T.lists.layout, options.layout, ChapterLayout.entries.map { it to Texts.observed(it.label()) }) { model.change(options.copy(layout = it)) } }
                if (view?.hasVolumes == true && options.chapterSort != ChapterSort.DATE) row { SwitchRow(T.chapterOptions.groupByVolume, options.groupsByVolume) { model.change(options.copy(groupsByVolume = it)) } }
                if (view?.hasIgnoredGaps == true) row { ButtonRow(T.chapterOptions.showIgnoredGaps) { model.resetIgnoredGaps() } }
                if (options != AppSettings.options.chapterList) row {
                    ButtonRow(T.chapterOptions.useForAll) {
                        AppSettings.update { it.copy(chapterList = options) }
                        // Equal to the choice for all series, so the series follows that one from now on.
                        model.change(options)
                    }
                }
            }
            group(T.chapterOptions.allSeries) {
                row { SwitchRow(T.chapterOptions.markMissingChapters, AppSettings.options.showsMissingChapters) { on -> AppSettings.update { it.copy(showsMissingChapters = on) } } }
                row { SwitchRow(T.chapterOptions.showGroups, AppSettings.options.showsGroups) { on -> AppSettings.update { it.copy(showsGroups = on) } } }
            }
            if (groups.isNotEmpty()) {
                group(T.chapterOptions.groups, T.chapterOptions.chaptersThatOnlyHiddenGroups) {
                    groups.forEach { (group, number) ->
                        row {
                            val standing = groupSetting(rules, group)
                            Menu({
                                @Composable
                                fun offer(vararg choices: GroupSetting) = Choices(choices.map { it to it.label }, standing) { set(it, group) }
                                offer(GroupSetting.SHOW)
                                Title(T.chapterOptions.thisSeries)
                                offer(GroupSetting.PREFER, GroupSetting.HIDE)
                                Title(T.chapterOptions.allSeries)
                                offer(GroupSetting.PREFER_EVERYWHERE, GroupSetting.HIDE_EVERYWHERE)
                            }) { open ->
                                FormRowLayout(onClick = open) {
                                    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                                        Text(group)
                                        Text(T.counts.chapters(number), style = Fonts.caption, color = palette.muted)
                                    }
                                    Text(standing.label, color = palette.muted)
                                    Symbol(R.drawable.ic_unfold_more, size = 18.dp, tint = palette.muted)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
