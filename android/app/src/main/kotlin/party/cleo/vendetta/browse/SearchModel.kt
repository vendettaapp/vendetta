package party.cleo.vendetta.browse

import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LatestLoad
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.SearchResults
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.WantedCheck
import party.cleo.vendetta.core.searchHint
import party.cleo.vendetta.settings.AppSettings

// parity: search.query, sources.search
class SearchModel(private val tracker: Tracker, private val app: AppModel, query: String, filters: Map<String, FilterValue>) {
    var query by mutableStateOf(query)
    var filters by mutableStateOf(filters)
    var items by mutableStateOf(emptyList<SeriesItem>())
        private set
    /** The results of each source for the items that several sources have. */
    var copies by mutableStateOf(emptyMap<String, List<SeriesItem>>())
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    private val latestLoad = LatestLoad()
    val isLoading get() = latestLoad.isLoading
    var hasLoaded by mutableStateOf(false)
        private set
    var cursor by mutableStateOf<String?>(null)
        private set
    /** Why the next page of results couldn't be loaded. */
    var moreError by mutableStateOf<CoreException?>(null)
        private set
    var available by mutableStateOf(emptyList<Filter>())
        private set
    /** A note about the results, such as which sources couldn't be searched. */
    var notice by mutableStateOf<String?>(null)
        private set
    /** Sources that couldn't be searched before their site's check is passed. */
    var wantedCheck by mutableStateOf<WantedCheck?>(null)
        private set
    /** What the settings hide of what was found. */
    var hidden by mutableStateOf(emptyList<SeriesItem>())
        private set
    private var filterLoadNumber = 0
    /** The request that `items` are the results of, so that coming back doesn't send it again. */
    private var loadedRequest: SearchRequest? = null

    data class SearchRequest(val query: String, val filters: Map<String, FilterValue>, val generation: Int, val hidesLibrary: Boolean)
    val request get() = SearchRequest(query, filters, app.contentRevision, AppSettings.options.hidesLibraryInSearch)

    /** The value of the filter that decides which other filters there are. */
    val leadingFilterValue get() = tracker.leadingFilter?.let { filters[it] }
    fun updateFilters(new: Map<String, FilterValue>) {
        val before = leadingFilterValue
        filters = new
        // The others belong to what was chosen before.
        if (leadingFilterValue != before) removeFilters()
    }
    /** Removes all filters except the one that decides which others there are. */
    fun removeFilters() { filters = filters.filterKeys { it == tracker.leadingFilter } }

    suspend fun loadFilters(filters: Map<String, FilterValue> = this.filters) {
        filterLoadNumber += 1
        val mine = filterLoadNumber
        failure {
            val found = app.runInBackground { fetchSearchFilters(tracker.id, filters) }
            if (mine == filterLoadNumber) available = found
        }?.let { Logbook.add(LogLevel.WARNING, LogArea.TRACKERS, "The filters of the search couldn't be loaded: ${it.logText}") }
    }

    /** What the search field says when only one source is chosen. */
    // parity: search.one-source
    val hint by derivedStateOf { searchHint(tracker.leadingFilter, available, this.filters) }

    /** Searches again after a check, although nothing else has changed. */
    suspend fun retry() {
        loadedRequest = null
        search()
    }
    suspend fun search() {
        val wanted = request
        if (wanted == loadedRequest) return
        // Wait for a pause in typing.
        if (hasLoaded) delay(300)
        latestLoad.run { isLatest ->
            val problem = failure {
                val found = app.runInBackground { search(tracker.id, wanted.query, wanted.filters, null) }
                if (!isLatest()) return@failure
                items = found.items
                copies = found.copies
                notice = found.note
                wantedCheck = found.wantedCheck
                hidden = found.hidden
                cursor = found.cursor
                moreError = null
                hasLoaded = true
                loadedRequest = wanted
            }
            if (!isLatest()) return@run
            error = problem
            if (problem != null) {
                items = emptyList()
                copies = emptyMap()
                notice = null
                wantedCheck = null
                hidden = emptyList()
                cursor = null
            }
        }
        // They may have failed to load while there was no connection.
        if (error == null && available.isEmpty()) loadFilters()
    }

    suspend fun loadMore() {
        val results = SearchResults(items, cursor ?: return, notice, wantedCheck, hidden, copies)
        if (isLoading) return
        moreError = null
        latestLoad.run { isLatest ->
            val problem = failure {
                val found = app.runInBackground { fetchMoreSearchResults(tracker.id, query, filters, results) }
                if (!isLatest()) return@failure
                items = found.items
                copies = found.copies
                notice = found.note
                wantedCheck = found.wantedCheck
                hidden = found.hidden
                cursor = found.cursor
            }
            if (isLatest()) moreError = problem
        }
    }
}
