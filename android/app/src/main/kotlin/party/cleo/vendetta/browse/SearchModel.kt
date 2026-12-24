package party.cleo.vendetta.browse

import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.settings.AppSettings

// parity: search.query, sources.search
class SearchModel(private val tracker: Tracker, private val app: AppModel, query: String, filters: Map<String, FilterValue>) {
    var query by mutableStateOf(query)
    var filters by mutableStateOf(filters)
    var items by mutableStateOf(emptyList<SeriesItem>())
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var isLoading by mutableStateOf(false)
        private set
    var hasLoaded by mutableStateOf(false)
        private set
    var cursor by mutableStateOf<String?>(null)
        private set
    /** Why the next batch didn't come. */
    var moreError by mutableStateOf<CoreException?>(null)
        private set
    var available by mutableStateOf(emptyList<Filter>())
        private set
    /** Such as which sources couldn't be searched. */
    var notes by mutableStateOf(emptyList<String>())
        private set
    private var latest = 0
    private var filterLoads = 0
    /** What `items` answer to, so that coming back doesn't ask again. */
    private var shown: Request? = null

    data class Request(val query: String, val filters: Map<String, FilterValue>, val generation: Int, val hidesLibrary: Boolean)
    val request get() = Request(query, filters, app.generation, AppSettings.options.hidesLibrary)

    /** What decides which filters there are. */
    val leading get() = tracker.leadingFilter?.let { filters[it] }
    fun change(new: Map<String, FilterValue>) {
        val before = leading
        filters = new
        // The others belong to what was chosen before.
        if (leading != before) filters = new.filterKeys { it == tracker.leadingFilter }
    }

    suspend fun loadFilters(filters: Map<String, FilterValue> = this.filters) {
        filterLoads += 1
        val mine = filterLoads
        failure {
            val found = app.ask { searchFilters(tracker.id, filters) }
            if (mine == filterLoads) available = found
        }?.let { Logbook.add("no search filters: ${it.detail}") }
    }

    suspend fun search() {
        val wanted = request
        if (wanted == shown) return
        // Wait for a pause in typing.
        if (hasLoaded) delay(300)
        latest += 1
        val mine = latest
        isLoading = true
        try {
            val problem = failure {
                val found = app.ask { search(tracker.id, wanted.query, wanted.filters, null) }
                if (mine != latest) return@failure
                items = found.items
                notes = listOfNotNull(found.note)
                cursor = found.cursor
                moreError = null
                hasLoaded = true
                shown = wanted
            }
            if (mine != latest) return
            error = problem
            if (problem != null) {
                items = emptyList()
                notes = emptyList()
                cursor = null
            }
        } finally {
            if (mine == latest) isLoading = false
        }
        // They may have failed to load while there was no connection.
        if (error == null && available.isEmpty()) loadFilters()
    }

    suspend fun more() {
        val next = cursor ?: return
        if (isLoading) return
        latest += 1
        val mine = latest
        isLoading = true
        moreError = null
        val problem = failure {
            val found = app.ask { search(tracker.id, query, filters, next) }
            if (mine != latest) return@failure
            items = items.joined(found.items)
            notes = notes + listOfNotNull(found.note)
            cursor = found.cursor.takeIf { it != next }
        }
        if (mine != latest) return
        isLoading = false
        moreError = problem
    }
}
