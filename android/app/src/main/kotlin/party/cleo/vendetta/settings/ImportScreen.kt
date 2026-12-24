package party.cleo.vendetta.settings

import androidx.compose.runtime.Composable
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.ImportFile
import party.cleo.vendetta.core.ImportPick
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.series.MatchAnswer
import party.cleo.vendetta.series.MatchModel
import party.cleo.vendetta.series.MatchOption
import party.cleo.vendetta.series.MatchReview
import party.cleo.vendetta.series.MatchRow

/** Finds the series of another app's backup on the tracker, and adds those that the reader agrees with. `done` gets what to say about it. */
// parity: backup.import
@Composable
fun ImportScreen(file: ImportFile, tracker: Tracker, done: (String) -> Unit) {
    val app = app
    val model = kept("import") {
        val name = file.summary().app
        MatchModel(
            T.`import`.fromApp(name), T.`import`.`import`, { T.`import`.question(it) }, name, tracker.name,
            file.series().map { MatchRow("${it.index}", it.title, it.cover, it.detail) },
            if (tracker.canLogin) T.`import`.toAccount(tracker.name) else T.`import`.progressNeverGoesBack,
            look = { id -> app.ask { matchImport(tracker.id, file, id.toUInt()) }.let { found -> MatchAnswer(found.isCertain, found.candidates.map(::option)) } },
            search = { query -> app.ask { searchForImport(tracker.id, query) }.map(::option) },
        ) { picks ->
            val report = app.finishImport(file, picks.map { (index, item) -> ImportPick(index.toUInt(), item) }, tracker.id)
            val missing = if (report.missingSources.isEmpty()) "" else "\n\n" + T.`import`.getSources(Texts.list(report.missingSources))
            done(T.`import`.done(chapters = T.counts.readChapters(report.chapters.toInt()), series = T.counts.series(report.series.toInt())) + missing)
        }
    }
    MatchReview(model)
}

fun option(item: SeriesItem) = MatchOption(item.id, item.title, item.cover, item.subtitle.orEmpty(), item)
