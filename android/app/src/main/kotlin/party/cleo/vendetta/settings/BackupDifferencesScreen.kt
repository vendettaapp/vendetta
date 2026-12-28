package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.ChangedSeries
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** What isn't as it was in a backup, to take single series back. */
// parity: backup.changes
@Composable
fun BackupDifferencesScreen(backup: ByteArray, done: (String) -> Unit) {
    val app = app
    var series by remember { mutableStateOf<List<ChangedSeries>?>(null) }
    var picked by kept("picked") { mutableStateOf(emptySet<Pair<String, String>>()) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    var isBusy by remember { mutableStateOf(false) }
    fun ChangedSeries.id() = tracker to item.id
    val load = suspend { error = failure { series = app.runInBackground { seriesChangedSince(backup) } } }
    LaunchedEffect(Unit) { load() }
    if (series != null) ErrorDialog(error) { error = null }
    Screen(T.backup.whatChanged, actions = {
        BarTextButton(T.backup.restore, enabled = picked.isNotEmpty() && !isBusy) {
            val chosen = series.orEmpty().filter { it.id() in picked }
            isBusy = true
            app.scope.launch {
                error = failure {
                    app.runInBackground { restoreSeries(chosen) }
                    app.librariesChanged()
                    done(T.backup.tookBack(chosen.size))
                }
                isBusy = false
            }
        }
    }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            val all = series
            if (all == null) {
                val problem = error
                item { if (problem == null) Spinner() else ErrorView(problem, Modifier.padding(top = 60.dp)) { load() } }
            } else if (all.isEmpty()) item { EmptyView(T.backup.nothingChanged, R.drawable.ic_check, modifier = Modifier.padding(top = 60.dp)) }
            else group(footer = T.backup.whatChangedText) {
                all.forEach { series ->
                    row {
                        val isOn = series.id() in picked
                        FormRowLayout(Modifier.semantics { selected = isOn }, onClick = { picked = if (isOn) picked - series.id() else picked + series.id() }) {
                            val lines = listOfNotNull(series.backupText, series.currentText, series.trackerName.takeIf { app.trackers.size > 2 })
                            SeriesLine(series.item.cover, series.item.title, lines.joinToString("\n"), Modifier.weight(1f), series.item.mature, lines = 3)
                            Symbol(if (isOn) R.drawable.ic_check_circle_fill else R.drawable.ic_circle, tint = if (isOn) palette.primary else palette.muted.faded(0.5f))
                        }
                    }
                }
            }
        }
    }
}
