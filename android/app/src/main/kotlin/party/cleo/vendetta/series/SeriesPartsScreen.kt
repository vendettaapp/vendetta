package party.cleo.vendetta.series

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.browse.AddPart
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SeriesPart
import party.cleo.vendetta.core.SeriesPartGroup
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RoundAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Which tabs and parts the series of a tracker show, and in what order. */
// parity: series.parts
@Composable
fun SeriesPartsScreen(tracker: Tracker, series: String) {
    val app = app
    var error by remember { mutableStateOf<CoreException?>(null) }
    var asks by remember { mutableStateOf(false) }
    val groups = remember(app.pageRevision) { app.core.logErrors { seriesPageParts(tracker.id, series) }.orEmpty() }
    fun change(work: () -> Unit) {
        try { work() } catch (e: CoreException) { error = e }
        app.pageChanged()
    }
    fun set(group: SeriesPartGroup, parts: List<SeriesPart>) = change { app.core.setSeriesPageParts(tracker.id, series, group.id, parts.map { it.id }) }
    Screen(T.pageEditor.seriesPage) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            groups.forEachIndexed { index, parts ->
                val (shown, hidden) = parts.parts.partition { it.isVisible }
                group(parts.title, T.pageEditor.seriesPageText(tracker.site).takeIf { index == 0 }) {
                    if (shown.isNotEmpty()) row {
                        Arranged(shown, { it.id }, { set(parts, it) }) { part, handle ->
                            FormRowLayout {
                                RoundAction(T.common.removeNamed(part.title), R.drawable.ic_do_not_disturb_on_fill, palette.destructive, part.canHide) { set(parts, shown - part) }
                                Text(part.title, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(part.title), handle.padding(10.dp), 24.dp, palette.muted)
                            }
                        }
                    }
                    hidden.forEach { part -> row(hasIcon = true) { FormRowLayout { AddPart(part.title) { set(parts, shown + part) } } } }
                }
            }
            group { row { ButtonRow(T.pageEditor.resetPage, destructive = true) { asks = true } } }
        }
    }
    if (asks) ConfirmDialog(T.pageEditor.resetThisPage, button = T.pageEditor.resetPage, onClosed = { asks = false }) { change { app.core.resetSeriesPage(tracker.id) } }
    ErrorDialog(error) { error = null }
}
