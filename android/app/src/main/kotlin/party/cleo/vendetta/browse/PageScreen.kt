package party.cleo.vendetta.browse

import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.rememberTopList
import party.cleo.vendetta.components.LayoutMenu
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.components.rememberLook
import party.cleo.vendetta.core.HeadingLook
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.TrackerButton

@Composable
fun PageScreen(tracker: Tracker, ref: PageRef, isRoot: Boolean = false, /** Instead of what the tracker calls it. */ name: String? = null, /** In a sheet of its own. */ close: (() -> Unit)? = null) {
    val app = app
    val model = kept("page") { PageModel(ref, tracker, app) }
    LaunchedEffect(app.generation) { app.scope.launch { model.load() } }
    LaunchedEffect(app.pageChanges) { model.rearrange() }
    val perform = LocalPerform.current
    val editing = remember(perform) { if (isRoot) EditPage(tracker, ref, { perform.open(Place.Own { EditPageScreen(tracker, ref) }) }) { part -> perform.open(Place.Own { SectionScreen(tracker, ref, part) }) } else null }
    // Pages that are one list, maybe below what it is about, not ones that also have one.
    val only = model.sections.filterNot { it.section.placeholder?.isIntro == true }.singleOrNull()
    val isList = only != null && (only.content ?: only.section.placeholder)?.isSeriesList == true
    var showsCovers by rememberChoice("covers ${tracker.id} ${ref.id}")
    val look = rememberLook(isList && showsCovers)
    Screen(
        name ?: model.page?.title ?: ref.title ?: tracker.name, isRoot,
        leading = { if (isRoot) TrackerButton(tracker) else if (close == null) BackButton() },
        actions = {
            if (close != null) BarButton(T.common.done, onClick = close)
            val isArrangeable = remember(model.page) { model.page != null && app.core.isPageArrangeable(tracker.id, ref) }
            if (editing != null && isArrangeable) IconAction(T.page.editPage, R.drawable.ic_tune, onClick = editing.open)
            if (isList) LayoutMenu(showsCovers, { showsCovers = it })
        },
        refresh = { model.load(force = true) },
    ) { padding ->
        CompositionLocalProvider(LocalEditPage provides editing) {
            val list = rememberTopList()
            val focus = LocalFocusManager.current
            // The keyboard is in the way of what is looked at.
            LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) focus.clearFocus() } }
            val shown = model.sections.filter(app::shows)
            // Strips continue the coloured bar, everything else keeps away from it.
            val top = if (!isRoot || palette.bar == null) 8.dp else if (palette.style.heading == HeadingLook.STRIP && shown.firstOrNull()?.section?.title != null) 0.dp else 16.dp
            LazyColumn(Modifier.fillMaxSize(), list, contentPadding = padding + PaddingValues(top = top, bottom = 8.dp)) {
                val error = model.error
                if (error != null) item { ErrorView(error, Modifier.padding(top = 120.dp)) { model.load() } }
                else sections(shown, look, app)
            }
        }
    }
}
