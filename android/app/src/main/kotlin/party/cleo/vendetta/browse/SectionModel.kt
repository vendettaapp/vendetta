package party.cleo.vendetta.browse

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.selected
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LatestLoad
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Section
import party.cleo.vendetta.core.SectionContent
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.TextLayout

/** Loads one section, and its next batches while the user scrolls. */
class SectionModel(val section: Section, private val page: PageRef, private val tracker: String, private val app: AppModel) {
    var content by mutableStateOf(section.component)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    private val latestLoad = LatestLoad()
    val isLoading get() = latestLoad.isLoading
    /** When `content` came. */
    var loadedAt: Long? = null
        private set
    var cursor by mutableStateOf<String?>(null)
        private set
    /** What the settings hide of this list. */
    var hidden by mutableStateOf(emptyList<SeriesItem>())
        private set
    /** Why the next batch didn't come. */
    var moreError by mutableStateOf<CoreException?>(null)
        private set
    var selected by mutableStateOf(section.selectors.mapNotNull { s -> (s.selected ?: s.options.firstOrNull()?.id)?.let { s.id to it } }.toMap())
    /** The selection that `content` is an up-to-date answer to, and the one that is asked for while it loads. */
    private var freshSelection: Map<String, String>? = null
    private var requestedSelection: Map<String, String>? = null

    /** Shows what is already known, then asks the tracker unless that was a moment ago. */
    suspend fun load(force: Boolean = false) {
        val wanted = selected
        if (section.component != null || (isLoading && requestedSelection == wanted) || (!force && content != null && freshSelection == wanted)) return
        if (!force) app.core.cachedSection(tracker, page, section.id, wanted)?.let { cached ->
            content = cached.value.component
            loadedAt = System.currentTimeMillis() - cached.ageSeconds.toLong() * 1000
            cursor = cached.value.cursor
            hidden = cached.value.hidden
            error = null
            freshSelection = wanted.takeIf { cached.isFresh }
            if (freshSelection != null) return
        }
        requestedSelection = wanted
        latestLoad.run { isLatest ->
            val problem = failure {
                val new = app.runInBackground { fetchSection(tracker, page, section.id, wanted, null) }
                if (!isLatest() || wanted != selected) return@failure
                content = new.component
                loadedAt = System.currentTimeMillis()
                cursor = new.cursor
                hidden = new.hidden
                error = null
                moreError = null
                freshSelection = wanted
            }
            if (isLatest() && wanted == selected && problem != null) error = problem
        }
    }

    suspend fun loadMore() {
        val shown = SectionContent(content ?: return, cursor ?: return, hidden)
        if (isLoading) return
        val wanted = selected
        requestedSelection = null
        moreError = null
        latestLoad.run { isLatest ->
            val problem = failure {
                val new = app.runInBackground { fetchMoreSectionItems(tracker, page, section.id, wanted, shown) }
                if (!isLatest() || wanted != selected || cursor != shown.cursor) return@failure
                content = new.component
                cursor = new.cursor
                hidden = new.hidden
            }
            if (isLatest() && wanted == selected) moreError = problem
        }
    }
}

/** Rows down the page, which can be covers instead. */
val Component.isSeriesList
    get() = this is Component.Series && v1.groups.isEmpty() && v1.library == null && when (v1.layout) {
        SeriesLayout.COMPACT, SeriesLayout.ROWS, SeriesLayout.RANKING, SeriesLayout.UPDATES -> true
        SeriesLayout.RAIL, SeriesLayout.GRID, SeriesLayout.LARGE, SeriesLayout.FULL, SeriesLayout.FOCUS, SeriesLayout.COLUMNS -> false
    }

val Component.isIntro get() = this is Component.Text && v1.layout == TextLayout.INTRO

/** The only thing on a page that is empty otherwise. */
val Component.isPageText get() = this is Component.Text && v1.layout == TextLayout.PAGE

/** Parts of the library hide while there is nothing in them, and people when there are none, or until it is known that there are. */
fun AppModel.shows(model: SectionModel): Boolean {
    val content = model.content ?: model.section.placeholder.takeIf { model.error == null }
    if ((content as? Component.People)?.v1?.items?.isEmpty() == true) return false
    val kind = (model.section.component as? Component.Series)?.v1?.library ?: return true
    return !library?.rail(kind).isNullOrEmpty()
}
