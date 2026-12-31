package party.cleo.vendetta.library

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CategoryRule
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FormValue
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.LibraryRailKind
import party.cleo.vendetta.core.RefreshProblem
import party.cleo.vendetta.core.SendProgress
import party.cleo.vendetta.core.SeriesCategory
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingChange
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.settings.AppSettings

/** One tracker's library: the device's copy, kept in step with the site. */
// parity: library.offline-edits
class LibraryModel(val tracker: String, private val app: AppModel) {
    private val core get() = app.core
    var entries by mutableStateOf(emptyMap<String, LibraryEntry>())
        private set
    /** The categories that the user has created, in their order. Trackers don't know about them. */
    var categories by mutableStateOf(emptyList<SeriesCategory>())
        private set
    /** What the tracker doesn't have in the library anymore, although something was done with it here. */
    var removedSeries by mutableStateOf(emptyList<LibraryEntry>())
        private set
    /** What the sources didn't answer for when they were last asked. */
    var refreshProblems by mutableStateOf(emptyList<RefreshProblem>())
        private set
    /** How many syncs are running, because there can be more than one. */
    private var activeSyncCount by mutableIntStateOf(0)
    val isSyncing get() = activeSyncCount > 0
    /** Goes up when entries or categories change. */
    var revision by mutableIntStateOf(0)
        private set
    /** Goes up when the user changes entries by hand. */
    var userEditCount = 0u
        private set
    /** The core tells by it when it may put series that were edited in order. */
    fun startVisit() = ++visitNumber
    private var visitNumber = 0u
    /** False until the library was read. Before that, it isn't known whether it is empty. */
    var isLoaded by mutableStateOf(false)
        private set
    /** Why the device's copy can't be read. What was read of it before stays. */
    var loadError by mutableStateOf<CoreException?>(null)
        private set
    /** The last edit or download that the tracker refused. */
    var actionError by mutableStateOf<CoreException?>(null)
    private var rails = emptyMap<LibraryRailKind, List<SeriesItem>>()
    /** The id it has in one place, to the one it is listed by. */
    private var primaryIds = emptyMap<String, String>()

    init { reload() }

    /** Also by the id it has in another place than the one it is shown from. */
    fun entry(id: String) = entries[id] ?: primaryIds[id]?.let(entries::get)

    /** How many changes the tracker doesn't have yet, as far as they may be shown. */
    var pendingChangeCount by mutableIntStateOf(0)
        private set

    /** Of many changes, how far they have been sent. */
    var sendProgress by mutableStateOf<SendProgress?>(null)
        private set

    /** Counts down while changes are sent. The entries themselves don't have to be loaded for it. */
    suspend fun watchPendingChanges() {
        do {
            failure {
                val (count, progress) = app.runInBackground { pendingChanges(tracker).size to sendProgress(tracker) }
                pendingChangeCount = count
                sendProgress = progress
            }?.let { return }
            delay(3.seconds)
        } while (pendingChangeCount > 0)
    }

    /** What a library rail shows, each with a line about its progress. */
    fun rail(kind: LibraryRailKind): List<SeriesItem> {
        revision
        return rails[kind].orEmpty()
    }

    fun reload() { app.scope.launch { loadEntries() } }
    private var loadNumber = 0
    /** Loads the entries on a background thread. The old ones show until then, and only the last call counts. */
    private suspend fun loadEntries() {
        loadNumber += 1
        val mine = loadNumber
        val failed = failure {
            val (found, rails, removedAndPending) = app.runInBackground {
                Triple(Entries(library(tracker)), LibraryRailKind.entries.associateWith { libraryRail(tracker, it) }, removedSeries(tracker) to pendingChanges(tracker).size)
            }
            val problems = app.runInBackground { refreshProblems(tracker) }
            if (mine == loadNumber) {
                refreshProblems = problems
                removedSeries = removedAndPending.first
                pendingChangeCount = removedAndPending.second
                show(found, rails)
            }
        }
        if (mine != loadNumber) return
        failed?.log()
        loadError = failed
        isLoaded = true
    }
    /** Made in the background, because it takes a while for thousands of series. */
    private class Entries(found: List<LibraryEntry>) {
        val byId = found.associateBy { it.item.id }
        val primaryIds = found.flatMap { entry -> entry.otherIds.map { it to entry.item.id } }.toMap()
    }
    private fun show(found: Entries, rails: Map<LibraryRailKind, List<SeriesItem>>) {
        primaryIds = found.primaryIds
        entries = found.byId
        this.rails = rails
        reloadCategories()
    }
    private fun reloadCategories() {
        core.logErrors { categories(tracker) }?.let { categories = it }
        revision += 1
    }

