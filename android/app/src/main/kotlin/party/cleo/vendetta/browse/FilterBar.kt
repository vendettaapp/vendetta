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
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SavedSearch
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.chosenFilters
import party.cleo.vendetta.core.withoutFilter
import party.cleo.vendetta.design.AskText
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.reader.name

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
            Menu({ Choices(sort.options.map { it.id to it.title }, selected) { change(filters.with(sort.id, choice(sort, it))) } }) { open ->
                ChipBox(onClick = open) {
                    Symbol(R.drawable.ic_swap_vert, size = 16.dp)
                    Text(sort.options.firstOrNull { it.id == selected }?.title ?: sort.title)
                }
            }
        }
        chosenFilters(available, filters).forEach { entry ->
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
    fun known() = core.quietly { searches(tracker.id) }?.saved.orEmpty()
    var saved by remember { mutableStateOf(known()) }
    var isNaming by remember { mutableStateOf(false) }
    Menu({
        saved.forEach { search -> Item(search.name, R.drawable.ic_search) { open(search) } }
        if (saved.isNotEmpty()) Gap()
        Item(T.filters.saveThisSearch, R.drawable.ic_add, enabled = query.isNotEmpty() || filters.isNotEmpty()) { isNaming = true }
        if (saved.isNotEmpty()) Submenu(T.common.remove, R.drawable.ic_delete) {
            saved.forEach { search ->
                Item(search.name, destructive = true) {
                    core.attempt { removeSavedSearch(tracker.id, search.name) }
                    saved = known()
                }
            }
        }
    }) { show -> ChipBox(saved.any { it.query == query && it.filters == filters }, onClick = show) { Symbol(R.drawable.ic_bookmark, T.filters.savedSearches, size = 16.dp) } }
    if (isNaming) AskText(T.filters.saveSearch, button = T.common.save, initial = query, placeholder = T.theme.name, onClosed = { isNaming = false }) { name ->
        core.attempt { saveSearch(tracker.id, SavedSearch(name.trim(), query, filters)) }
        saved = known()
    }
}

private fun selected(filter: Filter.Select, filters: Filters) = (filters[filter.id] as? FilterValue.Select)?.value ?: filter.options.firstOrNull()?.id
fun choice(filter: Filter.Select, id: String?) = if (id == null || id == filter.options.firstOrNull()?.id) null else FilterValue.Select(id)

val Filter.id: String
    get() = when (this) {
        is Filter.Text -> id
        is Filter.Select -> id
        is Filter.MultiSelect -> id
        is Filter.Toggle -> id
        is Filter.Range -> id
        is Filter.Note -> text
    }

fun Filters.with(id: String, value: FilterValue?) = if (value == null) this - id else this + (id to value)
