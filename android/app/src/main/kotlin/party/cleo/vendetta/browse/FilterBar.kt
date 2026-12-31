package party.cleo.vendetta.browse

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SavedSearch
import party.cleo.vendetta.core.SearchHistory
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.activeFilters
import party.cleo.vendetta.core.withoutFilter
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.settings.AppSettings

typealias Filters = Map<String, FilterValue>

/** Sorting, and what is currently filtered, above the results. */
@Composable
fun FilterBar(available: List<Filter>, filters: Filters, change: (Filters) -> Unit, saved: (@Composable () -> Unit)?, edit: () -> Unit) {
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin, vertical = 8.dp), Arrangement.spacedBy(Sizes.chipGap)) {
        ChipBox(onClick = { if (available.isNotEmpty()) edit() }) {
            Symbol(R.drawable.ic_filter_list, size = 16.dp)
            Text(T.filters.filters)
        }
        saved?.invoke()
        // The first choice is worth having one tap away; it is normally the sort order.
        (available.firstOrNull() as? Filter.Select)?.let { sort ->
            val selected = selected(sort, filters)
            Menu({ Choices(sort.options.map { it.id to it.title }, selected) { change(filters.updated(sort.id, nextState(sort, it))) } }) { open ->
                ChipBox(onClick = open) {
                    Symbol(R.drawable.ic_swap_vert, size = 16.dp)
                    Text(sort.options.firstOrNull { it.id == selected }?.title ?: sort.title)
                }
            }
        }
        activeFilters(available, filters).forEach { entry ->
            ChipBox(on = true, onClick = { change(withoutFilter(filters, entry)) }) {
                Text(entry.text, Modifier.semantics { contentDescription = T.common.removeNamed(entry.text) })
                Symbol(R.drawable.ic_close, size = 14.dp)
            }
        }
    }
}

/** Searches that were kept, with everything that was chosen. */
// parity: search.saved
@Composable
fun SavedSearches(tracker: Tracker, query: String, filters: Filters, open: (SavedSearch) -> Unit) {
    val core = app.core
    fun known() = core.logErrors { searchHistory(tracker.id) } ?: SearchHistory(emptyList(), emptyList(), null)
    var searches by remember { mutableStateOf(known()) }
    val saved = searches.saved
    var isNaming by remember { mutableStateOf(false) }
    Menu({
        saved.forEach { search -> Item(search.name, R.drawable.ic_search) { open(search) } }
        if (saved.isNotEmpty()) Gap()
        Item(T.filters.saveThisSearch, R.drawable.ic_add, enabled = query.isNotEmpty() || filters.isNotEmpty()) { isNaming = true }
        // parity: search.start
        if (saved.isNotEmpty()) Submenu(T.filters.openSearchWith, R.drawable.ic_star, searches.defaultSearch()?.name ?: T.filters.nothing) {
            Choices(listOf(null to T.filters.nothing) + saved.map { it.name to it.name }, searches.defaultSearch()?.name) { name ->
                core.showErrors { setDefaultSearch(tracker.id, name) }
                searches = known()
            }
        }
        // parity: search.notify
        if (saved.isNotEmpty() && AppSettings.options.notifiesNewChapters && !tracker.isBuiltIn) Submenu(T.filters.notifyAboutNew, R.drawable.ic_notifications) {
            Title(T.filters.notifyAboutNewText)
            saved.forEach { search ->
                Item(search.name, checked = search.notifiesNewSeries) {
                    core.showErrors { setSearchNotifications(tracker.id, search.name, !search.notifiesNewSeries) }
                    searches = known()
                }
            }
        }
        if (saved.isNotEmpty()) Submenu(T.common.remove, R.drawable.ic_delete) {
            saved.forEach { search ->
                Item(search.name, destructive = true) {
                    core.showErrors { removeSavedSearch(tracker.id, search.name) }
                    searches = known()
                }
            }
        }
    }) { show -> ChipBox(saved.any { it.query == query && it.filters == filters }, onClick = show) { Symbol(R.drawable.ic_bookmark, T.filters.savedSearches, size = 16.dp) } }
    if (isNaming) TextPromptDialog(T.filters.saveSearch, button = T.common.save, initial = query, placeholder = T.theme.name, onClosed = { isNaming = false }) { name ->
        core.showErrors { saveSearch(tracker.id, SavedSearch(name.trim(), query, filters)) }
        searches = known()
    }
}

private fun selected(filter: Filter.Select, filters: Filters) = (filters[filter.id] as? FilterValue.Select)?.value ?: filter.options.firstOrNull()?.id
fun nextState(filter: Filter.Select, id: String?) = if (id == null || id == filter.options.firstOrNull()?.id) null else FilterValue.Select(id)

val Filter.id: String
    get() = when (this) {
        is Filter.Text -> id
        is Filter.Select -> id
        is Filter.MultiSelect -> id
        is Filter.Toggle -> id
        is Filter.Range -> id
        is Filter.Note -> text
    }

fun Filters.updated(id: String, value: FilterValue?) = if (value == null) this - id else this + (id to value)