    fun addCategory(name: String) = editCategories { core.addCategory(tracker, name) }
    fun renameCategory(name: String, to: String) = editCategories { core.renameCategory(tracker, name, to) }
    fun removeCategory(name: String) = editCategories { app.offerUndo(core.removeCategory(tracker, name)) }
    fun setRule(name: String, rule: CategoryRule) = editCategories { core.setCategoryRule(tracker, name, rule) }
    fun changeCategory(name: String, id: String, value: FormValue) {
        editCategories { core.changeCategory(tracker, name, id, value) }
        app.downloads.queueAutoDownloads(tracker)
    }
    fun reorderCategories(names: List<String>) = editCategories { core.reorderCategories(tracker, names) }
    fun setCategoryMembership(series: List<String>, category: String, member: Boolean) = editCategories { core.setCategoryMembership(tracker, category, series, member) }
    // parity: library.pin, library.own-order
    fun isPinned(series: String) = core.logErrors { seriesOptions(tracker, series) }?.isPinned == true
    fun setPinned(series: String, isPinned: Boolean) = editCategories { core.setSeriesPinned(tracker, series, isPinned) }
    fun reorderSeries(series: List<String>) = editCategories { core.reorderLibrary(tracker, series) }
    /** Puts removed series into the library again, or never asks about them again. */
    suspend fun resolveRemovedSeries(series: List<String>, restores: Boolean) {
        failure {
            app.offerUndo(app.runInBackground { resolveRemovedSeries(tracker, series, restores) })
            removedSeries = removedSeries.filter { it.item.id !in series }
        }?.let { actionError = it }
        entriesChanged()
    }
    private fun editCategories(work: () -> Unit) {
        try { work() } catch (e: CoreException) { actionError = e }
        // Filters and the place of new series go by their names.
        AppSettings.reload()
        reloadCategories()
    }

    /** Shows the change at once and sends it in the background. */
    fun set(tracking: Tracking?, item: SeriesItem) {
        val isNew = tracking != null && entry(item.id) == null
        set(listOf(item to tracking))
        // parity: library.new-category
        if (isNew && core.logErrors { shouldAskForCategory(tracker) } == true) app.itemToCategorize = item
    }
    fun set(changes: List<Pair<SeriesItem, Tracking?>>) {
        try {
            app.offerUndo(core.changeTracking(tracker, changes.map { (item, tracking) -> TrackingChange(entry(item.id)?.item ?: item, tracking) }))
            userEditCount += 1u
            show(changes)
        } catch (e: CoreException) { actionError = e }
        entriesChanged()
    }

    /** Changed at once, in case the user taps again before the core's copy is read. */
    private fun show(changes: List<Pair<SeriesItem, Tracking?>>) {
        val now = entries.toMutableMap()
        for ((item, tracking) in changes) {
            val old = entry(item.id) ?: continue
            if (tracking == null) now -= old.item.id else now[old.item.id] = old.copy(tracking = tracking)
        }
        entries = now
    }

    fun readUpTo(chapter: Chapter, item: SeriesItem) {
        try { core.markReadUpTo(tracker, item, chapter) } catch (e: CoreException) { actionError = e }
        entriesChanged()
        app.historyChanged()
    }
    /** After the core changed entries. Without [linksNew], series that are only here stay so for now. */
    fun entriesChanged(linksNew: Boolean = true) {
        reload()
        app.scope.launch { sync(fetch = false, quiet = true, linksNew) }
    }

    /** Downloads the library unless that was a moment ago. */
    suspend fun refresh(force: Boolean = false) {
        if (!force && core.isLibraryFresh(tracker)) return
        // Not tied to the screen that asked, so leaving it doesn't stop this halfway.
        app.scope.async { sync(fetch = true, quiet = !force) }.await()
    }

    private suspend fun sync(fetch: Boolean, quiet: Boolean, linksNew: Boolean = true) {
        if (fetch) activeSyncCount += 1
        val problem = try {
            failure { app.runInBackground { sync(tracker, fetch) } }
        } finally { if (fetch) activeSyncCount -= 1 }
        when {
            problem == null -> {}
            problem is CoreException.LoginRequired -> if (app.handleExpiredLogin(tracker)) actionError = problem
            // Edits simply wait.
            !quiet || !describeError(problem).isTemporary -> actionError = problem
        }
        loadEntries()
        // Also after an error: there may be chapters out that should be here already.
        if (fetch) app.downloads.queueAutoDownloads(tracker)
        // parity: trackers.link-new
        if (problem == null && linksNew) app.scope.launch {
            failure {
                if (!app.runInBackground { linkNewSeries(tracker) }) return@failure
                // A few at a time, so this is no reason to look for more.
                app.librariesChanged(linksNew = false)
                app.linksChanged()
            }
        }
    }
}
