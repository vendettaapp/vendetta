package party.cleo.vendetta.sources

import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document as Columns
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
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.short
import party.cleo.vendetta.core.AddFileResult
import party.cleo.vendetta.core.LocalFileSeries
import party.cleo.vendetta.core.PickedFile
import party.cleo.vendetta.core.folderContents
import party.cleo.vendetta.core.isPdfFile

/** Comics that the user has as files. Adding goes on when its screen is closed. */
class LocalFilesModel(private val app: AppModel) {
    var all by mutableStateOf(app.core.logErrors { localFiles() }.orEmpty())
        private set
    var progress by mutableStateOf<Progress?>(null)
        private set
    var report by mutableStateOf<Report?>(null)

    class Progress(val number: Int, val total: Int)
    class Report(/** A title, and what else there is to say below it. */ val text: String, /** Where all of it is, if that is one place. */ val series: String?)
    private class PickedItem(val uri: Uri, val name: String, val folders: List<String>, /** Of a folder that is a chapter. */ val images: List<Document> = emptyList())
    /** From another app, while others were still being added. */
    private var queuedFiles = emptyList<Uri>()

    fun add(files: List<Uri>) {
        if (progress != null) queuedFiles += files else importFiles { files.map { PickedItem(it, name(it), emptyList()) } }
    }
    /** All that is in it, however deep. */
    fun add(folder: Uri) = importFiles {
        val root = DocumentsContract.getTreeDocumentId(folder)
        findComics(folder, root, name(DocumentsContract.buildDocumentUriUsingTree(folder, root)), emptyList())
    }
    suspend fun rename(series: LocalFileSeries, title: String) = runAndReload { app.core.renameLocalSeries(series.id, title) }
    /** All of the series without chapters. */
    suspend fun remove(series: LocalFileSeries, chapters: List<String> = emptyList()) = runAndReload { app.core.removeLocalFiles(series.id, chapters) }

    private suspend fun runAndReload(change: () -> Unit) {
        withContext(Dispatchers.IO) { change() }
        reload()
    }
    private fun reload() { all = app.core.logErrors { localFiles() }.orEmpty() }

    private fun importFiles(find: () -> List<PickedItem>) {
        if (progress != null) return
        progress = Progress(0, 0)
        app.scope.launch {
            var added = 0
            val series = mutableSetOf<String>()
            val failures = mutableListOf<String>()
            var files = emptyList<PickedItem>()
            failure { files = withContext(Dispatchers.IO) { find() } }?.let { failures += it.short }
            files.forEachIndexed { index, file ->
                progress = Progress(index + 1, files.size)
                failure {
                    val new = withContext(Dispatchers.IO) { copy(file) }
                    added += new.addedChapterCount.toInt()
                    series += new.seriesIds
                    if (added > 0) reload()
                }?.let { failures += "${file.name}: ${it.short}" }
            }
            progress = null
            report = Report(report(files.size, added, failures), series.singleOrNull())
            val next = queuedFiles
            queuedFiles = emptyList()
            if (next.isNotEmpty()) add(next)
        }
    }
    private fun report(files: Int, added: Int, failures: List<String>): String {
        if (files == 0 && failures.isEmpty()) return T.files.nothingFound
        val missing = if (failures.isEmpty()) null else T.files.notAdded(failures.size)
        val lines = listOfNotNull(if (added > 0) T.files.added(added) else null, missing).ifEmpty { listOf(T.files.nothingNew) }
        // More than a few say nothing new.
        return (lines + failures.take(5) + if (failures.size > 5) listOf("…") else emptyList()).joinToString("\n")
    }

    private fun copy(file: PickedItem): AddFileResult {
        val folder = File(VendettaApp.context.cacheDir, "adding").apply { deleteRecursively(); mkdirs() }
        try {
            val copy = File(folder, "file")
            if (file.images.isEmpty()) copy(file.uri, copy)
            else {
                copy.mkdir()
                file.images.forEach { copy(it.uri, File(copy, it.name.replace('/', '-'))) }
            }
            val isBook = file.images.isEmpty() && isPdfFile(copy.path)
            val pages = if (isBook) File(folder, "pages").also { drawPdf(copy, it) } else copy
            return app.core.addFile(PickedFile(pages.path, file.name, file.folders, true))
        } finally { folder.deleteRecursively() }
    }
    private fun copy(from: Uri, to: File) {
        (resolver.openInputStream(from) ?: throw IOException(T.android.theFileCantBeRead)).use { input -> to.outputStream().use(input::copyTo) }
    }
    private fun name(address: Uri): String =
        resolver.query(address, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: address.lastPathSegment.orEmpty()
    /** What the core finds worth adding, however deep. */
    private fun findComics(tree: Uri, folder: String, name: String, folders: List<String>): List<PickedItem> {
        val (inside, files) = documents(tree, folder).filter { !it.name.startsWith(".") }.partition { it.isFolder }
        val contents = folderContents(files.map { it.name })
        val chapter = if (contents.isChapter) listOf(PickedItem(tree, name, folders, files)) else emptyList()
        val byName = files.associateBy { it.name }
        return chapter + contents.files.mapNotNull(byName::get).map { PickedItem(it.uri, it.name, folders + name) } +
            inside.sortedBy { it.name }.flatMap { findComics(tree, it.id, it.name, folders + name) }
    }
    private val resolver get() = VendettaApp.context.contentResolver
}

/** Its first bytes, which say what it is. */
fun firstBytes(file: Uri): ByteArray = VendettaApp.context.contentResolver.openInputStream(file)?.use {
    val start = ByteArray(1024)
    var size = 0
    // Files from the internet come in pieces.
    while (size < start.size) size += it.read(start, size, start.size - size).takeIf { new -> new > 0 } ?: break
    start.copyOf(size)
} ?: ByteArray(0)

/** Something in a folder that the user picked. */
class Document(val id: String, val uri: Uri, val name: String, val isFolder: Boolean)
fun documents(tree: Uri, folder: String = DocumentsContract.getTreeDocumentId(tree)): List<Document> {
    val columns = arrayOf(Columns.COLUMN_DOCUMENT_ID, Columns.COLUMN_DISPLAY_NAME, Columns.COLUMN_MIME_TYPE)
    val rows = VendettaApp.context.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder), columns, null, null, null) ?: return emptyList()
    return rows.use {
        buildList {
            while (it.moveToNext()) {
                val id = it.getString(0)
                add(Document(id, DocumentsContract.buildDocumentUriUsingTree(tree, id), it.getString(1).orEmpty(), it.getString(2) == Columns.MIME_TYPE_DIR))
            }
        }
    }
}
