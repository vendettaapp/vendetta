package party.cleo.vendetta.settings

import android.content.ClipboardManager
import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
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
import androidx.core.net.toUri
import java.io.IOException
import java.io.InputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okio.buffer
import okio.source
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
import party.cleo.vendetta.core.BackupServer
import party.cleo.vendetta.core.BackupSummary
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LocalBackup
import party.cleo.vendetta.core.SetAsideLibrary
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.accountImporters
import party.cleo.vendetta.core.maxBackupFileBytes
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

/** The user can pick any file, such as a video that doesn't fit into the memory. */
private fun ContentResolver.readBackup(file: Uri): ByteArray {
    val tooLarge = CoreException.Plugin(T.backup.thisBackupIsTooLarge)
    val limit = maxBackupFileBytes().toLong()
    fun open() = openInputStream(file) ?: throw IOException(T.android.theFileCantBeRead)
    try {
        val size = fileSize(file)
        if (size != null && size > limit) throw tooLarge
        // With the size, the file only takes its own size in memory instead of twice as much.
        if (size != null) open().use { it.readExactly(size.toInt()) }?.let { return it }
        return open().use {
            val source = it.source().buffer()
            if (source.request(limit + 1)) throw tooLarge
            source.readByteArray()
        }
    } catch (_: OutOfMemoryError) {
        throw tooLarge
    }
}

