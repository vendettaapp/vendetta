package party.cleo.vendetta.settings

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SetAsideLibrary
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group

/** What can be done with a library that was set aside. `deleted` closes the page. */
// parity: backup.earlier-libraries
@Composable
fun EarlierLibraryScreen(library: SetAsideLibrary, deleted: () -> Unit) {
    val app = app
    val files = LocalContext.current.contentResolver
    val date = Dates.dateAndTime(library.setAsideAt, isShort = true)
    var isWorking by remember { mutableStateOf(false) }
    var confirmsDeletion by remember { mutableStateOf(false) }
    var report by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun attempt(work: suspend () -> Unit) {
        isWorking = true
        app.scope.launch {
            error = failure(work)
            isWorking = false
        }
    }
    val type = if (library.isReadable) BackupFolder.TYPE else "application/octet-stream"
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(type)) { address ->
        if (address != null) attempt {
            val file = app.runInBackground { exportSetAsideLibrary(library.setAsideAt) }
            withContext(Dispatchers.IO) { files.write(address, file) }
            report = T.backup.theLibraryWasSaved
        }
    }
    // It closes itself after a deletion, so nothing else may close it before.
    val back = LocalBack.current
    BackHandler(isWorking) {}
    CompositionLocalProvider(LocalBack provides { if (!isWorking) back() }) {
        Screen(date, actions = { if (isWorking) CircularProgressIndicator(Modifier.padding(end = 16.dp).size(20.dp), strokeWidth = 2.dp) }) { padding ->
            LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
                group(library.detail, if (library.isReadable) T.backup.openThisLibraryText else T.backup.damagedLibraryText) {
                    if (library.isReadable) row { ButtonRow(T.backup.openThisLibrary, enabled = !isWorking) { VendettaApp.context.openSetAsideLibrary(library.setAsideAt) } }
                    row {
                        ButtonRow(T.backup.export, enabled = !isWorking) {
                            val name = BackupFolder.name(library.setAsideAt)
                            save.launch(if (library.isReadable) name else name.removeSuffix(".gz") + ".db")
                        }
                    }
                    row { ButtonRow(T.common.delete, destructive = true, enabled = !isWorking) { confirmsDeletion = true } }
                }
            }
        }
    }
    if (confirmsDeletion) ConfirmDialog(date, T.backup.deleteLibraryText, T.common.delete, onClosed = { confirmsDeletion = false }) {
        attempt {
            app.runInBackground { removeSetAsideLibrary(library.setAsideAt) }
            deleted()
        }
    }
    report?.let { NoticeDialog(it) { report = null } }
    ErrorDialog(error) { error = null }
}
