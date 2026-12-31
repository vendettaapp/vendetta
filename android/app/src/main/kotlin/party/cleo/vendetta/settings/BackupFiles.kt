package party.cleo.vendetta.settings

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.core.content.edit
import androidx.core.net.toUri
import java.io.IOException
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.Demo
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.FolderFile
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel

/** Writes a file that takes the place of others. They are deleted last, so that at least one complete file is there at any time. */
internal fun <F> replaceFiles(old: List<F>, create: () -> F, write: (F) -> Unit, delete: (F) -> Unit) {
    val new = create()
    try { write(new) } catch (e: Exception) {
        // The start of a file would look like a backup.
        runCatching { delete(new) }
        throw e
    }
    // Some folders could return a file that is there already.
    (old - new).forEach { runCatching { delete(it) } }
}

/** A folder outside of the app that gets a copy of each backup, such as one that goes to the cloud. */
// parity: backup.automatic
object BackupFolder {
    const val TYPE = "application/gzip"
    private val key get() = Demo.key("backup folder")
    /** What the folder adds to the name of a second file with the same one, before or after ".gz". */
    private val counterPattern = Regex(""" \(\d+\)""")
    private val preferences = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val files = VendettaApp.context.contentResolver
    private val folder get() = preferences.getString(key, null)?.toUri()

    fun name(seconds: Long): String = "Vendetta ${DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm", Locale.ROOT).format(Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()))}.gz"

    /** The name of the folder. */
    val customFolder get() = folder?.let { DocumentsContract.getTreeDocumentId(it).trimEnd('/').substringAfterLast('/').substringAfterLast(':').ifEmpty { T.android.chosenFolder } }

    fun setCustomFolder(address: Uri) {
        clearCustomFolder()
        files.takePersistableUriPermission(address, ACCESS)
        preferences.edit { putString(key, address.toString()) }
    }
    fun clearCustomFolder() {
        val old = folder ?: return
        preferences.edit { remove(key) }
        // It may have been deleted, and the permission with it.
        try { files.releasePersistableUriPermission(old, ACCESS) } catch (_: SecurityException) {}
    }

    /** Creates a backup when one is due. */
    fun createBackupIfDue(app: AppModel) {
        app.scope.launch {
            failure { if (app.runInBackground { createLocalBackupIfDue() } != null) copyToCustomFolder(app) }?.let { Logbook.add(LogLevel.PROBLEM, LogArea.BACKUPS, "The automatic backup failed: ${it.logText}") }
            // Also without a new one, because the last copy may have failed.
            failure { withContext(Dispatchers.IO) { app.core.copyBackupToServer(Dates.clock) } }?.log()
        }
    }
    /** After a new backup, or when the copies have to be made again. */
    suspend fun copyOutside(app: AppModel) {
        copyToCustomFolder(app)
        withContext(Dispatchers.IO) { app.core.copyBackupToServer(Dates.clock) }
    }

    /** Copies the latest regular backup to the folder. As many of each library stay there as in the app. */
    suspend fun copyToCustomFolder(app: AppModel) = withContext(Dispatchers.IO) {
        val folder = folder ?: return@withContext
        val newest = app.core.latestRegularBackup() ?: return@withContext
        var name = ""
        val error = failure {
            name = app.core.folderCopyName(newest.createdAt, Dates.clock)
            val backup = app.core.exportBackup(newest.createdAt)
            var copy: Uri? = null
            val old = children(folder).filter { it.nameWithoutCounter == name }.map { it.address }
            replaceFiles(
                old,
                create = {
                    val parent = DocumentsContract.buildDocumentUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
                    (DocumentsContract.createDocument(files, parent, TYPE, name) ?: throw IOException(T.android.theFolderCantBeWrittenTo)).also { copy = it }
                },
                write = { files.write(it, backup) },
                delete = { DocumentsContract.deleteDocument(files, it) },
            )
            // Not all folders can rename files. The backup has a number in its name there.
            runCatching { if (old.isNotEmpty() && children(folder).none { it.name == name }) copy?.let { DocumentsContract.renameDocument(files, it, name) } }
        }
        app.core.logErrors { recordBackupCopy(error) }
        if (error != null) return@withContext Logbook.add(LogLevel.PROBLEM, LogArea.BACKUPS, "The backup couldn't be copied to the chosen folder: ${error.logText}")
        failure {
            val copies = children(folder)
            app.core.outdatedFolderCopies(copies.map { FolderFile(it.name, it.changed) }, name).forEach { DocumentsContract.deleteDocument(files, copies[it.toInt()].address) }
        }?.let { Logbook.add(LogLevel.WARNING, LogArea.BACKUPS, "Old copies of backups couldn't be deleted: ${it.logText}") }
    }

    private class BackupCopy(val name: String, val address: Uri, val changed: Long) {
        val nameWithoutCounter get() = name.replace(counterPattern, "")
    }
    private fun children(folder: Uri): List<BackupCopy> {
        val address = DocumentsContract.buildChildDocumentsUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
        return files.query(address, arrayOf(Document.COLUMN_DISPLAY_NAME, Document.COLUMN_DOCUMENT_ID, Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { rows ->
            buildList { while (rows.moveToNext()) add(BackupCopy(rows.getString(0).orEmpty(), DocumentsContract.buildDocumentUriUsingTree(folder, rows.getString(1)), rows.getLong(2))) }
        }.orEmpty()
    }

    private const val ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
}
