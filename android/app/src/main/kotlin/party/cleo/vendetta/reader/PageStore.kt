package party.cleo.vendetta.reader

import android.content.ComponentCallbacks2
import android.content.res.Configuration
import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.IntSize
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.components.Picture
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.HiddenPage
import party.cleo.vendetta.core.PageLook
import party.cleo.vendetta.core.isHiddenPage
import party.cleo.vendetta.design.download
import party.cleo.vendetta.downloads.progress
import party.cleo.vendetta.sources.SourceAccess

/** Fetches pages, keeps them on disk, and draws them. What is being looked at goes first. */
// parity: reader.loading
class PageStore {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /** Told when a page turns out to have another size than before. */
    var measured: (ReaderPage) -> Unit = {}
    /** What pages look like that shouldn't show, and what to tell about each that is found. */
    var hidden = emptyList<PageLook>()
    var foundHidden: (ReaderPage) -> Unit = {}
    /** Wanted by the overview, wherever the reader is. */
    private val small = mutableSetOf<String>()
    private val downloads = mutableMapOf<String, Deferred<Unit>>()
    private var queue = emptyList<ReaderPage>()
    private val drawing = mutableMapOf<String, Deferred<Picture>>()
    private val pictures = object : LruCache<String, Picture>(Room.PICTURES) {
        override fun sizeOf(key: String, value: Picture) = value.bytes
    }

    /** A while after the app was left, and when there is too little for everyone, only what is on screen stays. */
    private val pressure = object : ComponentCallbacks2 {
        override fun onTrimMemory(level: Int) {
            // Whoever only looks at another app for a moment finds the pages as they were.
            if (level != ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) clear()
        }
        @Deprecated("Android asks for it")
        override fun onLowMemory() = clear()
        override fun onConfigurationChanged(new: Configuration) {}
    }
    init { VendettaApp.context.registerComponentCallbacks(pressure) }
    private fun clear() {
        pictures.evictAll()
        thumbnails.evictAll()
    }

    private fun key(page: ReaderPage, treatment: Treatment) = "${page.file} $treatment"
    /** Downloads are elsewhere and say where. */
    private fun file(page: ReaderPage) = if (page.url == null) File(page.file) else PageFiles.path(page.file)
    private fun isKept(page: ReaderPage) = file(page).exists()

    fun ready(page: ReaderPage, treatment: Treatment): Picture? = pictures[key(page, treatment)]

    fun shows(page: ReaderPage, picture: Picture) = measure(page, picture.page)
    private fun measure(page: ReaderPage, size: IntSize) {
        val shape = page.shape
        page.size = size
        if (shape == null || abs(shape - page.shape!!) >= 0.002f) measured(page)
    }
    /** Knowing how tall pages are before they come into view keeps strips from growing under the finger. */
    private suspend fun measure(page: ReaderPage) {
        if (page.size != null) return
        val size = withContext(Dispatchers.IO) { size(file(page)) }
        if (size != null && page.size == null) measure(page, size)
    }

    /** Before it is drawn, so that a page that is loaded ahead is gone before anyone sees it. */
    private suspend fun check(page: ReaderPage) {
        if (hidden.isEmpty() || page.isChecked || !isKept(page)) return
        page.isChecked = true
        // What can't be read says so once it is drawn.
        val look = try { paint { look(file(page)) } } catch (_: CoreException) { null } ?: return
        if (isHiddenPage(look, hidden)) foundHidden(page)
    }
    /** Another one was hidden, so the pages that are here may look like it. */
    fun hide(look: PageLook, among: List<ReaderPage>) {
        hidden += look
        among.forEach { page ->
            page.isChecked = false
            if (isKept(page)) scope.launch { check(page) }
        }
    }
    /** What it looks like, and a small picture to recognise it by. Null when there is too little on it. */
    suspend fun look(page: ReaderPage): HiddenPage? {
        fetch(page)
        return paint {
            val look = look(file(page)) ?: return@paint null
            val size = size(file(page)) ?: throw notAPicture
            val small = decode(file(page), size, size.width * 480 / max(size.width, size.height)).becomes { onPaper() }
            HiddenPage(look, small.jpeg(70)).also { small.recycle() }
        }
    }

    suspend fun picture(page: ReaderPage, treatment: Treatment): Picture {
        ready(page, treatment)?.let { return it }
        fetch(page)
        val key = key(page, treatment)
        val task = drawing.getOrPut(key) { scope.async(painter) { drawSmaller(file(page), treatment) } }
        try {
            val picture = task.await()
            pictures.put(key, picture)
            measure(page, picture.page)
            return picture
        } catch (_: OutOfMemoryError) {
            throw tooLarge
        } catch (e: CoreException) {
            // Whatever was sent isn't a picture, so the next attempt has to ask again.
            if (page.url != null) file(page).delete()
            throw e
        } finally {
            if (task.isCompleted && drawing[key] === task) drawing.remove(key)
        }
    }

    /** Rather a little soft than not at all. */
    private fun drawSmaller(file: File, treatment: Treatment): Picture {
        val widest = if (treatment.fullSize) null else widest
        for (part in listOf(1, 2)) try { return draw(file, treatment, widest, Room.PIXELS / part) } catch (_: OutOfMemoryError) { clear() }
        return draw(file, treatment, widest, Room.PIXELS / 4)
    }

