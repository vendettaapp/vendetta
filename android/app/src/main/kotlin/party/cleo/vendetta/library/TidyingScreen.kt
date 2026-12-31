package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.LikelyDuplicate
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.TidyingSuggestions
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackingChange
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.pressable

/** Series that are in the library twice, and those whose status is probably out of date. */
// parity: library.tidying, library.duplicates
@Composable
fun TidyingScreen(tracker: Tracker, library: LibraryModel) {
    val app = app
    val perform = LocalActionHandler.current
    val scope = rememberCoroutineScope()
    var suggestions by remember { mutableStateOf<TidyingSuggestions?>(null) }
    var asked by remember { mutableStateOf<LikelyDuplicate?>(null) }
    var isJoining by remember { mutableStateOf(false) }
    // One backup is enough for a visit.
    var hasBackup by remember { mutableStateOf(false) }
    suspend fun load() { app.runInBackground { logErrors { tidyingSuggestions(tracker.id) } }?.let { suggestions = it } }
    fun set(changes: List<TrackingChange>) = library.set(changes.map { it.item to it.tracking })
    val open = { item: SeriesItem -> perform.series(item) }
    LaunchedEffect(library.revision) { load() }

    Screen(T.tidying.title) { padding ->
        val found = suggestions ?: return@Screen
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (found.duplicates.isEmpty() && found.groups.isEmpty()) {
                return@LazyColumn item { EmptyView(T.tidying.nothing, R.drawable.ic_check_circle, T.tidying.nothingText, Modifier.padding(top = 60.dp)) }
            }
            if (found.duplicates.isNotEmpty()) group(T.tidying.duplicates) {
                found.duplicates.forEach { pair ->
                    row {
                        Suggested(listOf(pair.first, pair.second), open) {
                            BarTextButton(T.tidying.join, !isJoining) { asked = pair }
                            BarTextButton(T.tidying.notTheSame, !isJoining) {
                                app.core.showErrors { dismissDuplicate(pair.first.id, pair.second.id) }
                                scope.launch { load() }
                            }
                        }
                    }
                }
            }
            found.groups.forEach { group ->
                group(group.title, group.text) {
                    group.changes.forEach { change -> row { Suggested(listOf(change.item), open) { BarTextButton(group.button) { set(listOf(change)) } } } }
                    if (group.changes.size > 1) row { ButtonRow(group.buttonForAll) { set(group.changes) } }
                }
            }
        }
    }
    asked?.let { pair ->
        ConfirmDialog(T.tidying.joinQuestion, T.tidying.joinText, T.tidying.join, onClosed = { asked = null }) {
            isJoining = true
            app.scope.launch {
                failure {
                    app.runInBackground { joinDuplicates(pair.first.id, pair.second.id, !hasBackup) }
                    hasBackup = true
                }?.tell()
                isJoining = false
                app.librariesChanged()
                app.linksChanged()
                app.historyChanged()
            }
        }
    }
}

@Composable
private fun Suggested(items: List<SeriesItem>, open: (SeriesItem) -> Unit, buttons: @Composable () -> Unit) = FormRowLayout {
    Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
        items.forEach { item -> SeriesLine(item.cover, item.title, item.subtitle.orEmpty(), Modifier.fillMaxWidth().pressable { open(item) }, item.mature) }
        // Their own padding stays outside, so that the texts begin below the covers.
        Row(Modifier.offset(x = (-12).dp)) { buttons() }
    }
}
