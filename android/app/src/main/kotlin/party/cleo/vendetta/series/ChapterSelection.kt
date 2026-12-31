package party.cleo.vendetta.series

import androidx.compose.foundation.background
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import kotlinx.coroutines.flow.first
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterListItem
import party.cleo.vendetta.core.ChapterPicks
import party.cleo.vendetta.core.VolumeHeading
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.BottomBarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette

/** Chapters that are picked to change together. */
class ChapterSelection(rows: List<ChapterListItem>, ids: List<String>) {
    private val picks = ChapterPicks(rows, ids)
    var state by mutableStateOf(picks.state())
        private set
    val ids by derivedStateOf { state.ids.toSet() }

    fun toggle(id: String) { state = picks.toggle(id) }
    fun toggle(volume: VolumeHeading) { state = picks.toggleVolume(volume.chapterIds) }
    fun toggleAll() { state = picks.toggleAll() }
    fun selectRange(to: String) { state = picks.pickRange(to) }
}

/** What can be done with the chapters that are selected, at the bottom of the screen. */
// parity: chapters.select
@Composable
fun ChapterSelectionBar(model: ChapterListModel, selection: ChapterSelection) {
    val actions = selection.state.actions
    val isMarked = actions.areBookmarked
    val hasAny = selection.ids.isNotEmpty()
    fun perform(work: (List<Chapter>) -> Unit) {
        work(model.chapters.orEmpty().filter { it.id in selection.ids })
        model.selection = null
    }
    BottomBar {
        if (model.links.isNotEmpty()) BottomBarButton(T.chapters.downloadIt, R.drawable.ic_download_for_offline, hasAny, Modifier.weight(1f)) { perform(model::download) }
        BottomBarButton(T.chapters.markAsRead, R.drawable.ic_check, actions.canMarkRead, Modifier.weight(1f)) { perform(model::markRead) }
        BottomBarButton(T.chapters.markAsUnread, R.drawable.ic_undo, actions.canMarkUnread, Modifier.weight(1f)) { perform(model::markUnread) }
        BottomBarButton(if (isMarked) T.chapters.removeBookmark else T.chapters.bookmark, if (isMarked) R.drawable.ic_bookmark_remove else R.drawable.ic_bookmark, hasAny, Modifier.weight(1f)) {
            perform { model.bookmark(it, !isMarked) }
        }
    }
}

/** The same as in the library. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SelectionToolbar(selection: ChapterSelection, done: () -> Unit) = CenterAlignedTopAppBar(
    { Text(T.counts.selectedChapters(selection.ids.size), style = Fonts.headline.digits) },
    navigationIcon = { BarTextButton(if (selection.state.areAllPicked) T.series.selectNone else T.series.selectAll, onClick = selection::toggleAll) },
    actions = { BarTextButton(T.common.done, onClick = done) },
    colors = TopAppBarDefaults.topAppBarColors(palette.background, palette.background, palette.text, palette.text, palette.text),
)
