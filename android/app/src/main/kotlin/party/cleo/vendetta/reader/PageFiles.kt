package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.core.erasedCopyFileName

/** The page cache on disk. */
object PageFiles {
    /** Never translated, unlike the texts of the app. */
    private val folder by lazy { File(VendettaApp.context.cacheDir, "Pages") }
    fun path(name: String) = File(folder, name)
    /** The path for a copy without hidden parts. Downloaded pages aren't changed themselves. For them, [file] is a path. */
    fun erasedCopyPath(file: String, name: String) = path(erasedCopyFileName(file, name))

    fun write(data: ByteArray, to: File) {
        folder.mkdirs()
        val part = File(folder, "${to.name}.part")
        part.writeBytes(data)
        if (!part.renameTo(to)) throw IOException(T.android.thePageCantBeSaved)
    }

    /** Marks files as just used, as `trim` deletes the oldest first. */
    suspend fun markAsUsed(files: List<String>) = withContext(Dispatchers.IO) { files.forEach { path(it).setLastModified(System.currentTimeMillis()) } }

    /** The size of the cache in bytes. */
    suspend fun cacheSize(): Long = withContext(Dispatchers.IO) { files().sumOf { it.length() } }

    suspend fun trim(limit: Long) = withContext(Dispatchers.IO) {
        var total = 0L
        files().sortedByDescending { it.lastModified() }.forEach {
            total += it.length()
            if (total > limit) it.delete()
        }
    }

    private fun files() = folder.listFiles().orEmpty().toList()
}
