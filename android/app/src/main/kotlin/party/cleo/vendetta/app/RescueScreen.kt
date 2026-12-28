package party.cleo.vendetta.app

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.core.LogSharing
import party.cleo.vendetta.core.localBackupsIn
import party.cleo.vendetta.core.preUpdateLibraryDate
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Themed

/** Instead of the app, when the library can't be opened. Whatever is chosen, the file stays. */
// parity: app.rescue
@Composable
fun RecoveryScreen(reason: String) = Themed(Palette.plain(isDark = isSystemInDarkTheme())) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val copy = remember { localBackupsIn(Demo.folder.path).firstOrNull() }
    val before = remember { preUpdateLibraryDate(Demo.folder.path) }
    var isBusy by remember { mutableStateOf(false) }
    var isRestoring by remember { mutableStateOf(false) }
    var isGoingBack by remember { mutableStateOf(false) }
    var isStarting by remember { mutableStateOf(false) }
    val attempt = { work: suspend () -> Unit ->
        isBusy = true
        scope.launch {
            work()
            isBusy = false
        }
        Unit
    }
    Surface(Modifier.fillMaxSize()) {
        Box(Modifier.safeDrawingPadding(), Alignment.Center) {
            Column(Modifier.verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
                EmptyView(T.app.vendettaCantOpenItsLibrary, R.drawable.ic_error, reason)
                Column(Modifier.widthIn(max = 360.dp).padding(horizontal = 24.dp, vertical = 12.dp), Arrangement.spacedBy(10.dp)) {
                    val wide = Modifier.fillMaxWidth()
                    Pill(if (isBusy) T.page.trying else T.common.tryAgain, wide, prominent = true, enabled = !isBusy, height = 48.dp) { attempt { VendettaApp.context.reopenLibrary() } }
                    if (copy != null) Pill(T.app.restoreLastBackup, wide, enabled = !isBusy, height = 48.dp) { isRestoring = true }
                    if (before != null) Pill(T.app.beforeTheUpdate, wide, enabled = !isBusy, height = 48.dp) { isGoingBack = true }
                    Pill(T.app.shareTheLog, wide, enabled = !isBusy, height = 48.dp) { attempt { Logbook.share(context, LogSharing.PLAIN) } }
                    Pill(T.app.startNew, wide, enabled = !isBusy, height = 48.dp) { isStarting = true }
                }
            }
        }
    }
    if (isRestoring && copy != null) ConfirmDialog(T.app.restoreQuestion(Dates.dateAndTime(copy.createdAt)), T.app.nothingIsDeleted, T.backup.restore, destructive = false, onClosed = { isRestoring = false }) {
        attempt { VendettaApp.context.reopenLibrary(startsFresh = true, copy) }
    }
    if (isGoingBack && before != null) ConfirmDialog(T.app.beforeQuestion(Dates.dateAndTime(before)), T.app.nothingIsDeleted, T.series.open, destructive = false, onClosed = { isGoingBack = false }) {
        attempt { VendettaApp.context.reopenLibrary(restoresPreUpdate = true) }
    }
    if (isStarting) ConfirmDialog(T.app.startNewQuestion, T.app.nothingIsDeleted, T.app.start, destructive = false, onClosed = { isStarting = false }) {
        attempt { VendettaApp.context.reopenLibrary(startsFresh = true) }
    }
}
