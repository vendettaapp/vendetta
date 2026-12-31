package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackerDifference
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

private class TrackerComparison(val trackers: List<Tracker>, val differences: List<TrackerDifference>, val unlinked: List<Pair<Tracker, List<LibraryEntry>>>)

/** Where linked series have another status, chapter or score, and what could be linked. The user says what counts. */
// parity: trackers.compare
@Composable
fun CompareTrackersScreen(/** Whose library this was opened from. */ tracker: Tracker) {
    val app = app
    val back = LocalBack.current
    val perform = LocalActionHandler.current
    /** Nothing is whichever is further. */
    var main by remember { mutableStateOf<String?>(null) }
    var compared by remember { mutableStateOf<TrackerComparison?>(null) }
    var excludedSeries by remember { mutableStateOf(emptySet<String>()) }
    /** Why there is nothing to compare. */
    var loadError by remember { mutableStateOf<CoreException?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun load() {
        val others = app.linkedTrackers(tracker)
        loadError = null
        val failed = failure {
            compared = app.runInBackground { TrackerComparison(comparableTrackers(), trackerDifferences(main), others.map { it to unlinkedSeries(tracker.id, it.id) }.filter { it.second.isNotEmpty() }) }
            excludedSeries = emptySet()
        }
        if (compared == null) loadError = failed else error = failed
    }
    LaunchedEffect(main) { load() }
    val differences = compared?.differences.orEmpty()
    fun makeSame() = app.scope.launch {
        error = failure {
            app.offerUndo(app.runInBackground { resolveTrackerDifferences(main, differences.map { it.id } - excludedSeries) })
            app.librariesChanged()
            back()
        }
    }
    Screen(T.trackers.compare) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.trackers.allTheSame.takeIf { compared != null && differences.isEmpty() }) {
                row {
                    val choices = compared?.trackers.orEmpty().map { it.id to if (it.isBuiltIn) T.everything.thisDevice else it.name }
                    ChoiceRow(T.trackers.whatCounts, main, listOf(null to T.trackers.whicheverIsFurther) + choices) { main = it }
                }
                val picked = differences.size - excludedSeries.size
                if (differences.isNotEmpty()) row { ButtonRow(T.trackers.makeSame(picked), enabled = picked > 0) { makeSame() } }
            }
            if (compared == null) item {
                val problem = loadError
                if (problem != null) ErrorView(problem, compact = true) { load() } else Box(Modifier.fillMaxWidth().padding(24.dp), Alignment.Center) { Spinner() }
            }
            if (differences.isNotEmpty()) group {
                differences.forEach { series ->
                    row { DifferenceRow(series, series.id !in excludedSeries) { excludedSeries = if (series.id in excludedSeries) excludedSeries - series.id else excludedSeries + series.id } }
                }
            }
            compared?.unlinked?.takeIf { it.isNotEmpty() }?.let { all ->
                group(T.trackers.notLinkedYet) {
                    all.forEach { (other, entries) ->
                        row {
                            FormRowLayout(onClick = { perform.open(Place.Own { TrackerMatchReview(tracker, other, entries) }) }) {
                                TrackerIcon(other.iconPath, 30.dp)
                                Text(other.name, Modifier.weight(1f))
                                Text("${entries.size}", color = palette.muted)
                                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                            }
                        }
                    }
                }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun DifferenceRow(series: TrackerDifference, isPicked: Boolean, toggle: () -> Unit) = FormRowLayout(Modifier.semantics { selected = isPicked }, onClick = toggle) {
    Cover(series.cover, Sizes.cover)
    Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
        Text(series.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
        series.changes.forEach { change ->
            val line = "${change.before} → ${change.after}"
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                TrackerIcon(change.iconPath, 14.dp, Modifier.padding(top = 2.dp))
                Text(line, Modifier.semantics { contentDescription = "${change.name}: $line" }, style = Fonts.footnote, color = palette.muted)
            }
        }
    }
    Symbol(if (isPicked) R.drawable.ic_check_circle_fill else R.drawable.ic_circle, tint = if (isPicked) palette.mark else palette.muted)
}
