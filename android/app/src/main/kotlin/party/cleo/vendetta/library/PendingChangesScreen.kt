package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.rememberFromCore
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.PendingChange
import party.cleo.vendetta.core.SendProgress
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** Changes that the tracker doesn't have yet, and what keeps them here. */
// parity: library.waiting
@Composable
fun PendingChangesScreen(tracker: Tracker, library: LibraryModel) {
    val app = app
    val back = LocalBack.current
    val changes = rememberFromCore(library.revision) { pendingChanges(tracker.id) }
    var discarding by remember { mutableStateOf<PendingChange?>(null) }
    var isTrying by remember { mutableStateOf(false) }
    LaunchedEffect(changes) { if (changes?.isEmpty() == true) back() }
    Screen(T.library.waiting) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.library.waitingText) {
                row {
                    ButtonRow(T.library.tryAgain, enabled = !isTrying) {
                        app.scope.launch {
                            isTrying = true
                            library.refresh(force = true)
                            isTrying = false
                        }
                    }
                }
            }
            if (!changes.isNullOrEmpty()) group { changes.forEach { row { ChangeRow(it) { discarding = it } } } }
        }
    }
    discarding?.let { change ->
        ConfirmDialog(T.library.discardQuestion(change.trackerName), change.text, T.library.discardChange, onClosed = { discarding = null }) {
            app.core.showErrors { discardPendingChange(change.tracker, change.series) }
            app.librariesChanged()
            // One that comes back into the library needs its details again.
            app.scope.launch { library.refresh() }
        }
    }
}

@Composable
private fun ChangeRow(change: PendingChange, open: () -> Unit) = FormRowLayout(onClick = open) {
    Cover(change.cover, Sizes.cover)
    Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
        Text(change.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(change.text, style = Fonts.footnote, color = palette.muted)
        change.reason?.let { Text("${change.trackerName}: $it", style = Fonts.footnote, color = palette.muted) }
    }
}

/** How far many changes have been sent, such as after an import. */
// parity: library.sending
@Composable
fun SendProgressBar(progress: SendProgress, modifier: Modifier = Modifier) =
    LinearProgressIndicator({ progress.sent.toFloat() / progress.total.toFloat() }, modifier.fillMaxWidth(), palette.primary, palette.fill, gapSize = 0.dp, drawStopIndicator = {})

/** The progress for all trackers, for as long as it is shown. */
@Composable
fun rememberSendProgress(): SendProgress? {
    val app = app
    var progress by remember { mutableStateOf<SendProgress?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            failure { progress = app.runInBackground { sendProgress(null) } }?.log()
            delay(3.seconds)
        }
    }
    return progress
}
