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
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.components.series
import party.cleo.vendetta.core.LinkedSeries
import party.cleo.vendetta.core.RecentSearch
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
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
    val model = kept("search") {
        // What was chosen for it, unless something else was asked for.
        val first = if (app.requestedQuery == null) app.core.logErrors { searchHistory(tracker.id) }?.defaultSearch() else null
        SearchModel(tracker, app, first?.query.orEmpty(), first?.filters.orEmpty())
    }
    fun known() = app.core.logErrors { searchHistory(tracker.id) }?.recent.orEmpty()
    var recent by remember { mutableStateOf(known()) }
    var isTyping by remember { mutableStateOf(false) }
    fun change(work: Vendetta.() -> Unit) {
        app.core.showErrors(work)
        recent = known()
    }
    val remember = { change { addRecentSearch(tracker.id, model.query, model.filters, model.available) } }
    fun show(search: RecentSearch) {
        model.query = search.query
        model.filters = search.filters
        // Without words these suggestions would stay in front of the results.
        if (search.query.isEmpty()) focus.clearFocus()
    }
    val suggestions = recent.takeIf { isTyping && model.query.isEmpty() && it.isNotEmpty() }
    BackHandler(isTyping, focus::clearFocus)
    val perform = LocalActionHandler.current
    LaunchedEffect(app.requestedQuery) {
        model.query = app.requestedQuery ?: return@LaunchedEffect
        app.requestedQuery = null
    }
    // parity: search.address
    LaunchedEffect(model.query) {
        // Only an address has a slash. One that is being typed isn't opened before its end.
        if ("/" !in model.query) return@LaunchedEffect
        delay(600)
        var answer: LinkedSeries? = null
        failure { answer = app.runInBackground { findSeriesByUrl(model.query, tracker.id) } }
        val found = answer ?: return@LaunchedEffect
        model.query = ""
        focus.clearFocus()
        if (found.tracker == tracker.id) perform.open(Place.Series(found.series, null)) else app.show(found.series, found.tracker)
    }
    ResultsView(
        tracker, model, T.search.search, isRoot = true, open = { model.query = it.query; model.filters = it.filters }, found = remember,
        instead = suggestions?.let { { RecentSearches(it, ::show) { search -> change { removeRecentSearch(tracker.id, search) } } } },
    ) {
        SearchField(model.query, { model.query = it }, model.hint ?: tracker.searchPlaceholder ?: T.search.onTracker(tracker.name), Modifier.onFocusChanged { isTyping = it.hasFocus }, onSubmit = remember)
    }
}

/** What was looked for before. */
// parity: search.recent
private fun LazyListScope.RecentSearches(all: List<RecentSearch>, pick: (RecentSearch) -> Unit, forget: (RecentSearch?) -> Unit) {
    item {
        Row(Modifier.fillMaxWidth().padding(start = Sizes.margin, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(T.search.recent, Modifier.weight(1f).semantics { heading() }, style = Fonts.footnote.semibold, color = palette.muted)
            BarTextButton(T.common.clear) { forget(null) }
        }
    }
    items(all, { "${it.title}\n${it.detail}\n${it.query}" }) { search ->
        Column(Modifier.clickable { pick(search) }) {
            Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = Sizes.margin, end = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Symbol(R.drawable.ic_schedule, size = 20.dp, tint = palette.muted)
                Column(Modifier.weight(1f).padding(vertical = 6.dp), Arrangement.spacedBy(2.dp)) {
                    Text(search.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    search.detail?.let { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                IconButton({ forget(search) }) { Symbol(R.drawable.ic_close, T.common.removeNamed(search.title), size = 18.dp, tint = palette.muted) }
            }
            HorizontalLine(Modifier.padding(start = Sizes.margin + 32.dp))
        }
    }
}
