package party.cleo.vendetta.series

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.MovableSeries
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.SourceManga
import party.cleo.vendetta.core.SourceMove
import party.cleo.vendetta.core.SourceUse
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.sources.SourceLanguages

private class Moving(val from: SourceUse, val to: ReadingSource, val series: List<MovableSeries>, val keepsOld: Boolean)

/** Links everything that is read with one source to another one. */
// parity: sources.move
@Composable
fun MoveSeriesScreen(sources: List<ReadingSource>, tracker: Tracker) {
    val app = app
    val perform = LocalPerform.current
    var used by kept("used") { mutableStateOf(emptyList<SourceUse>()) }
    var from by kept("from") { mutableStateOf<SourceUse?>(null) }
    var to by kept("to") { mutableStateOf<ReadingSource?>(null) }
    var keepsOld by kept("keeps old") { mutableStateOf(true) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    // Also after coming back, when the numbers may have changed.
    LaunchedEffect(Unit) {
        used = app.core.quietly { sourcesInUse(tracker.id) }.orEmpty()
        from = used.firstOrNull { it.source == from?.source && it.place == from?.place }
    }
    // Some extensions bring one source for each language, all with the same name.
    fun name(source: ReadingSource) = if (sources.count { it.name == source.name } > 1) "${source.name} (${SourceLanguages.name(source.language)})" else source.name
    Screen(T.moving.moveSeries) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val old = from
            val new = to
            group(footer = if (old?.installed == false) T.moving.notInstalled(old.name) else null) {
                row {
                    ChoiceRow(T.moving.from, old, listOf(null to T.moving.choose) + used.map { it to "${it.name} · ${it.series}" }) {
                        from = it
                        if (it?.source == new?.id && it?.place == new?.place) to = null
                    }
                }
                row { ChoiceRow(T.moving.to, new, listOf(null to T.moving.choose) + sources.filter { it.id != old?.source || it.place != old.place }.map { it to name(it) }) { to = it } }
            }
            group(footer = T.moving.theNewOneIsUsed) {
                row { SwitchRow(T.moving.keepTheOldSourceToo, keepsOld) { keepsOld = it } }
            }
            group {
                row {
                    ButtonRow(if (old == null) T.moving.lookForSeries else T.moving.lookFor(old.series.toInt()), enabled = old != null && new != null) {
                        if (old != null && new != null) app.scope.launch {
                            error = failure {
                                val series = app.ask { seriesOnSource(tracker.id, old.place, old.source) }
                                perform.open(Place.Own { MoveReview(Moving(old, new, series, keepsOld), tracker) })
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
private fun MoveReview(moving: Moving, tracker: Tracker) {
    val app = app
    val model = kept("move") {
        val from = moving.from
        val to = moving.to
        MatchModel(
            T.moving.toSource(to.name), T.moving.move, { T.moving.question(it) }, from.name, to.name,
            moving.series.map { series -> MatchRow(series.series, series.title, series.cover, series.chapter?.let { T.moving.readUpTo(it) } ?: T.moving.notStarted) },
            if (moving.keepsOld) T.moving.staysLinked(old = from.name, new = to.name) else T.moving.isUnlinked(from.name),
            look = { series ->
                val found = app.ask { matchOnSource(tracker.id, series, to.place, to.id) }
                MatchAnswer(found.isCertain, found.candidates.mapIndexed { index, manga -> option(manga, found.latest?.takeIf { index == 0 }?.let { T.moving.hasUpTo(it) }) })
            },
            search = { query -> app.ask { searchSource(to.place, to.id, query, 1u) }.items.map { option(it, null) } },
        ) { picks ->
            val moves = picks.map { (series, manga) -> SourceMove(series, SourceLink(to.place, to.id, to.name, manga.id, manga.title, manga.cover, manga.detail)) }
            app.ask { moveSeries(tracker.id, from.place, from.source, moves, moving.keepsOld) }
            app.linksChanged()
        }
    }
    MatchReview(model)
}

private fun option(manga: SourceManga, detail: String?) = MatchOption(manga.id, manga.title, manga.cover, detail.orEmpty(), manga)
