package party.cleo.vendetta.series

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.util.Locale
import kotlin.math.min
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.CommentsSheet
import party.cleo.vendetta.components.ListLook
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.shape
import party.cleo.vendetta.core.ChapterFilter
import party.cleo.vendetta.core.ChapterView
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.Line
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.reader.ChapterSheet
import party.cleo.vendetta.reader.shape
import party.cleo.vendetta.settings.AppSettings

/** Lights up, and goes back to how it was. */
@Composable
private fun Modifier.pointedAt(isOn: Boolean): Modifier {
    val color = palette.link
    val light by animateFloatAsState(if (isOn) 0.25f else 0f, if (isOn) snap() else tween(600))
    return drawBehind { if (light > 0) drawRect(color.copy(alpha = light)) }
}

// parity: chapters.list, chapters.language, chapters.mark-read
fun LazyListScope.chapters(model: ChapterListModel, view: ChapterView?, look: ListLook, app: AppModel) {
    val chapters = model.chapters
    val error = model.error
    if (chapters == null || view == null) {
        if (error == null) return placeholder(shape(SeriesLayout.COMPACT), "chapters placeholder", look.copy(showsCovers = false), app)
        // Another language may still load.
        item(ControlsKey) { Controls(model, null) }
        return item("chapters error") { ErrorView(error, compact = true) { model.load() } }
    }
    val known = chapters.associateBy { it.id }
    val selection = model.selection
    item(ControlsKey) { Controls(model, view.readable.size) }
    if (view.shown.isEmpty()) {
        item("chapters empty") {
            if (chapters.isEmpty()) EmptyView(T.chapters.noChapters, R.drawable.ic_book, T.chapters.nothingIsOutInThis)
            else when (model.filter) {
                ChapterFilter.ALL -> EmptyView(T.chapters.onlyHiddenGroups, R.drawable.ic_visibility_off, T.chapters.allChaptersAreFromGroups)
                ChapterFilter.UNREAD -> EmptyView(T.chapters.allRead, R.drawable.ic_check)
                ChapterFilter.BOOKMARKED -> EmptyView(T.chapters.noBookmarks, R.drawable.ic_bookmark)
                ChapterFilter.DOWNLOADED -> EmptyView(T.chapters.noDownloads, R.drawable.ic_download_for_offline)
            }
        }
    }
    itemsIndexed(view.shown, { _, row -> "chapter ${row.id}" }, { _, _ -> "chapter" }) { index, row ->
        val chapter = known[row.id] ?: return@itemsIndexed
        Column {
            if (row.missingAbove > 0u) Missing(row.missingAbove.toInt())
            HoldMenu(modifier = Modifier.pointedAt(row.id == model.marked), menu = { ChapterMenu(model, chapter, row, view, known) }) { hold ->
                ChapterRow(chapter, row, index, model.downloads[row.id], selection?.let { row.id in it.ids }, hold) { if (selection == null) model.open(chapter, view) else selection.toggle(row.id) }
            }
        }
    }
}

@Composable
private fun Missing(number: Int) = Column(Modifier.fillMaxWidth().background(palette.fill.copy(alpha = 0.35f))) {
    Text(T.counts.missingChapters(number), Modifier.fillMaxWidth().padding(vertical = 8.dp), style = Fonts.caption.semibold, color = palette.muted, textAlign = TextAlign.Center)
    Line(Modifier.padding(start = Sizes.margin))
}

@Composable
private fun Controls(model: ChapterListModel, number: Int?) {
    val options = AppSettings.options
    val isSelecting = model.selection != null
    fun unlessSelecting(work: () -> Unit) = work.takeUnless { isSelecting }
    val expected = model.expected.takeIf { number != null }
    Column(Modifier.fillMaxWidth().alpha(if (isSelecting) 0.4f else 1f).padding(horizontal = Sizes.margin).padding(bottom = if (expected == null) 6.dp else 10.dp)) { Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), Arrangement.spacedBy(Sizes.chipGap), Alignment.CenterVertically) {
        Text(number?.let { T.counts.chapters(it) }.orEmpty(), Modifier.weight(1f), style = Fonts.subheadline.semibold, maxLines = 1)
        if (model.languages.size > 1) {
            Menu({
                Choices(model.languages.map { it to languageName(it) }.sortedBy { it.second }, model.language) { new -> AppSettings.change { it.copy(chapterLanguage = new) } }
            }) { open ->
                ChipBox(onClick = unlessSelecting(open)) {
                    Text(languageName(model.language))
                    Symbol(R.drawable.ic_unfold_more, size = 14.dp)
                }
            }
        }
        ChipBox(onClick = unlessSelecting { AppSettings.change { it.copy(oldestFirst = !it.oldestFirst) } }) {
            Text(if (options.oldestFirst) T.chapters.oldest else T.chapters.newest)
            Symbol(if (options.oldestFirst) R.drawable.ic_arrow_upward else R.drawable.ic_arrow_downward, size = 14.dp)
        }
        if (model.chapters != null) ChipBox(model.filter != ChapterFilter.ALL, onClick = unlessSelecting { model.showsOptions = true }) { Symbol(R.drawable.ic_filter_list, T.chapters.chapterOptions, size = 16.dp) }
    }
        // parity: chapters.expected
        if (expected != null) Text(expected, style = Fonts.caption, color = palette.muted)
    }
}

private const val ControlsKey = "chapters controls"
fun languageName(code: String): String = Locale.forLanguageTag(code).getDisplayName(Texts.locale).ifEmpty { code }

/** Loads the chapters, and shows what opens on top of their list. */
@Composable
fun ChapterListEffects(model: ChapterListModel, list: LazyListState) {
    val app = app
    val view = model.view()
    // parity: chapters.go-to
    LaunchedEffect(model.wanted) {
        val wanted = model.wanted ?: return@LaunchedEffect
        val at = snapshotFlow { view?.shown?.indexOfFirst { it.id == wanted } }.first { it != null } ?: -1
        // Where the list starts was on screen when the sheet was opened over it.
        val start = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == ControlsKey }?.index
        if (at >= 0 && start != null) {
            list.animateScrollToItem(start + 1 + at, -(list.layoutInfo.viewportSize.height / 2 - list.layoutInfo.viewportSize.height / 12))
            model.marked = wanted
            delay(1600)
            model.marked = null
        }
        model.wanted = null
    }
    LaunchedEffect(model.language) { app.scope.launch { model.load() } }
    if (model.showsOptions) ChapterOptionsSheet(model, view) { model.showsOptions = false }
    model.opened?.let { ChapterSheet(it, model) { model.opened = null } }
    model.commented?.let { CommentsSheet(it) { model.commented = null } }
}
