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
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.BackupPart
import party.cleo.vendetta.core.BackupSummary
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.group

/**
 * What a backup contains, to choose what of it to restore, and everything else that can be done with one that the app keeps. Only those can be deleted, a
 * file that the user picked can't. `done` closes the page and gets the text to show afterwards.
 */
// parity: backup.parts
@Composable
fun RestoreScreen(data: ByteArray, summary: BackupSummary, delete: (suspend () -> Unit)?, done: (String?) -> Unit) {
    val app = app
    val files = LocalContext.current.contentResolver
    val perform = LocalActionHandler.current
    val date = Dates.dateAndTime(summary.createdAt)
    var disabledParts by kept("disabledParts") { mutableStateOf(emptySet<BackupPart>()) }
    var isRestoring by remember { mutableStateOf(false) }
    var confirmsDeletion by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun attempt(work: suspend () -> Unit) { app.scope.launch { error = failure(work) } }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(BackupFolder.TYPE)) { address ->
        if (address != null) attempt {
            val file = app.runInBackground { sealBackup(data) }
            withContext(Dispatchers.IO) { files.write(address, file) }
            done(T.backup.theBackupWasSaved)
        }
    }
    // Restoring closes the page itself afterwards.
    val back = LocalBack.current
    BackHandler(isRestoring) {}
    CompositionLocalProvider(LocalBack provides { if (!isRestoring) back() }) {
        Screen(T.backup.backup, actions = {
            if (isRestoring) CircularProgressIndicator(Modifier.padding(end = 16.dp).size(20.dp), strokeWidth = 2.dp)
            else BarTextButton(T.backup.restore, enabled = disabledParts.size < summary.parts.size) {
                isRestoring = true
                attempt {
                    try {
                        val failed = app.restore(data, summary.parts.map { it.part } - disabledParts)
                        done(if (failed.isEmpty()) T.backup.theBackupWasRestored else T.backup.restoredExcept + "\n" + failed.joinToString("\n"))
                    } finally { isRestoring = false }
                }
            }
        }) { padding ->
            LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
                // parity: backup.preview
                group(date, summary.note.ifEmpty { null }) {
                    summary.parts.forEach { part ->
                        row {
                            SwitchRow(part.label, part.part !in disabledParts, !isRestoring, part.detail.ifEmpty { null }) { on ->
                                disabledParts = if (on) disabledParts - part.part else disabledParts + part.part
                            }
                        }
                    }
                }
                if (delete != null) group {
                    row {
                        ButtonRow(T.backup.whatChangedSince, enabled = !isRestoring) {
                            perform.open(Place.Own {
                                val backToBackup = LocalBack.current
                                BackupDifferencesScreen(data) { text ->
                                    backToBackup()
                                    done(text)
                                }
                            })
                        }
                    }
                    row { ButtonRow(T.backup.export, enabled = !isRestoring) { save.launch(BackupFolder.name(summary.createdAt)) } }
                    row { ButtonRow(T.common.delete, destructive = true, enabled = !isRestoring) { confirmsDeletion = true } }
                }
            }
        }
    }
    if (confirmsDeletion && delete != null) ConfirmDialog(date, button = T.common.delete, onClosed = { confirmsDeletion = false }) {
        attempt {
            delete()
            done(null)
        }
    }
    ErrorDialog(error) { error = null }
}
