package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.ActionHandler
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.rememberScrollToTopListState
import party.cleo.vendetta.components.LayoutMenu
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.placeholderShape
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SavedSearch
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.noResultsText
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OutdatedNotice
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton

/** Results opened from elsewhere, such as a genre. */
@Composable
fun ResultsScreen(tracker: Tracker, query: String, filters: Map<String, FilterValue>) {
    val app = app
    val model = kept("search") { SearchModel(tracker, app, query, filters) }
    ResultsView(tracker, model, query.ifEmpty { T.search.browse }, isRoot = false) {
        // Of one source, which has no search of its own elsewhere.
        if (tracker.leadingFilter != null && query.isEmpty()) SearchField(model.query, { model.query = it }, model.hint ?: T.search.search)
    }
}

internal fun results(items: List<SeriesItem>): Component = Component.Series((placeholderShape(SeriesLayout.ROWS) as Component.Series).v1.copy(items = items))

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
    val outer = LocalActionHandler.current
    val app = app
    val context = LocalContext.current
    var openCopies by remember { mutableStateOf<List<SeriesItem>?>(null) }
    val perform = remember(outer, found, model) {
        ActionHandler(app, context) { place ->
            val copies = (place as? Place.Series)?.let { model.copies[it.id] }
            if (copies != null) openCopies = copies else {
                if (place is Place.Series) found()
                outer.open(place)
            }
        }
    }
    var showsCovers by rememberChoice("covers search")
    // Without any there is nothing to filter.
    val hasSources = model.error !is CoreException.NoSources
    var editsFilters by remember { mutableStateOf(false) }
    val look = rememberListStyle(showsCovers)
    val list = rememberScrollToTopListState()
    val focus = LocalFocusManager.current
    LaunchedEffect(app.contentRevision, model.leadingFilterValue) { model.loadFilters() }
    // Some sources have more to choose from once they were searched.
    // And closing the sheet can leave those of a source that wasn't applied.
    LaunchedEffect(editsFilters) { if (tracker.leadingFilter != null) model.loadFilters() }
    LaunchedEffect(model.request) { model.search() }
    LaunchedEffect(list.isScrollInProgress) { if (list.isScrollInProgress) focus.clearFocus() }
    Screen(
        title, isRoot, isFull = true,
        leading = { if (isRoot) TrackerButton(tracker) else BackButton() },
        actions = {
            // An address can still be pasted.
            if (hasSources) LayoutMenu(showsCovers, { showsCovers = it }) {
                // parity: search.hide-library
                if (app.library != null) Gap()
                if (app.library != null) Item(T.search.hideSeriesInYourLibrary, R.drawable.ic_visibility_off, checked = AppSettings.options.hidesLibraryInSearch) { AppSettings.update { it.copy(hidesLibraryInSearch = !it.hidesLibraryInSearch) } }
                HiddenItem(model.hidden)
            }
        },
        below = field,
    ) { padding ->
        if (instead != null) return@Screen LazyColumn(Modifier.fillMaxSize(), contentPadding = padding, content = instead)
        CompositionLocalProvider(LocalActionHandler provides perform) { LazyColumn(Modifier.fillMaxSize(), list, contentPadding = padding) {
            if (hasSources) item { FilterBar(model.available, model.filters, model::updateFilters, open?.let { { SavedSearches(tracker, model.query, model.filters, it) } }) { editsFilters = true } }
            val error = model.error
            val items = app.withoutHidden(model.items)
            // parity: sources.check
            model.wantedCheck?.let { wanted ->
                item("check") { OutdatedNotice(CoreException.Challenge(wanted.url), null, T.everything.needsCheck(wanted.sources.joinToString(", "))) { model.retry() } }
            }
            if (error != null) {
                item { ErrorView(error, Modifier.padding(top = 60.dp)) { model.search() } }
            } else if (model.items.isEmpty() && model.hasLoaded && !model.isLoading && model.cursor == null) {
                item {
                    EmptyView(
                        T.search.noResults, R.drawable.ic_search,
                        noResultsText(tracker.leadingFilter, model.filters, model.query, model.hidden.size.toUInt()), Modifier.padding(top = 60.dp),
                    ) {
                        // What decides which filters there are was chosen before.
                        if (model.filters.keys.any { it != tracker.leadingFilter }) Pill(T.search.removeFilters, Modifier.padding(top = 4.dp)) { model.removeFilters() }
                    }
                }
            } else if (model.items.isEmpty()) {
                placeholder(placeholderShape(SeriesLayout.ROWS), "placeholder", look, app)
            } else {
                component(results(items), "results", look.copy(isOutdated = model.isLoading && model.cursor == null), app)
            }
            // Also when all that came so far is hidden.
            if (error == null) model.cursor?.let { cursor -> item("more") { MoreView(cursor, model.isLoading, model.moreError, app.scope) { model.loadMore() } } }
            val note = model.notice
            if (note != null && !model.isLoading) {
                item("notes") { Text(note, Modifier.fillMaxWidth().padding(Sizes.margin), style = Fonts.footnote, color = palette.muted, textAlign = if (model.items.isEmpty()) TextAlign.Center else TextAlign.Start) }
            }
            if (error == null && model.cursor == null && model.hidden.isNotEmpty()) item("hidden") { HiddenButton(model.hidden) }
        } }
    }
    openCopies?.let { copies ->
        CopiesSheet(copies, { openCopies = null }) {
            found()
            outer.open(Place.Series(it.id, it))
        }
    }
    if (editsFilters) FilterSheet(model.available, model.filters, { model.filters = it }, tracker.leadingFilter, { model.loadFilters(it) }) { editsFilters = false }
}
