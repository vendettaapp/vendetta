package party.cleo.vendetta.series

import androidx.compose.foundation.background
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.flow.first
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ListedChapter
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.BarCell
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette

/** Chapters that are picked to change together. */
class ChapterSelection(private val rows: List<ListedChapter>, first: String) {
    var ids by mutableStateOf(setOf(first))
        private set
    /** Where a range starts. */
    var last by mutableStateOf(first)
        private set
    val picked get() = rows.filter { it.id in ids }
    val isAll get() = ids.size == rows.size

    fun toggle(id: String) {
        if (id in ids) ids -= id else {
            ids += id
            last = id
        }
    }
    fun toggleAll() { ids = if (isAll) emptySet() else rows.map { it.id }.toSet() }
    fun extend(to: String) {
        val from = rows.indexOfFirst { it.id == last }
        val until = rows.indexOfFirst { it.id == to }
        ids += rows.subList(min(from, until), max(from, until) + 1).map { it.id }
        last = to
    }
}

/** What can be done with the chapters that are selected, at the bottom of the screen. */
// parity: chapters.select
@Composable
fun ChapterSelectionBar(model: ChapterListModel, selection: ChapterSelection) {
    val picked = selection.picked
    val isMarked = picked.isNotEmpty() && picked.all { it.isBookmarked }
    fun perform(work: (List<Chapter>) -> Unit) {
        work(model.chapters.orEmpty().filter { it.id in selection.ids })
        model.selection = null
    }
    BottomBar {
        if (model.links.isNotEmpty()) BarCell(T.chapters.downloadIt, R.drawable.ic_download_for_offline, picked.isNotEmpty(), Modifier.weight(1f)) { perform(model::download) }
        BarCell(T.chapters.markRead, R.drawable.ic_check, picked.any { !it.isRead }, Modifier.weight(1f)) { perform(model::mark) }
        BarCell(T.chapters.markUnread, R.drawable.ic_undo, picked.any { it.isRead || it.isRemembered }, Modifier.weight(1f)) { perform(model::unmark) }
        BarCell(if (isMarked) T.chapters.removeBookmark else T.chapters.bookmark, if (isMarked) R.drawable.ic_bookmark_remove else R.drawable.ic_bookmark, picked.isNotEmpty(), Modifier.weight(1f)) {
            perform { model.bookmark(it, !isMarked) }
        }
    }
}

/** The same as in the library. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PickingBar(selection: ChapterSelection, done: () -> Unit) = CenterAlignedTopAppBar(
    { Text(T.counts.selectedChapters(selection.ids.size), style = Fonts.headline.digits) },
    navigationIcon = { BarButton(if (selection.isAll) T.series.selectNone else T.series.selectAll, onClick = selection::toggleAll) },
    actions = { BarButton(T.common.done, onClick = done) },
    colors = TopAppBarDefaults.topAppBarColors(palette.background, palette.background, palette.text, palette.text, palette.text),
)
