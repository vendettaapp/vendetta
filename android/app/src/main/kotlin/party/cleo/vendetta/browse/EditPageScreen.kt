package party.cleo.vendetta.browse

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.EditableSection
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RoundAction
import party.cleo.vendetta.design.RowIcon
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

fun AppModel.editableSections(tracker: Tracker, ref: PageRef): List<EditableSection> =
    core.logErrors { editableSections(tracker.id, ref) }.orEmpty()

/** The tracker's pages, from the settings. */
@Composable
fun PagesScreen(tracker: Tracker) {
    val perform = LocalActionHandler.current
    Screen(T.pageEditor.pages) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group {
                tracker.tabs.forEach { tab ->
                    row(hasIcon = true) {
                        FormRowLayout(onClick = { perform.open(Place.Own { EditPageScreen(tracker, tab.page) }) }) {
                            RowIcon(symbol(tab.icon) ?: R.drawable.ic_circle)
                            Text(tab.title, Modifier.weight(1f))
                            Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                        }
                    }
                }
            }
        }
    }
}

/** A hidden part of a page, which comes back with a tap. */
@Composable
fun RowScope.AddPart(title: String, add: () -> Unit) {
    RoundAction(T.common.addNamed(title), R.drawable.ic_add_circle_fill, Color(0xff34c759), true, add)
    Text(title, Modifier.weight(1f).clickable(onClick = add).padding(vertical = 8.dp))
}

/** Which sections a page has and in what order. Each opens for more. */
// parity: page.edit
@Composable
fun EditPageScreen(tracker: Tracker, ref: PageRef) {
    val app = app
    val perform = LocalActionHandler.current
    var error by remember { mutableStateOf<CoreException?>(null) }
    var asks by remember { mutableStateOf(false) }
    /** Why there are no sections to edit. */
    var loadError by remember { mutableStateOf<CoreException?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    val editableSections = remember(app.pageRevision) { app.editableSections(tracker, ref) }
    val (shown, hidden) = editableSections.partition { it.isVisible }
    fun change(work: () -> Unit) {
        try { work() } catch (e: CoreException) { error = e }
        app.pageChanged()
    }
    fun set(sections: List<EditableSection>) = change { app.core.setVisibleSections(tracker.id, ref, sections.map { it.id }) }
    suspend fun load() {
        loadError = failure { app.runInBackground { fetchPage(tracker.id, ref) } }
        if (loadError == null) app.pageChanged()
    }
    LaunchedEffect(Unit) {
        // It may never have been opened.
        if (editableSections.isEmpty()) load()
        isLoading = false
    }
    Screen(ref.title?.let { T.pageEditor.editNamed(it) } ?: T.pageEditor.editPage2) { padding ->
        // The list stays where it is when a row moves up to the others.
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val problem = loadError
            if (editableSections.isEmpty() && problem != null) return@LazyColumn item { ErrorView(problem, compact = true) { load() } }
            if (editableSections.isEmpty()) item { if (isLoading) Spinner(Modifier.padding(top = 60.dp)) }
            else group(T.pageEditor.onThePage, T.pageEditor.whatGoesOnWithoutEnd.takeIf { shown.any { it.isEndless } }) {
                row {
                    Arranged(shown, { it.id }, ::set, { it.isEndless }) { part, handle ->
                        FormRowLayout {
                            RoundAction(T.common.removeNamed(part.title), R.drawable.ic_do_not_disturb_on_fill, palette.destructive, shown.size > 1) { set(shown - part) }
                            Column(Modifier.weight(1f)) {
                                Text(part.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (part.isEmpty) Text(T.library.nothingHereYet, style = Fonts.footnote, color = palette.muted)
                            }
                            RoundAction(T.pageEditor.editNamed(part.title), R.drawable.ic_edit, palette.link, true) { perform.open(Place.Own { SectionScreen(tracker, ref, part) }) }
                            if (part.isEndless) Box(Modifier.size(44.dp)) else Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(part.title), handle.padding(10.dp), 24.dp, palette.muted)
                        }
                    }
                }
            }
            if (hidden.isNotEmpty()) group(T.pageEditor.moreFrom(tracker.site)) {
                hidden.forEach { part ->
                    row(hasIcon = true) {
                        FormRowLayout {
                            AddPart(part.title) { set(shown + part) }
                            if (part.isCustom) RoundAction(T.android.deleteNamed(part.title), R.drawable.ic_delete, palette.destructive, true) { change { app.core.removeSection(tracker.id, ref, part.id) } }
                        }
                    }
                }
            }
            group(footer = T.pageEditor.aSearchSomethingFromAnother) {
                row { ButtonRow(T.pageEditor.addASection) { perform.open(Place.Own { AddSectionScreen(tracker, ref) }) } }
            }
            group { row { ButtonRow(T.pageEditor.resetPage, destructive = true) { asks = true } } }
        }
    }
    if (asks) ConfirmDialog(T.pageEditor.resetThisPage, T.pageEditor.becomes(tracker.site), T.pageEditor.resetPage, onClosed = { asks = false }) {
        change { app.core.resetPage(tracker.id, ref) }
    }
    ErrorDialog(error) { error = null }
}
