package party.cleo.vendetta.browse

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.components.series
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Line
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** The search tab. */
@Composable
fun SearchScreen(tracker: Tracker) {
    val app = app
    val focus = LocalFocusManager.current
    val model = kept("search") { SearchModel(tracker, app, "", emptyMap()) }
    fun known() = app.core.quietly { searches(tracker.id) }?.recent.orEmpty()
    var recent by remember { mutableStateOf(known()) }
    var isTyping by remember { mutableStateOf(false) }
    fun change(work: Vendetta.() -> Unit) {
        app.core.attempt(work)
        recent = known()
    }
    val remember = { change { rememberSearch(tracker.id, model.query) } }
    val suggestions = recent.takeIf { isTyping && model.query.isEmpty() && it.isNotEmpty() }
    BackHandler(isTyping, focus::clearFocus)
    val perform = LocalPerform.current
    // parity: search.address
    LaunchedEffect(model.query) {
        // Only an address has a slash. Whoever types one gets to its end.
        if ("/" in model.query) delay(600)
        val found = if ("/" in model.query) app.core.quietly { seriesAt(model.query, tracker.id) } else null
        if (found == null) return@LaunchedEffect
        model.query = ""
        focus.clearFocus()
        if (found.tracker == tracker.id) perform.open(Place.Series(found.series, null)) else app.show(found.series, found.tracker)
    }
    ResultsView(
        tracker, model, T.search.search, isRoot = true, open = { model.query = it.query; model.filters = it.filters }, found = remember,
        instead = suggestions?.let { { Recent(it, { text -> model.query = text }) { text -> change { forgetSearch(tracker.id, text) } } } },
    ) {
        SearchField(model.query, { model.query = it }, tracker.searchPlaceholder ?: T.search.onTracker(tracker.name), Modifier.onFocusChanged { isTyping = it.hasFocus }, onSubmit = remember)
    }
}

/** What was looked for before. */
// parity: search.recent
private fun LazyListScope.Recent(all: List<String>, pick: (String) -> Unit, forget: (String?) -> Unit) {
    item {
        Row(Modifier.fillMaxWidth().padding(start = Sizes.margin, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(T.search.recent, Modifier.weight(1f).semantics { heading() }, style = Fonts.footnote.semibold, color = palette.muted)
            BarButton(T.common.clear) { forget(null) }
        }
    }
    items(all, { it }) { text ->
        Column(Modifier.clickable { pick(text) }) {
            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = Sizes.margin, end = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Symbol(R.drawable.ic_schedule, size = 20.dp, tint = palette.muted)
                Text(text, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                IconButton({ forget(text) }) { Symbol(R.drawable.ic_close, T.common.removeNamed(text), size = 18.dp, tint = palette.muted) }
            }
            Line(Modifier.padding(start = Sizes.margin + 32.dp))
        }
    }
}
