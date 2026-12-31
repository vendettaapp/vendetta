package party.cleo.vendetta.series

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.browse.SectionModel
import party.cleo.vendetta.core.ActionButton
import party.cleo.vendetta.core.AutoDownload
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.CustomLink
import party.cleo.vendetta.core.GoneSeries
import party.cleo.vendetta.core.OtherTracker
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesOptions
import party.cleo.vendetta.core.SeriesPage
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.settings.AppSettings

class SeriesModel(private val tracker: Tracker, val id: String, val preview: SeriesItem?, private val app: AppModel) {
    var info by mutableStateOf<SeriesInfo?>(null)
        private set
    /** The series as the library would store it. */
    var item by mutableStateOf<SeriesItem?>(null)
        private set
    var page by mutableStateOf<SeriesPage?>(null)
        private set
    var sections by mutableStateOf(emptyList<SectionModel>())
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var tab by mutableStateOf("")
    val sources = SourceLinks(tracker.id, id, app)
    var chapters by mutableStateOf<ChapterListModel?>(null)
        private set
    /** Where else it could be tracked. */
    var linkedTrackers by mutableStateOf(emptyList<OtherTracker>())
        private set
    /** Trackers that lost it, until the user decided about it. */
    var goneFrom by mutableStateOf(emptyList<GoneSeries>())
        private set
    var options by mutableStateOf(SeriesOptions(isPrivate = false, isMuted = false, autoDownload = AutoDownload.DEFAULT))
        private set

    /** What the library and everything else on this device calls it. An address can have another name for it. */
    val key get() = info?.id ?: preview?.id ?: id

    init { reload() }

    suspend fun load(force: Boolean = false) {
        if (!force && page == null) app.core.cachedSeries(tracker.id, id)?.let { cached ->
            show(cached.value)
            if (cached.isFresh) return
        }
        val problem = failure {
            show(app.runInBackground { fetchSeries(tracker.id, id) })
            error = null
        }
        if (page == null) error = problem
        if (force) chapters?.load(force = true)
    }

    fun markVisited() { app.core.logErrors { markSeriesVisited(tracker.id, key) } }

    /** What this device keeps about it. */
    fun reload() {
        sources.reload(key)
        linkedTrackers = app.core.logErrors { otherTrackers(tracker.id, key) }.orEmpty()
        goneFrom = app.core.logErrors { trackersWithout(tracker.id, key) }.orEmpty()
        app.core.logErrors { seriesOptions(tracker.id, key) }?.let { options = it }
    }

    private data class LoadedState(val covers: Int, val links: Int, val generation: Int, val ownLinks: List<CustomLink>, val trackers: List<Tracker>, val pageRevision: Int)
    private fun currentState() = LoadedState(app.coverRevision, app.linkRevision, app.contentRevision, AppSettings.options.customLinks, app.trackers, app.pageRevision)
    private var loadedState = currentState()
    /** After the user picked another cover, source or link of their own, other parts of the page, or a setting that can change what is on the page, such as comments. */
    suspend fun refresh() {
        val old = loadedState
        loadedState = currentState()
        if (old == loadedState) return
        val isChanged = old.generation != loadedState.generation
        if (old.links != loadedState.links || old.trackers != loadedState.trackers) reload()
        app.core.cachedSeries(tracker.id, id)?.let { show(it.value, again = isChanged) }
        // The links also count as changed after Undo, and the undone number of a chapter mustn't stay until the chapters are fetched, or offline.
        if (isChanged || old.links != loadedState.links) chapters?.reloadCached()
        // Trackers without chapter lists show the one of the source.
        if (old.links != loadedState.links) chapters?.load(force = true)
    }

    private fun show(new: SeriesPage, again: Boolean = false) {
        val (old, item) = key to new.info.item(preview)
        info = new.info
        this.item = item
        if (key != old) reload()
        chapters?.update(item, new.info)
        if (!again && page?.page == new.page) return
        page = new
        // What didn't change doesn't load again.
        val known = if (again) emptyMap() else sections.associateBy { it.section.id }
        sections = new.page.sections.map { section -> known[section.id]?.takeIf { it.section == section } ?: SectionModel(section, PageRef("series", null, emptyMap()), tracker.id, app) }
        val list = sections.firstNotNullOfOrNull { (it.content as? Component.Chapters)?.v1 }
        if (list != null && list.languages != chapters?.languages) chapters = ChapterListModel(tracker.id, item, new.info, list.languages, sources, app)
        // The next one is likely to be the same.
        preferences.edit { putBoolean("numbers ${tracker.id}", sections.any { it.section.tab == null && it.content is Component.Numbers }) }
        if (new.page.tabs.none { it.id == tab }) tab = new.page.tabs.firstOrNull()?.id.orEmpty()
    }

    private val preferences get() = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)
    /** Whether the last page of this tracker had numbers above its tabs. Nothing before the first one. */
    val hadStatistics get() = "numbers ${tracker.id}".let { if (preferences.contains(it)) preferences.getBoolean(it, false) else null }

    /** The tracker's own, such as its website and sharing. */
    val buttons: List<ActionButton> get() = sections.filter { it.section.tab == null }.flatMap { (it.content as? Component.Buttons)?.v1?.buttons.orEmpty() }

    fun updateOptions(new: SeriesOptions) {
        val old = options
        app.core.showErrors { setSeriesOptions(tracker.id, key, new) } ?: return
        options = new
        if (new.autoDownload != old.autoDownload) app.downloads.queueAutoDownloads(tracker.id)
        if (new.title != old.title) app.coversChanged()
        // What stands outside of the app, too.
        if (new.isPrivate != old.isPrivate) app.historyChanged()
    }
    fun resolveGone(gone: GoneSeries, bringsBack: Boolean) {
        app.offerUndo(app.core.showErrors { resolveRemovedSeries(gone.tracker, listOf(gone.series), bringsBack) })
        app.librariesChanged()
        reload()
    }
    fun dismissMatch(other: OtherTracker) {
        app.core.showErrors { dismissTrackerMatch(tracker.id, key, other.id) }
        reload()
    }
    fun cancelReread() {
        app.offerUndo(app.core.showErrors { stopRereading(tracker.id, key) } ?: return)
        app.librariesChanged()
        app.historyChanged()
    }
}
