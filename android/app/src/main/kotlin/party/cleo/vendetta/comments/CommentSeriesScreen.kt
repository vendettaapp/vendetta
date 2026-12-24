package party.cleo.vendetta.comments

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.library.Looking
import party.cleo.vendetta.series.MatchChoice
import party.cleo.vendetta.series.MatchOption
import party.cleo.vendetta.series.MatchRow
import party.cleo.vendetta.settings.option

/** Which series it is on the other site, for when its name doesn't settle that. */
// parity: comments.series
@Composable
fun CommentSeriesScreen(provider: String, series: String) {
    val app = app
    val tracker = app.tracker
    val site = app.comments.firstOrNull { it.id == provider }?.name.orEmpty()
    var picked by remember { mutableStateOf<SeriesItem?>(null) }
    var options by remember { mutableStateOf<List<MatchOption<SeriesItem>>?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun look() {
        error = null
        error = failure {
            picked = app.ask { pickedComments(provider, tracker.id, series) }
            options = app.ask { matchComments(provider, tracker.id, series) }.candidates.map(::option)
        }
    }
    LaunchedEffect(Unit) { look() }
    val found = options ?: return Looking(site, error) { look() }
    val info = remember { app.core.cachedSeries(tracker.id, series)?.value?.info }
    MatchChoice(
        MatchRow(series, info?.title.orEmpty(), info?.cover, ""), tracker.name, site, found, picked?.let(::option), T.comments.lookForItAgain,
        search = { query -> app.ask { searchComments(provider, query) }.map(::option) },
    ) { choice -> app.scope.launch { failure { app.changeComments { pickComments(provider, tracker.id, series, choice?.value) } }?.tell() } }
}
