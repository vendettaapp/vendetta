package party.cleo.vendetta.series

import party.cleo.vendetta.app.Texts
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
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.ChapterFilter
import party.cleo.vendetta.core.ChapterView
import party.cleo.vendetta.core.GroupStanding
import party.cleo.vendetta.core.chapterFilters
import party.cleo.vendetta.core.findChapter
import party.cleo.vendetta.core.groupStanding
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings

private val GroupStanding.label
    get() = when (this) {
        GroupStanding.SHOW -> T.chapterOptions.show
        GroupStanding.PREFER -> T.chapterOptions.prefer
        GroupStanding.HIDE -> T.common.hide
        GroupStanding.PREFER_EVERYWHERE -> T.chapterOptions.preferEverywhere
        GroupStanding.HIDE_EVERYWHERE -> T.chapterOptions.hideEverywhere
    }

/** What the chapter list shows, and who the user likes to read it from. */
// parity: chapters.options, chapters.missing
@Composable
fun ChapterOptionsSheet(model: ChapterListModel, view: ChapterView?, onClosed: () -> Unit) {
    val core = app.core
    val tracker = app.tracker.id
    val series = model.item.id
    fun known() = core.quietly { groupRules(tracker, series) }.orEmpty()
    var rules by remember { mutableStateOf(known()) }
    // The groups that made most of it come first.
    val groups = remember(model.chapters) {
        model.chapters.orEmpty().flatMap { chapter -> chapter.uploads.flatMap { it.groups }.map { it.name }.distinct() }.groupingBy { it }.eachCount()
            .toList().sortedWith(compareBy({ -it.second }, { it.first }))
    }
    fun set(standing: GroupStanding, group: String) {
        core.attempt { setGroupStanding(tracker, series, group, standing) }
        rules = known()
        model.rulesChanged()
    }
    var text by remember { mutableStateOf("") }
    val found = remember(text) { findChapter(model.chapters.orEmpty(), text) }
    Sheet(onClosed) { close ->
        fun go(chapter: String) {
            if (view?.shown?.any { it.id == chapter } != true) model.filter = ChapterFilter.ALL
            model.wanted = chapter
            close()
        }
        SheetBar(T.chapterOptions.chapters, trailing = { BarButton(T.common.done, onClick = close) })
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            group {
                row {
                    FormLine {
                        Field(
                            text, { text = it }, T.chapterOptions.goToChapterByNumber, Modifier.weight(1f), keyboard = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Go),
                            onSubmit = { found?.let(::go) },
                        )
                        if (text.isNotEmpty()) BarButton(T.chapterOptions.go, found != null) { found?.let(::go) }
                    }
                }
                view?.resume?.let { next -> row { ButtonRow(T.chapterOptions.goToWhereYouAre) { go(next.id) } } }
            }
            group {
                row { ChoiceRow(T.chapterOptions.show, model.filter, chapterFilters().map { it to Texts.said(it.label()) }) { model.filter = it } }
                row { SwitchRow(T.chapterOptions.markMissingChapters, AppSettings.options.showsMissing) { on -> AppSettings.change { it.copy(showsMissing = on) } } }
                row { SwitchRow(T.chapterOptions.showGroups, AppSettings.options.showsGroups) { on -> AppSettings.change { it.copy(showsGroups = on) } } }
            }
            if (groups.isNotEmpty()) {
                group(T.chapterOptions.groups, T.chapterOptions.chaptersThatOnlyHiddenGroups) {
                    groups.forEach { (group, number) ->
                        row {
                            val standing = groupStanding(rules, group)
                            Menu({
                                @Composable
                                fun offer(vararg choices: GroupStanding) = Choices(choices.map { it to it.label }, standing) { set(it, group) }
                                offer(GroupStanding.SHOW)
                                Title(T.chapterOptions.thisSeries)
                                offer(GroupStanding.PREFER, GroupStanding.HIDE)
                                Title(T.chapterOptions.allSeries)
                                offer(GroupStanding.PREFER_EVERYWHERE, GroupStanding.HIDE_EVERYWHERE)
                            }) { open ->
                                FormLine(onClick = open) {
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
