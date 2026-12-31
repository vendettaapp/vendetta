package party.cleo.vendetta.settings

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.MihonExport
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group

/** Everything that the library can be exported as. */
@Composable
fun ExportScreen() {
    val app = app
    val files = LocalContext.current.contentResolver
    /** For Mihon, until the user has chosen a place for it. */
    var mihonExport by kept("mihonExport") { mutableStateOf<MihonExport?>(null) }
    var report by kept("report") { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun attempt(work: suspend () -> Unit) {
        app.scope.launch { error = failure(work) }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(BackupFolder.TYPE)) { address ->
        if (address != null) attempt {
            val backup = app.runInBackground { exportBackup(null) }
            withContext(Dispatchers.IO) { files.write(address, backup) }
            report = T.backup.theBackupWasSaved
        }
    }
    val saveTable = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { address ->
        if (address != null) attempt {
            val table = app.runInBackground { exportLibraryCsv(app.tracker.id) }
            withContext(Dispatchers.IO) { files.write(address, table) }
            report = T.backup.theTableWasSaved
        }
    }
    val saveForMihon = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { address ->
        val export = mihonExport
        mihonExport = null
        val data = export?.data
        if (address != null && data != null) attempt {
            withContext(Dispatchers.IO) { files.write(address, data) }
            report = export.report
        }
    }
    fun name(ending: String) = BackupFolder.name(Instant.now().epochSecond).removeSuffix(".gz") + ending

    Screen(T.backup.exportTitle) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group(footer = T.backup.libraryCategoriesHistoryBookmarksSources) {
                row { ButtonRow(T.backup.exportABackup) { save.launch(name(".gz")) } }
            }
            if (app.library == null) return@LazyColumn
            // parity: backup.table
            group(footer = T.backup.exportATableText) {
                row { ButtonRow(T.backup.exportATable) { saveTable.launch(name(".csv")) } }
            }
            // parity: backup.mihon-export
            group(footer = T.backup.exportForMihonText) {
                row {
                    ButtonRow(T.backup.exportForMihon) {
                        attempt {
                            val export = app.runInBackground { exportForMihon(app.tracker.id) }
                            if (export.data == null) report = export.report
                            else {
                                mihonExport = export
                                saveForMihon.launch(name(".tachibk"))
                            }
                        }
                    }
                }
            }
        }
    }
    report?.let { NoticeDialog(it) { report = null } }
    ErrorDialog(error) { error = null }
}
