package party.cleo.vendetta.design

import android.content.Context
import androidx.compose.foundation.layout.size
import androidx.core.net.toUri
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.ResponseBody
import okio.Buffer
import okio.BufferedSink
import okio.Path.Companion.toOkioPath
import okio.buffer
import okio.sink
import party.cleo.vendetta.app.Web
import party.cleo.vendetta.app.Web.markAwaited
import party.cleo.vendetta.app.answer
import party.cleo.vendetta.app.core
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.sources.ExtensionImages

/** Downloads images, shrinks them to the size they are shown at, and keeps both forms. */
fun imageLoader(context: Context) = ImageLoader.Builder(context)
    .components {
        add(ExtensionImages.Factory)
        add(OkHttpNetworkFetcherFactory(callFactory = { Web.client }))
    }
    .diskCache {
        fun cache(folder: File) = DiskCache.Builder().directory(folder.toOkioPath()).maxSizeBytes(500L shl 20).build()
        LibraryCoverCache(cache(File(context.noBackupFilesDir, "covers")), cache(File(context.cacheDir, "images")))
    }
    .crossfade(150)
    .build()

/** Covers of the library have a place of their own, so that browsing never pushes them out. They stay when the others are cleared. */
// parity: library.covers-stay
private class LibraryCoverCache(private val libraryCache: DiskCache, private val browseCache: DiskCache) : DiskCache by browseCache {
    override fun openSnapshot(key: String): DiskCache.Snapshot? {
        libraryCache.openSnapshot(key)?.let { return it }
        val found = browseCache.openSnapshot(key) ?: return null
        if (key !in libraryCoverUrls) return found
        // It was looked at before it came to the library.
        libraryCache.openEditor(key)?.let { editor ->
            try {
                fileSystem.copy(found.metadata, editor.metadata)
                fileSystem.copy(found.data, editor.data)
                editor.commit()
            } catch (_: IOException) { editor.abort() }
        }
        return found
    }
    override fun openEditor(key: String) = if (key in libraryCoverUrls) libraryCache.openEditor(key) else browseCache.openEditor(key)
    override fun remove(key: String) = libraryCache.remove(key) or browseCache.remove(key)
    override fun shutdown() {
        libraryCache.shutdown()
        browseCache.shutdown()
    }
    companion object { @Volatile var libraryCoverUrls = emptySet<String>() }
}
fun setLibraryCoverUrls(covers: List<String>) { LibraryCoverCache.libraryCoverUrls = covers.toHashSet() }

/** A picture as its site sent it. */
suspend fun download(
    address: String, client: OkHttpClient = Web.client,
    /** Whether the user waits for it, as for the pages of the open chapter. */
    isAwaited: Boolean = false,
    /** From 0 to 1, for servers that say how much there is. */
    progress: ((Float) -> Unit)? = null,
): ByteArray {
    if (address.startsWith("${ExtensionImages.SCHEME}:")) return ExtensionImages.load(address, isAwaited)
    val uri = address.toUri()
    if (uri.scheme == "file") return withContext(Dispatchers.IO) { File(uri.path!!).readBytes() }
    return cachedOrDownload(address, client, isAwaited) { body -> if (progress == null) body.bytes() else Buffer().also { body.writeTo(it, progress) }.readByteArray() }
}

/** The same for a large file, which goes straight to the disk and never into memory as a whole. When it doesn't come, nothing stays. */
suspend fun download(address: String, to: File, client: OkHttpClient = Web.client, progress: (Float) -> Unit) = try {
    cachedOrDownload(address, client, isAwaited = false) { body -> to.sink().buffer().use { body.writeTo(it, progress) } }
} catch (e: Throwable) {
    to.delete()
    throw e
}

private suspend fun <T> cachedOrDownload(address: String, client: OkHttpClient, isAwaited: Boolean, read: (ResponseBody) -> T): T = try {
    withContext(Dispatchers.IO) {
        val call = client.newCall(Request.Builder().url(address).markAwaited(isAwaited).build())
        // Reading doesn't notice by itself that its result isn't needed any more.
        val watch = launch(start = CoroutineStart.UNDISPATCHED) { try { awaitCancellation() } finally { call.cancel() } }
        try {
            call.answer().use {
                if (Web.isSiteCheck(it)) throw CoreException.Challenge(it.request.url.toString())
                if (!it.isSuccessful) throw CoreException.Http(it.code.toUShort())
                read(it.body)
            }
        } finally { watch.cancel() }
    }
} catch (e: IOException) {
    currentCoroutineContext().ensureActive()
    throw e.core
}

private fun ResponseBody.writeTo(place: BufferedSink, progress: (Float) -> Unit) {
    val size = contentLength()
    var done = 0L
    var told = 0f
    while (true) {
        val count = source().read(place.buffer, 16_384)
        if (count < 0) return
        place.emitCompleteSegments()
        done += count
        val part = done.toFloat() / size
        if (size <= 0 || part < told + 0.02f) continue
        told = part
        progress(part.coerceAtMost(1f))
    }
}
