package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.components.ListStyle
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Styled

// parity: page.sections
fun LazyListScope.sections(
    models: List<SectionModel>, page: ListStyle, app: AppModel, gap: Dp? = null, place: String = "",
    /** Lists only go on by themselves where nothing comes after them. */
    goesOn: Boolean = true, chapters: LazyListScope.() -> Unit = {},
) {
    val (shown, hidden) = models.distinctBy { it.section.id }.partition(app::shows)
    // They show as soon as something is in them.
    hidden.filter { it.section.component == null }.forEach { model ->
        item("$place ${model.section.id} hidden section") { LaunchedEffect(model) { app.scope.launch { model.load() } } }
    }
    shown.forEachIndexed { index, model ->
        val id = "$place ${model.section.id}"
        val look = page.withStyle(model.section.style)
        item("$id title", "header") {
            LaunchedEffect(model, model.selected) { app.scope.launch { model.load() } }
            Column {
                if (index > 0 || gap != null) Spacer(Modifier.height(gap ?: Sizes.sectionGap))
                if (model.section.title != null || model.section.selectors.isNotEmpty()) Styled(look.palette) { SectionHeader(model) }
            }
        }
        val content = model.content
        val error = model.error
        if (content != null) {
            component(content, id, if (model.isLoading && model.cursor == null) look.copy(isOutdated = true) else look, app, chapters)
            model.cursor?.let { cursor ->
                item("$id more") {
                    if (goesOn && index == shown.lastIndex) MoreView(cursor, model.isLoading, model.moreError, app.scope) { model.loadMore() } else Styled(look.palette) { MoreButton(model) }
                }
            }
            if (goesOn && index == shown.lastIndex && model.cursor == null && model.hidden.isNotEmpty()) item("$id hidden") { HiddenButton(model.hidden) }
        } else if (error != null) {
            item("$id error") { ErrorView(error, compact = true) { model.load() } }
        } else {
            model.section.placeholder?.let { placeholder(it, id, look, app) }
        }
    }
}

@Composable
private fun MoreButton(model: SectionModel) {
    val app = app
    val error = model.moreError
    if (error != null) ErrorView(error, compact = true) { model.loadMore() }
    else Pill(if (model.isLoading) T.page.loading else T.page.showMore, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = Sizes.gap), enabled = !model.isLoading, height = 44.dp) { app.scope.launch { model.loadMore() } }
}

/** The end of a list that goes on: loads when it comes into view. */
// parity: page.more
@Composable
fun MoreView(batch: String, isLoading: Boolean, error: CoreException?, scope: CoroutineScope, load: suspend () -> Unit) {
    if (error != null) return ErrorView(error, compact = true, retry = load)
    // While something else loads, the next batch has to wait for it.
    LaunchedEffect(batch, isLoading) { if (!isLoading) scope.launch { load() } }
    Spinner()
}
