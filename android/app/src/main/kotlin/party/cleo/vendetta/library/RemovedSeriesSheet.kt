package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.site
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.group

/** Series that the tracker doesn't have in the library anymore, to bring them back or let them go. */
// parity: library.gone
@Composable
fun RemovedSeriesSheet(tracker: Tracker, library: LibraryModel, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val app = app
    fun resolve(all: List<LibraryEntry>, restores: Boolean) {
        app.scope.launch {
            library.resolveRemovedSeries(all.map { it.item.id }, restores)
            if (library.removedSeries.isEmpty()) close()
        }
    }
    SheetBar(T.library.goneTitle, trailing = { BarTextButton(T.common.done, onClick = close) })
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        group(footer = T.library.goneText(tracker.site)) {
            library.removedSeries.forEach { entry ->
                row {
                    FormRowLayout {
                        Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                            SeriesLine(entry.item.cover, entry.item.title, "", isMature = entry.item.mature)
                            Row {
                                BarTextButton(T.library.addAgain) { resolve(listOf(entry), true) }
                                BarTextButton(T.library.leaveOut) { resolve(listOf(entry), false) }
                            }
                        }
                    }
                }
            }
        }
        if (library.removedSeries.size > 1) group {
            row { ButtonRow(T.library.addAllAgain) { resolve(library.removedSeries, true) } }
            row { ButtonRow(T.library.leaveAllOut) { resolve(library.removedSeries, false) } }
        }
    }
}
