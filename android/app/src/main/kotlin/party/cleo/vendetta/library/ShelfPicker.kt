package party.cleo.vendetta.library

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.LibraryShelf
import party.cleo.vendetta.core.ShelfCount
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.scrollsIntoView
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.settings.AppSettings

/** The shelves of the library, to switch between. */
@Composable
fun ShelfPicker(tracker: Tracker, all: List<ShelfCount>, current: LibraryShelf, edit: () -> Unit, open: (LibraryShelf) -> Unit, pick: (ShelfCount) -> Unit) {
    val app = app
    var renamed by remember { mutableStateOf<String?>(null) }
    fun change(work: Vendetta.() -> Unit): Boolean {
        val isDone = app.core.showErrors(work) != null
        AppSettings.reload()
        return isDone
    }
    val lastOwn = all.indexOfLast { it.shelf is LibraryShelf.Category || it.shelf is LibraryShelf.SavedFilter }
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 12.dp),
        Arrangement.spacedBy(Sizes.chipGap), Alignment.CenterVertically,
    ) {
        all.forEachIndexed { index, item ->
            val on = item.shelf == current
            val own = item.shelf as? LibraryShelf.SavedFilter
            LongPressMenu(menu = {
                // parity: library.shelf-choice
                Item(T.library.editShelves, R.drawable.ic_tune, onClick = edit)
                if (own != null) {
                    Item(T.library.renameThisShelf, R.drawable.ic_edit) { renamed = own.name }
                    Item(T.library.deleteThisShelf, R.drawable.ic_delete, destructive = true) { change { removeLibraryFilter(tracker.id, own.name) } }
                }
            }, modifier = Modifier.scrollsIntoView(on)) { hold ->
                ChipBox(on, onHold = hold, onClick = { pick(item) }) {
                    Text(item.title, Modifier.widthIn(max = 220.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    // parity: library.hidden-categories
                    if (item.isLocked && !on) Symbol(R.drawable.ic_lock_fill, T.lock.unlock, size = 14.dp, tint = palette.muted)
                    else Text("${item.count}", style = Fonts.footnote.semibold.digits, color = if (on) palette.onSelected.faded(0.8f) else palette.muted)
                }
            }
            // The user's own are apart from the tracker's.
            if (index == lastOwn) Box(Modifier.size(1.dp, 20.dp).background(palette.border))
        }
    }
    SelectionFeedback(current)
    renamed?.let { old ->
        TextPromptDialog(T.library.renameThisShelf, button = T.common.save, initial = old, placeholder = T.categories.name, onClosed = { renamed = null }) { entered ->
            val new = entered.trim()
            val isRenamed = change { renameLibraryFilter(tracker.id, old, new) }
            if (isRenamed && current == LibraryShelf.SavedFilter(old)) open(LibraryShelf.SavedFilter(new))
        }
    }
}
