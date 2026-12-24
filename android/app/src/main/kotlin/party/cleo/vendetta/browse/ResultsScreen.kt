package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Performer
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.rememberTopList
import party.cleo.vendetta.components.LayoutMenu
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.components.rememberLook
import party.cleo.vendetta.components.shape
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SavedSearch
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.reader.shape
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton

/** Results opened from elsewhere, such as a genre. */
@Composable
fun ResultsScreen(tracker: Tracker, query: String, filters: Map<String, FilterValue>) {
    val app = app
    val model = kept("search") { SearchModel(tracker, app, query, filters) }
    ResultsView(tracker, model, query.ifEmpty { T.search.browse }, isRoot = false) {
        // Of one source, which has no search of its own elsewhere.
        if (tracker.leadingFilter != null && query.isEmpty()) SearchField(model.query, { model.query = it }, T.search.search)
    }
}

private fun results(items: List<SeriesItem>): Component = Component.Series((shape(SeriesLayout.ROWS) as Component.Series).v1.copy(items = items))

// parity: search.rows
@Composable
fun ResultsView(
    tracker: Tracker, model: SearchModel, title: String, isRoot: Boolean,
    /** Shows a saved search. Only where the query can change. */
    open: ((SavedSearch) -> Unit)? = null,
    /** A result was opened. */
    found: () -> Unit = {},
    /** Takes the place of the results. */
    instead: (LazyListScope.() -> Unit)? = null,
    field: @Composable () -> Unit,
) {
    val outer = LocalPerform.current
    val app = app
    val context = LocalContext.current
    val perform = remember(outer, found) {
        Performer(app, context) { place ->
            if (place is Place.Series) found()
            outer.open(place)
        }
    }
    var showsCovers by rememberChoice("covers search")
    var editsFilters by remember { mutableStateOf(false) }
    val look = rememberLook(showsCovers)
    val list = rememberTopList()
    val focus = LocalFocusManager.current
    LaunchedEffect(app.generation, model.leading) { model.loadFilters() }
    // Some sources have more to choose from once they were searched.
    // And closing the sheet can leave those of a source that wasn't applied.
    LaunchedEffect(editsFilters) { if (tracker.leadingFilter != null) model.loadFilters() }
    LaunchedEffect(model.request) { model.search() }
    LaunchedEffect(list.isScrollInProgress) { if (list.isScrollInProgress) focus.clearFocus() }
    Screen(
        title, isRoot,
        leading = { if (isRoot) TrackerButton(tracker) else BackButton() },
        actions = {
            LayoutMenu(showsCovers, { showsCovers = it }) {
                if (app.library == null) return@LayoutMenu
                Gap()
                // parity: search.hide-library
                Item(T.search.hideSeriesInYourLibrary, R.drawable.ic_visibility_off, checked = AppSettings.options.hidesLibrary) { AppSettings.change { it.copy(hidesLibrary = !it.hidesLibrary) } }
            }
        },
        below = field,
    ) { padding ->
        if (instead != null) return@Screen LazyColumn(Modifier.fillMaxSize(), contentPadding = padding, content = instead)
        CompositionLocalProvider(LocalPerform provides perform) { LazyColumn(Modifier.fillMaxSize(), list, contentPadding = padding) {
            item { FilterBar(model.available, model.filters, model::change, open?.let { { SavedSearches(tracker, model.query, model.filters, it) } }) { editsFilters = true } }
            val error = model.error
            val items = app.wanted(model.items)
            if (error != null) {
                item { ErrorView(error, Modifier.padding(top = 60.dp)) { model.search() } }
            } else if (model.items.isEmpty() && model.hasLoaded && !model.isLoading) {
                item {
                    EmptyView(
                        T.search.noResults, R.drawable.ic_search,
                        if (model.filters.isEmpty()) T.search.checkTheSpellingOrTry else T.search.tryRemovingSomeFilters, Modifier.padding(top = 60.dp),
                    )
                }
            } else if (model.items.isEmpty()) {
                placeholder(shape(SeriesLayout.ROWS), "placeholder", look, app)
            } else {
                component(results(items), "results", look.copy(isOld = model.isLoading && model.cursor == null), app)
                model.cursor?.let { cursor -> item("more") { MoreView(cursor, model.moreError, app.scope) { model.more() } } }
            }
            if (model.notes.isNotEmpty() && !model.isLoading) {
                item("notes") { Text(model.notes.joinToString("\n"), Modifier.padding(Sizes.margin), style = Fonts.footnote, color = palette.muted) }
            }
        } }
    }
    if (editsFilters) FilterSheet(model.available, model.filters, { model.filters = it }, tracker.leadingFilter, { model.loadFilters(it) }) { editsFilters = false }
}
