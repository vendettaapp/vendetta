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
    private var loadedAt: Long? = null
    private var refreshError by mutableStateOf<Pair<CoreException, Long?>?>(null)
    /** Why what shows couldn't be made new, and when it came. */
    val outdatedContent get() = refreshError ?: sections.firstOrNull { it.content != null && it.error != null }?.let { section -> section.error?.let { it to section.loadedAt } }
    private var revision = app.contentRevision

    suspend fun load(force: Boolean = false) {
        // Coming back to a page, everything should be as it was.
        if (revision != app.contentRevision) {
            revision = app.contentRevision
            page = null
            sections = emptyList()
            error = null
            refreshError = null
            loadedAt = null
        }
        if (page == null) app.core.cachedPage(tracker.id, ref)?.let {
            loadedAt = System.currentTimeMillis() - it.ageSeconds.toLong() * 1000
            show(it.value)
        }
        val problem = failure {
            val new = app.runInBackground { fetchPage(tracker.id, ref) }
            error = null
            refreshError = null
            loadedAt = System.currentTimeMillis()
            if (new != page) show(new)
        }
        if (page == null) error = problem else if (problem != null) refreshError = problem to loadedAt
        if (force) coroutineScope { sections.filter { it.content != null || it.error != null }.map { async { it.load(true) } }.awaitAll() }
    }

    /** After the user changed it. */
    fun applyLayout() {
        if (page != null) app.core.cachedPage(tracker.id, ref)?.let { if (it.value != page) show(it.value) }
    }

    private fun show(new: Page) {
        page = new
        // What only moved doesn't load again.
        val known = sections.associateBy { it.section.id }
        sections = new.sections.map { section -> known[section.id]?.takeIf { it.section == section } ?: SectionModel(section, ref, tracker.id, app) }
    }
}
