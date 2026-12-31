package party.cleo.vendetta.settings

import androidx.compose.runtime.Composable
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.ImportEffect
import party.cleo.vendetta.core.ImportFile
import party.cleo.vendetta.core.ImportMatch
import party.cleo.vendetta.core.ImportPick
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.series.MatchGroup
import party.cleo.vendetta.series.MatchModel
import party.cleo.vendetta.series.MatchOption
import party.cleo.vendetta.series.MatchResult
import party.cleo.vendetta.series.MatchReview
import party.cleo.vendetta.series.MatchRow

/** Finds the series of another app's backup on the tracker, and adds those that the user agrees with. `done` gets what to say about it, and the extensions that are on offer for what is missing. */
// parity: backup.import
@Composable
fun ImportScreen(file: ImportFile, tracker: Tracker, done: (String, List<String>) -> Unit) {
    val app = app
    val model = kept("import") {
        val summary = file.summary()
        val name = summary.app
        fun importPicks(picks: Map<String, SeriesItem>) = picks.map { (index, item) -> ImportPick(index.toUInt(), item) }
        MatchModel(
            T.`import`.fromApp(name), T.`import`.`import`, { T.`import`.question(it) }, name, tracker.name,
            file.series().map { MatchRow("${it.index}", it.title, it.cover, it.detail) },
            Texts.joinSentences(summary.note, if (tracker.canLogin) T.`import`.toAccount(tracker.name) else T.`import`.progressNeverGoesBack),
            findMatch = { id -> app.runInBackground { matchImport(tracker.id, file, id.toUInt()) }.let { found -> MatchResult(found.isCertain, found.candidates.map(::option)) } },
            search = { query -> app.runInBackground { searchImportCandidates(tracker.id, query) }.map(::option) },
            savePick = { id, found, pick ->
                val match = ImportMatch(found.isCertain, found.options.map { it.value })
                app.scope.launch { app.runInBackground { logErrors { saveImportPick(tracker.id, file, id.toUInt(), match, pick) } } }
            },
            compare = { picks ->
                val compared = app.runInBackground { compareImport(tracker.id, file, importPicks(picks)) }
                fun group(title: String, effect: ImportEffect) = MatchGroup(title, compared.filter { it.effect == effect }.associate { "${it.index}" to it.detail })
                listOf(group(T.`import`.newSeries, ImportEffect.ADDED), group(T.`import`.differs, ImportEffect.DIFFERENT), group(T.`import`.alreadyThere, ImportEffect.SAME))
            },
        ) { picks ->
            val report = app.finishImport(file, importPicks(picks), tracker.id)
            val missing = if (report.missingSources.isEmpty()) "" else "\n\n" + T.`import`.getSources(Texts.list(report.missingSources))
            val series = T.counts.series(report.seriesCount.toInt())
            val text = if (report.chapterCount == 0u) T.`import`.doneSeries(series) else T.`import`.done(chapters = T.counts.readChapters(report.chapterCount.toInt()), series = series)
            done(text + missing, report.availableExtensions)
        }
    }
    MatchReview(model)
}

fun option(item: SeriesItem) = MatchOption(item.id, item.title, item.cover, item.subtitle.orEmpty(), item)