    /** As the source sent it. */
    suspend fun original(page: ReaderPage): ByteArray {
        fetch(page)
        return withContext(Dispatchers.IO) { file(page).readBytes() }
    }

    /** To use as a cover. Of a long strip only the piece around [middle], which is a part of its height. */
    suspend fun cover(page: ReaderPage, middle: Double): ByteArray {
        fetch(page)
        return paint {
            val size = size(file(page)) ?: throw notAPicture
            val whole = decode(file(page), size, size.within(1000)).becomes { onPaper() }
            val height = if (whole.height > whole.width * 2) whole.width * 3 / 2 else whole.height
            val top = (whole.height * middle - height / 2).toInt().coerceIn(0, whole.height - height)
            whole.becomes { part(0, top, width, height) }.run { jpeg(85).also { recycle() } }
        }
    }

    /** What is on screen of a page, as sharp as it is. Of a long one only a piece, because text isn't found in one that is too long. */
    suspend fun piece(page: ReaderPage, middle: Double): Bitmap {
        fetch(page)
        return paint {
            val size = size(file(page)) ?: throw notAPicture
            val whole = decode(file(page), size, size.within(2000)).becomes { onPaper() }
            if (whole.height <= whole.width * 5 / 2) return@paint whole
            val height = whole.width * 9 / 4
            whole.becomes { part(0, (this.height * middle - height / 2).toInt().coerceIn(0, this.height - height), width, height) }
        }
    }

    private val thumbnails = object : LruCache<String, ImageBitmap>(Room.THUMBNAILS) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
    fun readyThumbnail(page: ReaderPage, pixels: Int): ImageBitmap? = thumbnails["${page.file} $pixels"]
    /** The longest side gets this many pixels at most. */
    suspend fun thumbnail(page: ReaderPage, pixels: Int): ImageBitmap {
        readyThumbnail(page, pixels)?.let { return it }
        small += page.file
        try {
            // Pages to read go first.
            while (!isKept(page) && downloads.size >= 4) delay(150)
            fetch(page)
        } finally { small -= page.file }
        return paint {
            val size = size(file(page)) ?: throw notAPicture
            decode(file(page), size, size.width * pixels / max(size.width, size.height)).asImageBitmap()
        }.also { thumbnails.put("${page.file} $pixels", it) }
    }

    /** Loads these and nothing else, first ones first. */
    fun want(pages: List<ReaderPage>) {
        val files = pages.mapTo(mutableSetOf()) { it.file }
        downloads.filterKeys { it !in files && it !in small }.forEach { (file, task) ->
            downloads.remove(file)
            task.cancel()
        }
        val (kept, missing) = pages.filter { it.file !in downloads }.partition(::isKept)
        queue = missing
        kept.filter { it.size == null }.forEach { scope.launch { measure(it) } }
        if (hidden.isNotEmpty()) kept.filter { !it.isChecked }.forEach { scope.launch { check(it) } }
        next()
    }

    fun forget(page: ReaderPage) {
        downloads.remove(page.file)?.cancel()
        drawing.keys.filter { it.startsWith("${page.file} ") }.forEach { drawing.remove(it)?.cancel() }
        if (page.url != null) file(page).delete()
        for (cache in listOf(pictures, thumbnails)) cache.snapshot().keys.filter { it.startsWith("${page.file} ") }.forEach { cache.remove(it) }
        page.size = null
        page.isLoaded = false
        page.progress = 0f
        page.visit += 1
    }

    fun stop() {
        queue = emptyList()
        downloads.values.toList().forEach { it.cancel() }
        downloads.clear()
    }
    /** For good, unlike `stop`. */
    fun close() {
        stop()
        VendettaApp.context.unregisterComponentCallbacks(pressure)
        scope.cancel()
    }

    private fun next() {
        while (downloads.size < 4 && queue.isNotEmpty()) {
            val page = queue.first()
            queue = queue.drop(1)
            if (page.file !in downloads) download(page)
        }
    }

    private suspend fun fetch(page: ReaderPage) {
        if (!isKept(page)) (downloads[page.file] ?: download(page)).await()
    }

    private fun download(page: ReaderPage): Deferred<Unit> = scope.async {
        try {
            page.progress = 0f
            val body = download(page.url ?: throw IOException(T.android.theDownloadIsGone), client) { page.progress = it }
            withContext(Dispatchers.IO) { PageFiles.write(body, file(page)) }
            check(page)
            measure(page)
        } finally {
            if (downloads[page.file] === currentCoroutineContext().job) {
                downloads.remove(page.file)
                next()
            }
        }
    }.also { downloads[page.file] = it }

    companion object {
        /** A server may first have to fetch the page from a slow site. */
        private val client by lazy { SourceAccess.client.newBuilder().readTimeout(90, TimeUnit.SECONDS).build() }
        /** Several long strips at once would take more memory than some devices have. */
        private val painter = Dispatchers.Default.limitedParallelism(if (Room.isSmall) 1 else 2)
        private suspend fun <T> paint(work: () -> T): T = withContext(painter) { try { work() } catch (_: OutOfMemoryError) { throw tooLarge } }

        /** More than this can't be seen, even zoomed in a little. */
        private val widest get() = VendettaApp.context.resources.displayMetrics.run { min(widthPixels, heightPixels) * (if (Room.isSmall) 5 else 6) / 4 }
    }
}
