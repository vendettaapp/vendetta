package party.cleo.vendetta.settings

import android.content.ClipboardManager
import android.content.ContentResolver
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.BackupFailure
import party.cleo.vendetta.core.BackupSummary
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LocalBackup
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LabelAndValue
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Everything that is the user's own, in one file. `row` is one to show right away, when it was searched for. */
// parity: settings.backup
@Composable
fun BackupScreen(row: String?) {
    val app = app
    val context = LocalContext.current
    val files = context.contentResolver
    val perform = LocalActionHandler.current
    var kept by remember { mutableStateOf(emptyList<LocalBackup>()) }
    var folder by remember { mutableStateOf(BackupFolder.customFolder) }
    var automaticFailure by remember { mutableStateOf<BackupFailure?>(null) }
    var copyFailure by remember { mutableStateOf<BackupFailure?>(null) }
    var report by kept("report") { mutableStateOf<String?>(null) }
    /** Extensions that an import was missing. The report asks about them. */
    var offered by kept("offered") { mutableStateOf(emptyList<String>()) }
    /** A file that needs a password first. */
    var sealedFile by remember { mutableStateOf<ByteArray?>(null) }
    var hasPassword by remember { mutableStateOf(false) }
    var isSettingPassword by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun reload() {
        kept = app.runInBackground { localBackups() }
        automaticFailure = app.runInBackground { logErrors { automaticBackupFailure() } }
        copyFailure = app.runInBackground { logErrors { backupCopyFailure() } }
    }
    fun attempt(work: suspend () -> Unit) {
        app.scope.launch {
            error = failure(work)
            reload()
        }
    }
    LaunchedEffect(Unit) {
        reload()
        error = failure { hasPassword = app.runInBackground { hasBackupPassword() } }
    }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(BackupFolder.TYPE)) { address ->
        if (address != null) attempt {
            val backup = app.runInBackground { exportBackup(null) }
            withContext(Dispatchers.IO) { files.write(address, backup) }
            report = T.backup.theBackupWasSaved
        }
    }
    // parity: backup.table
    val saveTable = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { address ->
        if (address != null) attempt {
            val table = app.runInBackground { exportLibraryCsv(app.tracker.id) }
            withContext(Dispatchers.IO) { files.write(address, table) }
            report = T.backup.theTableWasSaved
        }
    }
    fun openRestoreScreen(data: ByteArray, summary: BackupSummary, delete: (suspend () -> Unit)?) = perform.open(Place.Own {
        val back = LocalBack.current
        RestoreScreen(data, summary, delete) { text ->
            report = text
            back()
        }
    })
    /** A backup of any kind, or a list. */
    val take = { read: () -> ByteArray ->
        attempt {
            val data = withContext(Dispatchers.IO) { read() }
            val tracker = app.tracker
            val backup = app.runInBackground { unsealBackup(data, null) }
            // Whichever button it was, the file says what it is.
            val summary = backup?.let { app.runInBackground { try { describeBackup(it) } catch (_: CoreException) { null } } }
            if (backup == null) sealedFile = data
            else if (summary != null) openRestoreScreen(backup, summary, null)
            else {
                val file = app.runInBackground { openImport(backup) }
                // It would have nowhere to go.
                if (app.library == null) report = T.backup.signInToATracker
                else perform.open(Place.Own { ImportScreen(file, tracker) { text, sources ->
                    offered = sources
                    report = text
                } })
            }
        }
    }
    val open = { address: Uri -> take { (files.openInputStream(address) ?: throw IOException(T.android.theFileCantBeRead)).use { it.readBytes() } } }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { address -> address?.let(open) }
    // parity: backup.opened
    LaunchedEffect(app.fileToOpen) {
        app.fileToOpen?.let(open)
        app.fileToOpen = null
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { address ->
        if (address != null) attempt {
            BackupFolder.setCustomFolder(address)
            app.runInBackground { recordBackupCopy(null) }
            folder = BackupFolder.customFolder
            BackupFolder.copyToCustomFolder(app)
        }
    }

    FormScreen(T.backup.backup, FormKind.Page(SettingsPage.BACKUP), row) {
        val name = folder
        if (name == null) {
            group(footer = T.android.copiesHelp) {
                row { ButtonRow(T.backup.copyToAFolder) { pickFolder.launch(null) } }
            }
        } else {
            // parity: backup.failed-copies
            group(footer = copyFailure?.let { T.backup.copyingFails(Dates.dateAndTime(it.since, isShort = true), it.reason) }) {
                row { ValueRow(T.backup.copiesGoTo, name) }
                row {
                    ButtonRow(T.backup.stopCopying, destructive = true) {
                        BackupFolder.clearCustomFolder()
                        folder = null
                        attempt { app.runInBackground { recordBackupCopy(null) } }
                    }
                }
            }
        }
        // parity: backup.failed-automatic
        group(T.backup.onThisDevice, automaticFailure?.let { T.backup.automaticBackupsFail(Dates.dateAndTime(it.since, isShort = true), it.reason) }) {
            kept.forEach { backup ->
                row {
                    // The rest of what can be done with it is on the page that this opens.
                    FormRowLayout(onClick = {
                        attempt {
                            val (data, summary) = app.runInBackground { readLocalBackup(backup.createdAt).let { it to describeBackup(it) } }
                            openRestoreScreen(data, summary) { app.runInBackground { removeLocalBackup(backup.createdAt) } }
                        }
                    }) {
                        LabelValueLayout(Modifier.weight(1f), label = { RowTitles(Dates.dateAndTime(backup.createdAt, isShort = true), backup.label) }) {
                            Text(Texts.size(backup.size.toLong()), color = palette.muted)
                        }
                    }
                }
            }
            row {
                ButtonRow(T.backup.backUpNow) {
                    attempt {
                        app.runInBackground { createLocalBackup() }
                        BackupFolder.copyToCustomFolder(app)
                    }
                }
            }
        }
        group(footer = T.backup.libraryCategoriesHistoryBookmarksSources) {
            row { ButtonRow(T.backup.exportABackup) { save.launch(BackupFolder.name(Instant.now().epochSecond)) } }
            row { ButtonRow(T.backup.restoreABackup) { pick.launch(arrayOf("*/*")) } }
            row { FormRowLayout(onClick = { isSettingPassword = true }) { LabelAndValue(T.backup.backupPassword, if (hasPassword) T.settings.on else T.settings.off, Modifier.weight(1f)) } }
        }
        val canImport = app.library != null
        if (canImport) group(footer = T.backup.exportATableText) {
            row { ButtonRow(T.backup.exportATable) { saveTable.launch(BackupFolder.name(Instant.now().epochSecond).removeSuffix(".gz") + ".csv") } }
        }
        group(
            footer = if (canImport) T.backup.takesTheSeriesProgressHistory
            else T.backup.signInToATracker,
        ) {
            row { ButtonRow(T.backup.importFromAnotherApp, enabled = canImport) { pick.launch(arrayOf("*/*")) } }
            row {
                ButtonRow(T.backup.importACopiedList, enabled = canImport) {
                    val text = context.getSystemService(ClipboardManager::class.java).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
                    if (text.isNullOrBlank()) report = T.backup.nothingWasCopied else take { text.toString().toByteArray() }
                }
            }
        }
    }
    val setPassword = suspend { password: String? ->
        app.runInBackground { setBackupPassword(password) }
        hasPassword = password != null
        // The latest copy in the folder is replaced by one that opens with the new password.
        attempt { BackupFolder.copyToCustomFolder(app) }
    }
    if (isSettingPassword) BackupPasswordSheet(PasswordPurpose.Set(if (hasPassword) suspend { setPassword(null) } else null), { isSettingPassword = false }) { password ->
        setPassword(password)
        true
    }
    sealedFile?.let { file ->
        BackupPasswordSheet(PasswordPurpose.Open, { sealedFile = null }) { password ->
            val backup = app.runInBackground { unsealBackup(file, password) }
            if (backup != null) take { backup }
            backup != null
        }
    }
    // parity: backup.missing-sources
    report?.let { text ->
        val sources = offered
        val close = {
            report = null
            offered = emptyList()
        }
        if (sources.isEmpty()) NoticeDialog(text, close)
        else ConfirmDialog(text.substringBefore('\n'), text.substringAfter('\n').trim(), T.linking.getSources, destructive = false, onClosed = close, cancel = T.community.notNow) {
            attempt {
                try { app.runInBackground { installExtensions(sources) } } finally { app.linksChanged() }
                report = T.`import`.gotSources
            }
        }
    }
    ErrorDialog(error) { error = null }
}

fun ContentResolver.write(address: Uri, data: ByteArray) = (openOutputStream(address, "wt") ?: throw IOException(T.android.theFileCantBeWritten)).use { it.write(data) }
