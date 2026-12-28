package party.cleo.vendetta.library

import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.LibrarySort
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.ArrangedList
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.palette

/** Series to drag into an order of the user's own. [isReversed] when the shelf shows them from the last to the first. */
// parity: library.own-order
@Composable
fun ReorderSheet(library: LibraryModel, isReversed: Boolean, series: List<SeriesItem>, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    SheetBar(Texts.observed(LibrarySort.MANUAL.label()), trailing = { BarTextButton(T.common.done, onClick = close) })
    ArrangedList(series, { it.id }, { new -> library.reorderSeries(new.map { it.id }.let { if (isReversed) it.reversed() else it }) }) { item, handle ->
        FormRowLayout {
            SeriesLine(item.cover, item.title, "", Modifier.weight(1f), item.mature)
            Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(item.title), handle.padding(10.dp), 24.dp, palette.muted)
        }
    }
}