/** The size that the app with the file reports. Null if it doesn't know the size. */
private fun ContentResolver.fileSize(file: Uri): Long? = try {
    query(file, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { if (it.moveToFirst() && !it.isNull(0)) it.getLong(0) else null }?.takeIf { it > 0 }
} catch (_: RuntimeException) { null }

/** Null if the stream has more or fewer bytes, because some apps report a wrong size. */
internal fun InputStream.readExactly(size: Int): ByteArray? {
    val data = ByteArray(size)
    var count = 0
    while (count < size) {
        val read = read(data, count, size - count)
        if (read < 0) return null
        count += read
    }
    return data.takeIf { read() < 0 }
}

/** Everything that is the user's own, in one file. `row` is one to show right away, when it was searched for. */
// parity: settings.backup
@Composable
fun BackupScreen(row: String?) {
    val app = app
    val context = LocalContext.current
    val files = context.contentResolver
    val perform = LocalActionHandler.current
    var kept by remember { mutableStateOf(emptyList<LocalBackup>()) }
    var setAsideLibraries by remember { mutableStateOf(emptyList<SetAsideLibrary>()) }
    var folder by remember { mutableStateOf(BackupFolder.customFolder) }
    var automaticFailure by remember { mutableStateOf<BackupFailure?>(null) }
    var copyFailure by remember { mutableStateOf<BackupFailure?>(null) }
    var server by remember { mutableStateOf<BackupServer?>(null) }
    var report by kept("report") { mutableStateOf<String?>(null) }
    /** Extensions that an import was missing. The report asks about them. */
    var offered by kept("offered") { mutableStateOf(emptyList<String>()) }
    /** A file that needs a password first. */
    var sealedFile by kept("sealedFile") { mutableStateOf<ByteArray?>(null) }
    var hasPassword by remember { mutableStateOf(false) }
    val importers = remember { accountImporters() }
    var confirmsStop by remember { mutableStateOf(false) }
    var isSettingPassword by remember { mutableStateOf(false) }
    var error by kept("error") { mutableStateOf<CoreException?>(null) }
    val imported = { text: String, sources: List<String> ->
        offered = sources
        report = text
    }
    suspend fun reload() {
        kept = app.runInBackground { localBackups() }
        setAsideLibraries = app.runInBackground { setAsideLibraries() }
        automaticFailure = app.runInBackground { logErrors { automaticBackupFailure() } }
        copyFailure = app.runInBackground { logErrors { backupCopyFailure() } }
        server = app.runInBackground { logErrors { backupServer() } }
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
                else perform.open(Place.Own { ImportScreen(file, tracker, imported) })
            }
        }
    }
    val open = { address: Uri -> take { files.readBackup(address) } }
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
        // parity: backup.failed-copies
        val folderText = if (name == null) T.android.copiesHelp else copyFailure?.let { T.backup.copyingFails(Dates.dateAndTime(it.since, isShort = true), it.reason) }
        val serverText = server?.failure?.let { T.backup.copyingFails(Dates.dateAndTime(it.since, isShort = true), it.reason) }
        group(footer = listOfNotNull(folderText, serverText).joinToString("\n\n").ifEmpty { null }) {
            if (name == null) row { ButtonRow(T.backup.copyToAFolder) { pickFolder.launch(null) } }
            else {
                row { ValueRow(T.backup.copiesGoTo, name) }
                row { ButtonRow(T.backup.stopCopying, destructive = true) { confirmsStop = true } }
            }
            // parity: backup.server
            row {
                val openServer = { perform.open(Place.Own { BackupServerScreen() }) }
                val connected = server
                if (connected == null) ButtonRow(T.backup.copyToAServer, onClick = openServer)
                else FormRowLayout(onClick = openServer) { LabelAndValue(T.backup.backupServer, connected.url.toUri().host.orEmpty(), Modifier.weight(1f)) }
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
                        BackupFolder.copyOutside(app)
                    }
                }
            }
        }
        // parity: backup.earlier-libraries
        if (setAsideLibraries.isNotEmpty()) group(T.backup.earlierLibraries, T.backup.earlierLibrariesText) {
            setAsideLibraries.forEach { library ->
                row {
                    FormRowLayout(onClick = {
                        perform.open(Place.Own {
                            EarlierLibraryScreen(library, deleted = LocalBack.current)
                        })
                    }) {
                        LabelValueLayout(Modifier.weight(1f), label = { RowTitles(Dates.dateAndTime(library.setAsideAt, isShort = true), library.detail) }) {
                            Text(Texts.size(library.size.toLong()), color = palette.muted)
                        }
                    }
                }
            }
        }
        group(footer = T.backup.restoringAdds) {
            row { ButtonRow(T.backup.export) { perform.open(Place.Own { ExportScreen() }) } }
            row { ButtonRow(T.backup.restoreABackup) { pick.launch(arrayOf("*/*")) } }
            row { FormRowLayout(onClick = { isSettingPassword = true }) { LabelAndValue(T.backup.backupPassword, if (hasPassword) T.settings.on else T.settings.off, Modifier.weight(1f)) } }
        }
        val canImport = app.library != null
        group(
            footer = if (canImport) T.backup.takesTheSeriesProgressHistory
            else T.backup.signInToATracker,
        ) {
            row { ButtonRow(T.backup.importFromAnotherApp, enabled = canImport) { pick.launch(arrayOf("*/*")) } }
            for (importer in importers) {
                row { ButtonRow(T.backup.importFromAccount(importer.name), enabled = canImport) { app.tracker.let { perform.open(Place.Own { AccountImport(importer, it, imported) }) } } }
            }
            row {
                ButtonRow(T.backup.importACopiedList, enabled = canImport) {
                    val text = context.getSystemService(ClipboardManager::class.java).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
                    if (text.isNullOrBlank()) report = T.backup.nothingWasCopied else take { text.toString().toByteArray() }
                }
            }
        }
    }
    if (confirmsStop) ConfirmDialog(T.backup.stopCopyingQuestion, T.backup.stopCopyingText, T.backup.stopCopying, onClosed = { confirmsStop = false }) {
        BackupFolder.clearCustomFolder()
        folder = null
        attempt { app.runInBackground { recordBackupCopy(null) } }
    }
    val setPassword = suspend { password: String? ->
        app.runInBackground { setBackupPassword(password) }
        hasPassword = password != null
        // The latest copies are replaced by ones that open with the new password.
        attempt { BackupFolder.copyOutside(app) }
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
