package party.cleo.vendetta.browse

import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.rememberScrollToTopListState
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.components.LayoutMenu
import party.cleo.vendetta.components.rememberChoice
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.core.Component
import party.cleo.vendetta.core.HeadingLook
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.OutdatedNotice
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.TrackerButton

@Composable
fun PageScreen(tracker: Tracker, ref: PageRef, isRoot: Boolean = false, /** Instead of what the tracker calls it. */ name: String? = null, /** In a sheet of its own. */ close: (() -> Unit)? = null) {
    val app = app
    val model = kept("page") { PageModel(ref, tracker, app) }
    LaunchedEffect(app.contentRevision) { app.scope.launch { model.load() } }
    LaunchedEffect(app.pageRevision) { model.applyLayout() }
    val perform = LocalActionHandler.current
    val editing = remember(perform) { if (isRoot) PageEditing(tracker, ref, { perform.open(Place.Own { EditPageScreen(tracker, ref) }) }) { part -> perform.open(Place.Own { SectionScreen(tracker, ref, part) }) } else null }
    // Pages that are one list, maybe below what it is about, not ones that also have one.
    val only = model.sections.filterNot { it.section.placeholder?.isIntro == true }.singleOrNull()
    val isList = only != null && (only.content ?: only.section.placeholder)?.isSeriesList == true
    var showsCovers by rememberChoice("covers ${tracker.id} ${ref.id}")
    val look = rememberListStyle(isList && showsCovers)
    Screen(
        name ?: model.page?.title ?: ref.title ?: tracker.name, isRoot, isFull = true,
        leading = { if (isRoot) TrackerButton(tracker) else if (close == null) BackButton() },
        actions = {
            if (close != null) BarTextButton(T.common.done, onClick = close)
            val isArrangeable = remember(model.page) { model.page != null && app.core.canEditPage(tracker.id, ref) }
            if (editing != null && isArrangeable) BarIconButton(T.page.editPage, R.drawable.ic_tune, onClick = editing.open)
            if (model.page?.follow != null) FollowButton(tracker, ref)
            if (isList) LayoutMenu(showsCovers, { showsCovers = it }) {
                // parity: page.pin
                val pin = remember(model.page, app.pageRevision) { app.core.logErrors { listPin(tracker.id, ref) } }
                if (pin != null) {
                    Gap()
                    Item(T.page.showOn(pin.pageTitle), R.drawable.ic_keep, checked = pin.isPinned) {
                        app.core.showErrors { setListPinned(tracker.id, ref, !pin.isPinned) }
                        app.pageChanged()
                    }
                }
                HiddenItem(only.hidden)
            }
        },
        refresh = { model.load(force = true) },
    ) { padding ->
        CompositionLocalProvider(LocalPageEditing provides editing) {
            val shown = model.sections.filter(app::shows)
            val outdated = model.outdatedContent.takeIf { model.error == null }
            val list = rememberScrollToTopListState((outdated != null) to shown.firstOrNull()?.section?.id)
            val focus = LocalFocusManager.current
            // The keyboard is in the way of what is looked at.
            LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) focus.clearFocus() } }
            // Strips continue the colored bar, everything else keeps away from it.
            val top = if (!isRoot || palette.bar == null) 8.dp else if (palette.style.heading == HeadingLook.STRIP && shown.firstOrNull()?.section?.title != null) 0.dp else 16.dp
            // Only says something, maybe with buttons below. This goes in the middle of the screen.
            // parity: page.centered
            val isMessage = model.error == null && shown.firstOrNull()?.section?.component?.isPageText == true && shown.drop(1).all { it.section.component is Component.Buttons }
            LazyColumn(
                Modifier.fillMaxSize(), list, contentPadding = padding + if (isMessage) PaddingValues(bottom = 48.dp) else PaddingValues(top = if (outdated == null) top else 0.dp, bottom = 8.dp),
                verticalArrangement = if (isMessage) Arrangement.Center else Arrangement.Top,
            ) {
                val error = model.error
                if (error != null) item { ErrorView(error, Modifier.padding(top = 120.dp)) { model.load() } }
                else {
                    if (outdated != null) item("old") { OutdatedNotice(outdated.first, outdated.second) { model.load(force = true) } }
                    sections(model.sections, look, app, gap = if (isMessage) 0.dp else null)
                }
            }
        }
    }
}

/** On the page of an author. */
// parity: page.follow
@Composable
private fun FollowButton(tracker: Tracker, ref: PageRef) {
    val core = app.core
    var isFollowed by remember(tracker.id, ref) { mutableStateOf(core.logErrors { isFollowing(tracker.id, ref) } ?: false) }
    BarTextButton(if (isFollowed) T.page.following else T.page.follow) {
        if (core.showErrors { setFollowing(tracker.id, ref, !isFollowed) } != null) isFollowed = !isFollowed
    }
}
