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
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LinkedSource
import party.cleo.vendetta.core.MigratableSeries
import party.cleo.vendetta.core.ReadingSource
import party.cleo.vendetta.core.SeriesMigration
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.explainMigration
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ChoiceRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.sources.SourceLanguages

/** Where to: a source, or whichever has the series. */
private data class MigrationTarget(val source: ReadingSource?) {
    val name get() = source?.name ?: T.everything.allSources
}
private class MigrationPlan(val from: LinkedSource, val to: MigrationTarget, val series: List<MigratableSeries>, val keepsOldSource: Boolean)

/** Links everything that is read with one source to another one. */
// parity: sources.move
@Composable
fun MigrateSeriesScreen(
    /** Fetched if the caller doesn't have them. */
    known: List<ReadingSource>, tracker: Tracker,
    /** The source that is picked already. */
    start: String? = null,
    /** The only series that move, or none for all. */
    candidateSeries: List<String> = emptyList(),
) {
    val app = app
    var sources by kept("sources") { mutableStateOf(known) }
    val perform = LocalActionHandler.current
    var loadedSources by kept("used") { mutableStateOf<List<LinkedSource>?>(null) }
    val linkedSources = loadedSources.orEmpty()
    var from by kept("from") { mutableStateOf<LinkedSource?>(null) }
    var to by kept("to") { mutableStateOf<MigrationTarget?>(null) }
    var keepsOldSource by kept("keeps old") { mutableStateOf(true) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    // Also after coming back or an undo, when the numbers may have changed.
    LaunchedEffect(app.undoCount) {
        val isFirst = loadedSources.isNullOrEmpty()
        val used = app.core.logErrors { sourcesInUse(tracker.id, candidateSeries) }.orEmpty()
        loadedSources = used
        if (isFirst) from = if (candidateSeries.isEmpty()) used.firstOrNull { it.source == start } else used.firstOrNull()
        from = used.firstOrNull { it.source == from?.source && it.backend == from?.backend }
        if (sources.isEmpty()) error = failure { sources = app.runInBackground { migrationTargets() } }
    }
    // Some extensions bring one source for each language, all with the same name.
    fun name(source: ReadingSource) = if (sources.count { it.name == source.name } > 1) "${source.name} (${SourceLanguages.name(source.language)})" else source.name
    Screen(T.moving.moveSeries) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val old = from
            val new = to
            val problem = if (candidateSeries.isNotEmpty() && loadedSources?.isEmpty() == true) T.moving.noneHasASource else old?.takeIf { !it.isInstalled }?.let { T.moving.notInstalled(it.name) }
            val warnings = listOfNotNull(problem, T.moving.toAnyOfThem.takeIf { new != null && new.source == null })
            group(footer = Texts.joinSentences(*warnings.toTypedArray()).ifEmpty { null }) {
                row {
                    ChoiceRow(T.moving.from, old, listOf(null to T.moving.choose) + linkedSources.map { it to "${it.name} · ${it.seriesCount}" }) {
                        from = it
                        if (new?.source != null && it?.source == new.source.id && it.backend == new.source.backend) to = null
                    }
                }
                val others = sources.filter { it.id != old?.source || it.backend != old.backend }
                val choices = listOf(null to T.moving.choose, MigrationTarget(null) to T.everything.allSources) + others.map { MigrationTarget(it) to name(it) }
                row { ChoiceRow(T.moving.to, new, choices) { to = it } }
            }
            group(footer = T.moving.theNewOneIsUsed) {
                row { SwitchRow(T.moving.keepTheOldSourceToo, keepsOldSource) { keepsOldSource = it } }
            }
            group {
                row {
                    ButtonRow(if (old == null) T.moving.lookForSeries else T.moving.lookFor(old.seriesCount.toInt()), enabled = old != null && new != null) {
                        if (old != null && new != null) app.scope.launch {
                            error = failure {
                                val series = app.runInBackground { seriesOnSource(tracker.id, old.backend, old.source, candidateSeries) }
                                perform.open(Place.Own { MigrationReview(MigrationPlan(old, new, series, keepsOldSource), tracker) })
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
private fun MigrationReview(moving: MigrationPlan, tracker: Tracker) {
    val app = app
    val model = kept("move") {
        val from = moving.from
        val to = moving.to
        MatchModel(
            to.source?.let { T.moving.toSource(it.name) } ?: T.moving.moveSeries, T.moving.move, { T.moving.question(it) }, from.name, to.name,
            moving.series.map { series -> MatchRow(series.series, series.title, series.cover, series.chapter?.let { T.moving.readUpTo(it) } ?: T.moving.notStarted) },
            findMatch = { series ->
                val found = app.runInBackground { matchForMigration(tracker.id, series, from, to.source) }
                MatchResult(found.isCertain, found.candidates.mapIndexed { index, link -> option(link, to, found.latestChapter?.takeIf { index == 0 }?.let { T.moving.hasUpTo(it) }) })
            },
            search = { query -> app.runInBackground { searchForMigration(query, from, to.source) }.map { option(it, to, null) } },
            explain = { picked, left -> explainMigration(picked.toUInt(), left.toUInt(), from.name, to.source?.name, moving.keepsOldSource) },
        ) { picks ->
            val moves = picks.map { (series, link) -> SeriesMigration(series, link) }
            val step = app.runInBackground { migrateSeries(tracker.id, from.backend, from.source, moves, moving.keepsOldSource) }
            app.linksChanged()
            app.offerUndo(step)
        }
    }
    MatchReview(model)
}

/** Among all sources, each says which one it is from. */
private fun option(link: SourceLink, target: MigrationTarget, detail: String?) =
    MatchOption("${link.source} ${link.manga}", link.title, link.cover, listOfNotNull(link.sourceName.takeIf { target.source == null }, detail).joinToString(" · "), link)
