package party.cleo.vendetta.browse

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.selected
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Section
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.TextLayout

/** Loads one section, and its next batches while the reader scrolls. */
class SectionModel(val section: Section, private val page: PageRef, private val tracker: String, private val app: AppModel) {
    var content by mutableStateOf(section.component)
        private set
    var error by mutableStateOf<CoreException?>(null)
        private set
    var isLoading by mutableStateOf(false)
        private set
    var cursor by mutableStateOf<String?>(null)
        private set
    /** Why the next batch didn't come. */
    var moreError by mutableStateOf<CoreException?>(null)
        private set
    var selected by mutableStateOf(section.selectors.mapNotNull { s -> (s.selected ?: s.options.firstOrNull()?.id)?.let { s.id to it } }.toMap())
    /** The selection that `content` is an up-to-date answer to, and the one being asked for. */
    private var loaded: Map<String, String>? = null
    private var asking: Map<String, String>? = null

    /** Shows what is already known, then asks the tracker unless that was a moment ago. */
    suspend fun load(force: Boolean = false) {
        val wanted = selected
        if (section.component != null || asking == wanted || (!force && content != null && loaded == wanted)) return
        if (!force) app.core.cachedSection(tracker, page, section.id, wanted)?.let { cached ->
            content = cached.value.component
            cursor = cached.value.cursor
            error = null
            loaded = wanted.takeIf { cached.ageSeconds < 60 }
            if (loaded != null) return
        }
        isLoading = true
        asking = wanted
        val problem = failure {
            val new = app.ask { section(tracker, page, section.id, wanted, null) }
            if (wanted != selected) return@failure
            content = new.component
            cursor = new.cursor
            error = null
            moreError = null
            loaded = wanted
        }
        if (asking == wanted) {
            asking = null
            isLoading = false
        }
        if (wanted == selected && problem != null) error = problem
    }

    suspend fun loadMore() {
        val next = cursor ?: return
        if (isLoading) return
        val wanted = selected
        isLoading = true
        moreError = null
        val problem = failure {
            val new = app.ask { section(tracker, page, section.id, wanted, next) }
            if (wanted != selected || cursor != next) return@failure
            content = content?.appending(new.component)
            cursor = new.cursor.takeIf { it != next }
        }
        if (asking == null) isLoading = false
        if (wanted == selected) moreError = problem
    }
}

fun List<SeriesItem>.joined(more: List<SeriesItem>, name: (SeriesItem) -> Any = { it.id }): List<SeriesItem> {
    val known = mapTo(HashSet(), name)
    return this + more.filter { name(it) !in known }
}
/** What makes it another row in a list of updates. */
private val SeriesItem.release get() = Triple(id, chapter, updatedAt)

/** With the next batch of the same. */
private fun Component.appending(more: Component): Component = when (this) {
    is Component.Series -> if (more !is Component.Series) this else copy(v1.copy(items = v1.items.joined(more.v1.items) { if (v1.layout == SeriesLayout.UPDATES) it.release else it.id }, groups = v1.groups.going(more.v1.groups, { it.title }) { a, b -> a.copy(items = a.items.joined(b.items)) }))
    is Component.Links -> if (more !is Component.Links) this else copy(v1.copy(groups = v1.groups.going(more.v1.groups, { it.title }) { a, b -> a.copy(links = a.links + b.links) }))
    is Component.Collections -> if (more !is Component.Collections) this else copy(v1.copy(items = v1.items + more.v1.items))
    is Component.People -> if (more !is Component.People) this else copy(v1.copy(items = v1.items + more.v1.items))
    is Component.Facts -> if (more !is Component.Facts) this else copy(v1.copy(rows = v1.rows + more.v1.rows))
    is Component.Comments -> if (more !is Component.Comments) this else copy(v1.copy(items = v1.items + more.v1.items))
    is Component.Pictures -> if (more !is Component.Pictures) this else copy(v1.copy(items = v1.items + more.v1.items))
    is Component.Chips, is Component.Header, is Component.Numbers, is Component.Text, is Component.Buttons, is Component.Chapters, is Component.Unsupported -> this
}

/** A day can go on in the next batch. */
private fun <T> List<T>.going(more: List<T>, title: (T) -> String?, join: (T, T) -> T): List<T> {
    val last = lastOrNull() ?: return more
    val first = more.firstOrNull() ?: return this
    return if (title(last) == title(first)) dropLast(1) + join(last, first) + more.drop(1) else this + more
}

/** Rows down the page, which can be covers instead. */
val Component.isSeriesList
    get() = this is Component.Series && v1.groups.isEmpty() && v1.library == null && when (v1.layout) {
        SeriesLayout.COMPACT, SeriesLayout.ROWS, SeriesLayout.RANKING, SeriesLayout.UPDATES -> true
        SeriesLayout.RAIL, SeriesLayout.GRID, SeriesLayout.LARGE, SeriesLayout.FULL, SeriesLayout.FOCUS, SeriesLayout.COLUMNS -> false
    }

val Component.isIntro get() = this is Component.Text && v1.layout == TextLayout.INTRO

/** Parts of the library hide while there is nothing in them. */
fun AppModel.shows(model: SectionModel): Boolean {
    val kind = (model.section.component as? Component.Series)?.v1?.library ?: return true
    return !library?.rail(kind).isNullOrEmpty()
}
