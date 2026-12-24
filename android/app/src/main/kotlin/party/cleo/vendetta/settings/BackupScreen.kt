package party.cleo.vendetta.settings

import android.content.ContentResolver
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.BackupSummary
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.KeptBackup
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.Notice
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
    val perform = LocalPerform.current
    var kept by remember { mutableStateOf(emptyList<KeptBackup>()) }
    var folder by remember { mutableStateOf(BackupFolder.chosen) }
    /** Which of them is being exported. None means a new one. */
    var exported by rememberSaveable { mutableStateOf<Long?>(null) }
    var found by remember { mutableStateOf<Pair<ByteArray, BackupSummary>?>(null) }
    var isRestoring by remember { mutableStateOf(false) }
    var report by kept("report") { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    fun attempt(work: suspend () -> Unit) {
        app.scope.launch {
            error = failure(work)
            kept = app.ask { keptBackups() }
        }
    }
    LaunchedEffect(Unit) { kept = app.ask { keptBackups() } }

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(BackupFolder.TYPE)) { address ->
        if (address != null) attempt {
            val backup = app.ask { exported?.let { readKeptBackup(it) } ?: makeBackup() }
            withContext(Dispatchers.IO) { files.write(address, backup) }
            report = T.backup.theBackupWasSaved
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { address ->
        if (address != null) attempt {
            val backup = withContext(Dispatchers.IO) { (files.openInputStream(address) ?: throw IOException(T.android.theFileCantBeRead)).use { it.readBytes() } }
            val tracker = app.tracker
            // Whichever button it was, the file says what it is.
            val summary = app.ask { try { describeBackup(backup) } catch (_: CoreException) { null } }
            val file = if (summary == null) app.ask { openImport(backup) } else null
            if (summary != null) found = backup to summary
            // It would have nowhere to go.
            else if (app.library == null) report = T.backup.signInToATracker
            else if (file != null) perform.open(Place.Own { ImportScreen(file, tracker) { report = it } })
        }
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { address ->
        if (address != null) attempt {
            BackupFolder.choose(address)
            folder = BackupFolder.chosen
            BackupFolder.copy(app)
        }
    }
    val export = { backup: KeptBackup? ->
        exported = backup?.madeAt
        save.launch(BackupFolder.name(backup?.madeAt ?: Instant.now().epochSecond))
    }
    val open = { backup: KeptBackup ->
        attempt {
            val data = app.ask { readKeptBackup(backup.madeAt) }
            found = data to app.ask { describeBackup(data) }
        }
    }

    FormScreen(T.backup.backup, FormKind.Page(SettingsPage.BACKUP), row) {
        val name = folder
        if (name == null) {
            group(footer = T.android.copiesHelp) {
                row { ButtonRow(T.backup.copyToAFolder) { pickFolder.launch(null) } }
            }
        } else {
            group {
                row { ValueRow(T.backup.copiesGoTo, name) }
                row {
                    ButtonRow(T.backup.stopCopying, destructive = true) {
                        BackupFolder.forget()
                        folder = null
                    }
                }
            }
        }
        group(T.backup.onThisDevice) {
            kept.forEach { backup ->
                row {
                    HoldMenu(menu = {
                        Item(T.backup.restore, R.drawable.ic_settings_backup_restore) { open(backup) }
                        Item(T.backup.export, R.drawable.ic_download) { export(backup) }
                        Item(T.common.delete, R.drawable.ic_delete, destructive = true) { attempt { app.ask { removeKeptBackup(backup.madeAt) } } }
                    }) { hold ->
                        FormLine(onHold = hold, onClick = { open(backup) }) {
                            Text(Dates.moment(backup.madeAt, isShort = true), Modifier.weight(1f))
                            Text(Texts.size(backup.size.toLong()), color = palette.muted)
                        }
                    }
                }
            }
            row {
                ButtonRow(T.backup.backUpNow) {
                    attempt {
                        app.ask { keepBackup() }
                        BackupFolder.copy(app)
                    }
                }
            }
        }
        group(
            footer = T.backup.libraryCategoriesHistoryBookmarksSources,
        ) {
            row { ButtonRow(T.backup.exportABackup) { export(null) } }
            row {
                ButtonRow(
                    if (isRestoring) T.backup.restoring else T.backup.restoreABackup, enabled = !isRestoring,
                    trailing = { if (isRestoring) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) },
                ) { pick.launch(arrayOf("*/*")) }
            }
        }
        val canImport = app.library != null
        group(
            footer = if (canImport) T.backup.takesTheSeriesProgressHistory
            else T.backup.signInToATracker,
        ) { row { ButtonRow(T.backup.importFromAnotherApp, enabled = canImport && !isRestoring) { pick.launch(arrayOf("*/*")) } } }
    }
    found?.let { (backup, summary) ->
        Confirm(T.backup.restoreThisBackup, describe(summary), T.backup.restore2, destructive = false, onClosed = { found = null }) {
            isRestoring = true
            attempt {
                try {
                    // A way back.
                    app.ask { keepBackup() }
                    val failed = app.restore(backup)
                    report = if (failed.isEmpty()) T.backup.theBackupWasRestored else T.backup.restoredExcept + "\n" + failed.joinToString("\n")
                } finally { isRestoring = false }
            }
        }
    }
    report?.let { Notice(it) { report = null } }
    ErrorDialog(error) { error = null }
}

private fun describe(summary: BackupSummary) = listOfNotNull(T.backup.describe(
    contents = Texts.list(listOf(
        T.counts.series(summary.series.toInt()), T.counts.readChapters(summary.chapters.toInt()), T.counts.linkedSources(summary.sources.toInt()),
        T.counts.categories(summary.categories.toInt()), T.counts.bookmarks(summary.bookmarks.toInt()),
    )),
    date = Dates.moment(summary.madeAt),
), summary.warning).joinToString("\n\n")

fun ContentResolver.write(address: Uri, data: ByteArray) = (openOutputStream(address, "wt") ?: throw IOException(T.android.theFileCantBeWritten)).use { it.write(data) }
