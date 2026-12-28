package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.random.Random
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.components.SeriesSummary
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Suggestion
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes

/** Suggests one series out of the library. `shown` are the ids it can be. */
// parity: library.random
@Composable
fun SuggestionSheet(tracker: String, shown: List<String>, onClosed: () -> Unit, open: (SeriesItem) -> Unit) {
    val app = app
    var seen by remember { mutableStateOf(emptyList<String>()) }
    var suggestion by remember { mutableStateOf<Suggestion?>(null) }
    val scope = rememberCoroutineScope()
    suspend fun next() {
        val before = seen
        val found = app.runInBackground { logErrors { suggestSeries(tracker, shown, before, Random.nextDouble()) } } ?: return
        seen = before + found.item.id
        suggestion = found
    }
    LaunchedEffect(Unit) {
        next()
        // Nothing is left that it could be.
        if (suggestion == null) onClosed()
    }
    val now = suggestion ?: return
    Sheet(onClosed) { close ->
        SheetBar(T.library.suggestSomething, trailing = { BarTextButton(T.common.done, onClick = close) })
        Row(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(Sizes.margin), Arrangement.spacedBy(12.dp)) {
            Cover(now.item.cover, 92.dp, isMature = now.item.mature)
            Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) { SeriesSummary(now.item, now.reason) }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(bottom = 16.dp), Arrangement.spacedBy(12.dp)) {
            Pill(T.library.anotherOne, Modifier.weight(1f), enabled = shown.size > 1, height = 48.dp) { scope.launch { next() } }
            Pill(T.series.open, Modifier.weight(1f), prominent = true, height = 48.dp) {
                close()
                open(now.item)
            }
        }
    }
}
