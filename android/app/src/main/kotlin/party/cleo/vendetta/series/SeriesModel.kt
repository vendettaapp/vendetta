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
import party.cleo.vendetta.browse.SectionModel
import party.cleo.vendetta.core.ActionButton
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.SeriesInfo
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesPage
import party.cleo.vendetta.core.Tracker

class SeriesModel(private val tracker: Tracker, private val id: String, val preview: SeriesItem?, private val app: AppModel) {
    var info by mutableStateOf<SeriesInfo?>(null)
        private set
    var shown by mutableStateOf<SeriesPage?>(null)
        private set
    var sections by mutableStateOf(emptyList<SectionModel>())
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var tab by mutableStateOf("")
    val sources = SourceLinks(tracker.id, id, app)
    var chapters by mutableStateOf<ChapterListModel?>(null)
        private set

    suspend fun load(force: Boolean = false) {
        if (!force && shown == null) app.core.cachedSeries(tracker.id, id)?.let { cached ->
            show(cached.value)
            if (cached.ageSeconds < 60) return
        }
        val problem = failure {
            show(app.ask { series(tracker.id, id) })
            error = null
        }
        if (shown == null) error = problem
        if (force) chapters?.load(force = true)
    }

    private var covers = app.covers
    private var links = app.links
    private var generation = app.generation
    /** After the reader picked another cover or source, or a setting that can change what is on the page, such as comments. */
    suspend fun refresh() {
        val isChanged = generation != app.generation
        if (!isChanged && covers == app.covers && links == app.links) return
        val isRelinked = links != app.links
        covers = app.covers
        links = app.links
        generation = app.generation
        app.core.cachedSeries(tracker.id, id)?.let { show(it.value, again = isChanged) }
        if (isChanged) chapters?.showAgain()
        if (isRelinked) {
            sources.reload()
            // Trackers without chapter lists show the one of the source.
            chapters?.load(force = true)
        }
    }

    private fun show(new: SeriesPage, again: Boolean = false) {
        info = new.info
        chapters?.update(item(new.info), new.info)
        if (!again && shown?.page == new.page) return
        shown = new
        // What didn't change doesn't load again.
        val known = if (again) emptyMap() else sections.associateBy { it.section.id }
        sections = new.page.sections.map { section -> known[section.id]?.takeIf { it.section == section } ?: SectionModel(section, PageRef("series", null, emptyMap()), tracker.id, app) }
        val list = sections.firstNotNullOfOrNull { (it.content as? Component.Chapters)?.v1 }
        if (list != null && list.languages != chapters?.languages) chapters = ChapterListModel(tracker.id, item(new.info), new.info, list.languages, sources, app)
        // The next one is likely to be the same.
        kept.edit { putBoolean("numbers ${tracker.id}", sections.any { it.section.tab == null && it.content is Component.Numbers }) }
        if (new.page.tabs.none { it.id == tab }) tab = new.page.tabs.firstOrNull()?.id.orEmpty()
    }

    private val kept get() = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)
    /** Whether the last page of this tracker had numbers above its tabs. Nothing before the first one. */
    val hadNumbers get() = "numbers ${tracker.id}".let { if (kept.contains(it)) kept.getBoolean(it, false) else null }

    /** The series as the library would store it. */
    fun item(info: SeriesInfo) = SeriesItem(
        info.id, info.title, null, info.altTitles, info.cover, preview?.subtitle, null, emptyList(), emptyList(), emptyList(), info.genres, info.latestChapter, emptyList(), null,
        preview?.kind, preview?.status, preview?.score, null, null, null, null, info.mature, null, preview?.facets.orEmpty(),
    )

    /** The tracker's own, such as its website and sharing. */
    val buttons: List<ActionButton> get() = sections.filter { it.section.tab == null }.flatMap { (it.content as? Component.Buttons)?.v1?.buttons.orEmpty() }
}
