package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.SourcePlace

/** Pages on disk. */
object PageFiles {
    /** The same in every language, unlike what people see. */
    private val folder by lazy { File(VendettaApp.context.cacheDir, "Pages") }
    fun path(name: String) = File(folder, name)

    fun write(data: ByteArray, to: File) {
        folder.mkdirs()
        val part = File(folder, "${to.name}.part")
        part.writeBytes(data)
        if (!part.renameTo(to)) throw IOException(T.android.thePageCantBeSaved)
    }

    /** Different for every version of every chapter. */
    fun name(link: SourceLink, chapter: SourceChapter, page: Int, count: Int): String {
        val place = when (link.place) {
            SourcePlace.DEVICE -> "device"
            SourcePlace.SERVER -> "server"
            SourcePlace.FILES -> "files"
            SourcePlace.KOMGA -> "komga"
        }
        val parts = listOf(place, link.source, link.manga, chapter.id, chapter.name, chapter.releasedAt ?: 0, page, count)
        return MessageDigest.getInstance("SHA-256").digest(parts.joinToString("\n").toByteArray()).joinToString("") { "%02x".format(it) }
    }

    /** In bytes. */
    suspend fun kept(): Long = withContext(Dispatchers.IO) { files().sumOf { it.length() } }

    suspend fun trim(limit: Long) = withContext(Dispatchers.IO) {
        var total = 0L
        files().sortedByDescending { it.lastModified() }.forEach {
            total += it.length()
            if (total > limit) it.delete()
        }
    }

    private fun files() = folder.listFiles().orEmpty().toList()
}
