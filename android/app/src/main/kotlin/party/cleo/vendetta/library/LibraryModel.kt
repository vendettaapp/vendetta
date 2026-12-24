package party.cleo.vendetta.library

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.CategoryRule
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.LibraryRailKind
import party.cleo.vendetta.core.SeriesCategory
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingChange

/** One tracker's library: the device's copy, kept in step with the site. */
// parity: library.offline-edits
class LibraryModel(private val tracker: String, private val app: AppModel) {
    private val core get() = app.core
    var entries by mutableStateOf(emptyMap<String, LibraryEntry>())
        private set
    /** The user's own, in their order. Trackers don't know about them. */
    var categories by mutableStateOf(emptyList<SeriesCategory>())
        private set
    var isSyncing by mutableStateOf(false)
        private set
    /** Goes up when entries or categories change. */
    var changes by mutableIntStateOf(0)
        private set
    /** The last edit or download that the tracker refused. */
    var error by mutableStateOf<CoreException?>(null)
    private var rails = emptyMap<LibraryRailKind, List<SeriesItem>>()
    private var fetched = 0L
    /** The id it has in one place, to the one it is listed by. */
    private var others = emptyMap<String, String>()

    init { reload() }

    /** Also by the id it has in another place than the one it is shown from. */
    fun entry(id: String) = entries[id] ?: others[id]?.let(entries::get)

    val waiting get() = entries.values.count { it.pending }

    /** What a library rail shows, each with a line about its progress. */
    fun rail(kind: LibraryRailKind): List<SeriesItem> {
        changes
        return rails[kind].orEmpty()
    }

    fun reload() {
        val found = core.quietly { library(tracker) }.orEmpty()
        others = found.flatMap { entry -> entry.also.map { it to entry.item.id } }.toMap()
        entries = found.associateBy { it.item.id }
        rails = LibraryRailKind.entries.associateWith { core.quietly { libraryRail(tracker, it) }.orEmpty() }
        reloadCategories()
    }
    private fun reloadCategories() {
        categories = core.quietly { categories(tracker) }.orEmpty()
        changes += 1
    }

    fun addCategory(name: String) = arrange { core.addCategory(tracker, name) }
    fun renameCategory(name: String, to: String) = arrange { core.renameCategory(tracker, name, to) }
    fun removeCategory(name: String) = arrange { app.offer(core.removeCategory(tracker, name)) }
    fun setRule(name: String, rule: CategoryRule) = arrange { core.setCategoryRule(tracker, name, rule) }
    fun arrangeCategories(names: List<String>) = arrange { core.arrangeCategories(tracker, names) }
    fun categorize(series: List<String>, category: String, member: Boolean) = arrange { core.categorize(tracker, category, series, member) }
    private fun arrange(work: () -> Unit) {
        try { work() } catch (e: CoreException) { error = e }
        reloadCategories()
    }

    /** Shows the change at once and sends it in the background. */
    fun set(tracking: Tracking?, item: SeriesItem) = set(listOf(item to tracking))
    /** Quietly without offering to take it back, such as in the reader, which covers the offer. */
    fun set(changes: List<Pair<SeriesItem, Tracking?>>, quietly: Boolean = false) {
        try {
            val step = core.changeTracking(tracker, changes.map { (item, tracking) -> TrackingChange(entry(item.id)?.item ?: item, tracking) })
            if (!quietly) app.offer(step)
        } catch (e: CoreException) { error = e }
        edited()
    }

    fun readUpTo(chapter: Chapter, item: SeriesItem) {
        try { core.readUpTo(tracker, item, chapter) } catch (e: CoreException) { error = e }
        edited()
        app.historyChanged()
    }
    /** After the core changed entries. */
    fun edited() {
        reload()
        app.scope.launch { sync(fetch = false, quiet = true) }
    }

    /** Downloads the library unless that was a moment ago. */
    suspend fun refresh(force: Boolean = false) {
        if (!force && System.currentTimeMillis() - fetched < 300_000) return
        // Not tied to the screen that asked, so leaving it doesn't stop this halfway.
        app.scope.async { sync(fetch = true, quiet = !force) }.await()
    }

    private suspend fun sync(fetch: Boolean, quiet: Boolean) {
        if (fetch) isSyncing = true
        val problem = failure {
            app.ask { sync(tracker, fetch) }
            if (fetch) {
                fetched = System.currentTimeMillis()
                app.downloads.keepReady(tracker)
            }
        }
        if (fetch) isSyncing = false
        when (problem) {
            null -> {}
            is CoreException.LoginRequired -> if (app.loginEnded(tracker)) error = problem
            // Edits simply wait for a connection.
            is CoreException.Network, is CoreException.RateLimited -> if (!quiet) error = problem
            is CoreException.Http, is CoreException.Challenge, is CoreException.Plugin, is CoreException.MissingPermission,
            is CoreException.Cancelled, is CoreException.Incompatible, is CoreException.Internal -> error = problem
        }
        reload()
    }
}
