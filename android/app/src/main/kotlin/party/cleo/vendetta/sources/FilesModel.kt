package party.cleo.vendetta.sources

import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.OwnFiles
import party.cleo.vendetta.core.PickedFile

/** Comics that the reader has as files. Adding goes on when its screen is closed. */
class FilesModel(private val app: AppModel) {
    var all by mutableStateOf(app.core.quietly { ownFiles() }.orEmpty())
        private set
    var progress by mutableStateOf<Progress?>(null)
        private set
    /** A title, and what else there is to say below it. */
    var report by mutableStateOf<String?>(null)

    class Progress(val number: Int, val total: Int)
    private class Picked(val address: Uri, val name: String, val folders: List<String>)

    fun add(files: List<Uri>) = work { files.map { Picked(it, name(it), emptyList()) } }
    /** All that is in it, however deep. */
    fun add(folder: Uri) = work {
        val root = DocumentsContract.getTreeDocumentId(folder)
        val found = mutableListOf<Picked>()
        search(folder, root, listOf(name(DocumentsContract.buildDocumentUriUsingTree(folder, root))), found)
        found
    }
    suspend fun rename(series: OwnFiles, title: String) = change { app.core.renameOwnFiles(series.id, title) }
    /** All of the series without chapters. */
    suspend fun remove(series: OwnFiles, chapters: List<String> = emptyList()) = change { app.core.removeOwnFiles(series.id, chapters) }

    private suspend fun change(work: () -> Unit) {
        withContext(Dispatchers.IO) { work() }
        reload()
    }
    private fun reload() { all = app.core.quietly { ownFiles() }.orEmpty() }

    private fun work(find: () -> List<Picked>) {
        if (progress != null) return
        progress = Progress(0, 0)
        app.scope.launch {
            var added = 0
            val failures = mutableListOf<String>()
            var files = emptyList<Picked>()
            failure { files = withContext(Dispatchers.IO) { find() } }?.let { failures += it.detail }
            files.forEachIndexed { index, file ->
                progress = Progress(index + 1, files.size)
                failure {
                    added += withContext(Dispatchers.IO) { copy(file) }
                    if (added > 0) reload()
                }?.let { failures += "${file.name}: ${it.detail}" }
            }
            progress = null
            report = report(files.size, added, failures)
        }
    }
    private fun report(files: Int, added: Int, failures: List<String>): String {
        if (files == 0 && failures.isEmpty()) return T.files.nothingFound
        val missing = if (failures.isEmpty()) null else T.files.notAdded(failures.size)
        val lines = listOfNotNull(if (added > 0) T.files.added(added) else null, missing).ifEmpty { listOf(T.files.nothingNew) }
        // More than a few say nothing new.
        return (lines + failures.take(5) + if (failures.size > 5) listOf("…") else emptyList()).joinToString("\n")
    }

    private fun copy(file: Picked): Int {
        val copy = File.createTempFile("adding", null, VendettaApp.context.cacheDir)
        try {
            (resolver.openInputStream(file.address) ?: throw IOException(T.android.theFileCantBeRead)).use { from -> copy.outputStream().use(from::copyTo) }
            return app.core.addFile(PickedFile(copy.path, file.name, file.folders, true)).toInt()
        } finally { copy.delete() }
    }
    private fun name(address: Uri): String =
        resolver.query(address, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: address.lastPathSegment.orEmpty()
    private fun search(tree: Uri, folder: String, folders: List<String>, found: MutableList<Picked>) {
        val inside = mutableListOf<Pair<String, String>>()
        val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
        resolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder), columns, null, null, null)?.use { rows ->
            while (rows.moveToNext()) {
                val (id, name) = rows.getString(0) to rows.getString(1).orEmpty()
                if (name.startsWith(".")) continue
                if (rows.getString(2) == Document.MIME_TYPE_DIR) inside += id to name
                else if (name.substringAfterLast('.').lowercase() in listOf("cbz", "zip")) found += Picked(DocumentsContract.buildDocumentUriUsingTree(tree, id), name, folders)
            }
        }
        inside.sortedBy { it.second }.forEach { (id, name) -> search(tree, id, folders + name, found) }
    }
    private val resolver get() = VendettaApp.context.contentResolver
}
