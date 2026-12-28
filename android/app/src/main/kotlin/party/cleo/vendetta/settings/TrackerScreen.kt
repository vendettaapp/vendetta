package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.library.rememberSignIn

/** One tracker: the signed-in account, its own settings, and signing out. `row` is a setting to show right away. */
// parity: trackers.page
@Composable
fun TrackerScreen(id: String, row: String?, done: () -> Unit) {
    val app = app
    val back = LocalBack.current
    // Stays there while the settings close.
    val isOther = remember { id != app.tracker.id }
    var isRemoving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val tracker = app.trackers.firstOrNull { it.id == id } ?: return LaunchedEffect(Unit) { back() }
    FormScreen(tracker.name, FormKind.Page(SettingsPage.TRACKER, tracker.id), row, first = {
        if (isOther) group(footer = T.trackers.comeFrom(tracker.name)) {
            row {
                ButtonRow(T.trackers.use(tracker.name)) {
                    app.select(tracker)
                    app.scope.launch {
                        // The other one is there before the settings slide away from it.
                        delay(100)
                        done()
                    }
                }
            }
        }
        if (tracker.canLogin) account(tracker, app) { error = it }
    }) {
        group(footer = tracker.description) { row { ValueRow(T.trackers.version, tracker.version) } }
        if (!tracker.isBuiltIn) group { row { ButtonRow(T.common.removeNamed(tracker.name), destructive = true) { isRemoving = true } } }
    }
    if (isRemoving) RemoveTracker(tracker, { error = it }) { isRemoving = false }
    ErrorDialog(error) { error = null }
}

private fun LazyListScope.account(tracker: Tracker, app: AppModel, failed: (CoreException) -> Unit) = group(T.library.account) {
    val account = tracker.account
    if (account == null) {
        row {
            val signIn = rememberSignIn(tracker)
            ButtonRow(T.signIn.title(tracker.name), enabled = !signIn.isBusy, trailing = { if (signIn.isBusy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }, onClick = signIn::start)
        }
        return@group
    }
    row {
        FormRowLayout {
            RemoteImage(account.avatar, Modifier.size(40.dp).clip(CircleShape), icon = R.drawable.ic_person_fill)
            Text(account.name, style = Fonts.headline)
        }
    }
    row {
        var asks by remember { mutableStateOf(false) }
        val waiting = remember(asks) { app.core.logErrors { pendingChangeCount(tracker.id) }?.toInt() ?: 0 }
        ButtonRow(T.library.signOut, destructive = true) { asks = true }
        if (asks) ConfirmDialog(T.signIn.outQuestion(tracker.name), if (waiting == 0) T.signIn.libraryStays(tracker.name) else T.signIn.changesLost(count = waiting, tracker = tracker.name), T.library.signOut, onClosed = { asks = false }) {
            app.scope.launch { failure { app.signOut(tracker) }?.let(failed) }
        }
    }
}
