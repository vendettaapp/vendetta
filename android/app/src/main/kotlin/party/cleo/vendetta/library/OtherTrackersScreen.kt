package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.OtherTracker
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.idsByTitle
import party.cleo.vendetta.core.isListedFrom
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.series.MatchChoice
import party.cleo.vendetta.series.MatchModel
import party.cleo.vendetta.series.MatchOption
import party.cleo.vendetta.series.MatchResult
import party.cleo.vendetta.series.MatchReview
import party.cleo.vendetta.series.MatchRow
import party.cleo.vendetta.settings.option

/** Where series of this one can be tracked too. Those from sources can also be linked without an account. */
fun AppModel.linkedTrackers(tracker: Tracker) = trackers.filter { !it.isBuiltIn && it.id != tracker.id && (tracker.isBuiltIn || it.account != null) }

/** Which other trackers a series is on. A change to one goes to all of them. */
// parity: trackers.several
@Composable
fun LinkedTrackersScreen(tracker: Tracker, item: SeriesItem) {
    val app = app
    val perform = LocalActionHandler.current
    fun known() = app.core.logErrors { otherTrackers(tracker.id, item.id) }.orEmpty()
    var linkedTrackers by remember { mutableStateOf(known()) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun change(other: OtherTracker, twin: SeriesItem?) = app.scope.launch {
        error = failure {
            app.runInBackground { if (twin != null) linkTrackerSeries(tracker.id, item, other.id, twin) else unlinkTrackerSeries(tracker.id, item.id, other.id) }
            app.librariesChanged()
            app.linksChanged()
        }
        linkedTrackers = known()
    }
    Screen(if (tracker.isBuiltIn) T.trackers.linkToATracker else T.trackers.otherTrackers) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = if (tracker.isBuiltIn) T.trackers.linkedTakesItAlong else T.trackers.keptTheSame(tracker.site)) {
                linkedTrackers.forEach { other ->
                    row {
                        FormRowLayout(onClick = { perform.open(Place.Own { TrackerMatchPicker(tracker, item, other) { change(other, it) } }) }) {
                            TrackerIcon(other.iconPath, 30.dp)
                            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                                Text(other.name)
                                Text(
                                    other.item?.let { listOfNotNull(it.title, other.detail).joinToString(" · ") } ?: T.trackers.notTrackedTogether,
                                    style = Fonts.footnote, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                        }
                    }
                }
            }
        }
    }
    ErrorDialog(error) { error = null }
}

/** Something to decide about another tracker, on the page of a series. */
@Composable
fun TrackerQuestion(iconPath: String?, text: String, yes: Pair<String, () -> Unit>, no: Pair<String, () -> Unit>, modifier: Modifier = Modifier) = Column(
    modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette).padding(palette.inset(14.dp)), Arrangement.spacedBy(10.dp),
) {
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        TrackerIcon(iconPath, 24.dp)
        Text(text, style = Fonts.subheadline)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        listOf(yes, no).forEach { (title, action) -> Pill(title, onClick = action) }
    }
}

/** Finds the series on the other tracker and lets the user say which one it is. */
@Composable
private fun TrackerMatchPicker(tracker: Tracker, item: SeriesItem, other: OtherTracker, picked: (SeriesItem?) -> Unit) {
    val app = app
    var options by remember { mutableStateOf<List<MatchOption<SeriesItem>>?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun look() {
        error = null
        error = failure {
            val found = app.runInBackground { matchOnTracker(tracker.id, item.id, other.id) }.candidates
            // What was picked stays on top.
            options = (listOfNotNull(other.item) + found.filter { it.id != other.item?.id }).map(::option)
        }
    }
    LaunchedEffect(Unit) { look() }
    val problem = error
    options?.let { found ->
        return MatchChoice(
            MatchRow(item.id, item.title, item.cover, item.subtitle.orEmpty()), tracker.name, other.name, found, other.item?.let(::option), T.trackers.stopTrackingTogether,
            search = { query -> app.runInBackground { searchImportCandidates(other.id, query) }.map(::option) },
        ) { picked(it?.value) }
    }
    MatchSearchStatus(other.name, problem) { look() }
}

/** Several series at once, for when a tracker comes later than the library. */
@Composable
fun TrackerMatchReview(tracker: Tracker, other: Tracker, entries: List<LibraryEntry>) {
    val app = app
    val model = kept("link") {
        // In the list across all trackers, some are on that one already.
        val items = entries.map { it.item }.filter { !isListedFrom(it.id, other.id) }.associateBy { it.id }
        MatchModel(
            T.trackers.linkTo(other.name), T.trackers.link, { T.trackers.linkQuestion(it) }, tracker.name, other.name,
            idsByTitle(items.mapValues { it.value.title }).mapNotNull(items::get).map { MatchRow(it.id, it.title, it.cover, it.subtitle.orEmpty()) }, T.trackers.linkedTakesItAlong,
            findMatch = { series ->
                val found = app.runInBackground { matchOnTracker(tracker.id, series, other.id) }
                MatchResult(found.isCertain, found.candidates.map(::option))
            },
            search = { query -> app.runInBackground { searchImportCandidates(other.id, query) }.map(::option) },
        ) { picks ->
            app.runInBackground { picks.forEach { (series, twin) -> linkTrackerSeries(tracker.id, items.getValue(series), other.id, twin) } }
            app.librariesChanged()
            app.linksChanged()
        }
    }
    MatchReview(model)
}

/** Until there is something to pick from. */
@Composable
fun MatchSearchStatus(place: String, error: CoreException?, retry: suspend () -> Unit) = Screen(T.matching.whichOneIsIt) { padding ->
    Column(Modifier.fillMaxSize().padding(padding), Arrangement.Center, Alignment.CenterHorizontally) {
        if (error != null) ErrorView(error, retry = retry)
        else {
            Spinner()
            Text(T.comments.lookingOn(place), style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        }
    }
}
