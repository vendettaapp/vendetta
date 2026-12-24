package party.cleo.vendetta.browse

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Page
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Tracker

/** A page's layout and the models of its sections. */
// parity: app.offline
class PageModel(private val ref: PageRef, private val tracker: Tracker, private val app: AppModel) {
    var page by mutableStateOf<Page?>(null)
        private set
    var sections by mutableStateOf(emptyList<SectionModel>())
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    private var generation = app.generation

    suspend fun load(force: Boolean = false) {
        // Coming back to a page, everything should be as it was.
        if (generation != app.generation) {
            generation = app.generation
            page = null
            sections = emptyList()
            error = null
        }
        if (page == null) app.core.cachedPage(tracker.id, ref)?.let { show(it.value) }
        val problem = failure {
            val new = app.ask { page(tracker.id, ref) }
            error = null
            if (new != page) show(new)
        }
        if (page == null) error = problem
        if (force) coroutineScope { sections.filter { it.content != null || it.error != null }.map { async { it.load(true) } }.awaitAll() }
    }

    /** After the reader changed it. */
    fun rearrange() {
        if (page != null) app.core.cachedPage(tracker.id, ref)?.let { if (it.value != page) show(it.value) }
    }

    private fun show(new: Page) {
        page = new
        // What only moved doesn't load again.
        val known = sections.associateBy { it.section.id }
        sections = new.sections.map { section -> known[section.id]?.takeIf { it.section == section } ?: SectionModel(section, ref, tracker.id, app) }
    }
}
