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
import kotlin.math.max
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Demo
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure

/** A folder outside of the app that gets a copy of each backup, such as one that goes to the cloud. */
// parity: backup.automatic
object BackupFolder {
    const val TYPE = "application/gzip"
    private val key get() = Demo.key("backup folder")
    private val own = Regex("""Vendetta \d{4}-\d\d-\d\d \d\d\.\d\d\.gz""")
    private val preferences = VendettaApp.context.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val files = VendettaApp.context.contentResolver
    private val folder get() = preferences.getString(key, null)?.toUri()

    fun name(seconds: Long): String = "Vendetta ${DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm", Locale.ROOT).format(Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()))}.gz"

    /** What to call it. */
    val chosen get() = folder?.let { DocumentsContract.getTreeDocumentId(it).trimEnd('/').substringAfterLast('/').substringAfterLast(':').ifEmpty { T.android.chosenFolder } }

    fun choose(address: Uri) {
        forget()
        files.takePersistableUriPermission(address, ACCESS)
        preferences.edit { putString(key, address.toString()) }
    }
    fun forget() {
        val old = folder ?: return
        preferences.edit { remove(key) }
        // It may have been deleted, and the permission with it.
        try { files.releasePersistableUriPermission(old, ACCESS) } catch (_: SecurityException) {}
    }

    /** Makes a backup when it is time. */
    fun run(app: AppModel) {
        app.scope.launch { failure { if (app.ask { keepBackupIfDue() } != null) copy(app) }?.let { Logbook.add("no backup: ${it.detail}") } }
    }

    /** The folder gets the newest one, and as many stay there as in the app. */
    suspend fun copy(app: AppModel) = withContext(Dispatchers.IO) {
        val folder = folder ?: return@withContext
        val newest = app.core.keptBackups().firstOrNull() ?: return@withContext
        failure {
            val name = name(newest.madeAt)
            val address = children(folder)[name]
                ?.address ?: DocumentsContract.createDocument(files, DocumentsContract.buildDocumentUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder)), TYPE, name)
                ?: throw IOException(T.android.theFolderCantBeWrittenTo)
            files.write(address, app.core.readKeptBackup(newest.madeAt))
            // Only what this made. Names go by the local time, which can go back when travelling.
            val others = children(folder).filterKeys { own.matches(it) && it != name }.values.sortedByDescending { it.changed }
            others.drop(max(AppSettings.options.backupsKept.toInt() - 1, 0)).forEach { DocumentsContract.deleteDocument(files, it.address) }
        }?.let { Logbook.add("couldn't copy the backup: ${it.detail}") }
    }

    private class Copy(val address: Uri, val changed: Long)
    private fun children(folder: Uri): Map<String, Copy> {
        val address = DocumentsContract.buildChildDocumentsUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
        return files.query(address, arrayOf(Document.COLUMN_DISPLAY_NAME, Document.COLUMN_DOCUMENT_ID, Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { rows ->
            buildMap { while (rows.moveToNext()) put(rows.getString(0), Copy(DocumentsContract.buildDocumentUriUsingTree(folder, rows.getString(1)), rows.getLong(2))) }
        }.orEmpty()
    }

    private const val ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
}
