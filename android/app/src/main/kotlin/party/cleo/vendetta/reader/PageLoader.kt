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
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.Web
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.ErasedPage
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PartialMatch
import party.cleo.vendetta.core.SourceFault
import party.cleo.vendetta.core.ChapterCrop
import party.cleo.vendetta.core.CropPage
import party.cleo.vendetta.core.CropPlan
import party.cleo.vendetta.core.CropStrength
import party.cleo.vendetta.core.PageImage
import party.cleo.vendetta.core.PageLoadStage
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PageEraser
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.PageRetryTracker
import party.cleo.vendetta.core.isDoubleSpread
import party.cleo.vendetta.core.planJoinedPage
import party.cleo.vendetta.core.partThumbnail
import party.cleo.vendetta.core.PageCropPurpose
import party.cleo.vendetta.design.download

/** Downloads, caches and decodes pages. Visible pages come first. */
// parity: reader.loading
class PageLoader(/** Whether a reader is open that shows the pages. */ private val isAwaited: Boolean = true) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /** Called when the height ratio of a page changes. */
    var onSizeChanged: (ReaderPage) -> Unit = {}
    /** Pages with a height ratio below this are checked for a drawing across both halves. */
    var spreadDetectionRatio: Double? = null
    /** Called when hidden parts were erased from a page, or restored. */
    var onErased: (ReaderPage) -> Unit = {}
    /** Called when a hidden part is cut off at the edge of a page. Returns the neighboring page if it has to be checked again. */
    var onPartialMatch: (ReaderPage, PartialMatch) -> ReaderPage? = { _, _ -> null }
    /** Finds the hidden parts on pages. Null if nothing is hidden. */
    private var eraser: Deferred<PageEraser?>? = null
    /** Counts the changes of `eraser`. */
    private var eraserRevision = 0
    private val eraseTasks = mutableMapOf<String, Job>()
    private var eraseAllTask: Job? = null
    private class PendingInpaint(val page: ReaderPage, val erased: ErasedPage)
    /** Pages that show their hidden parts until these are inpainted. */
    private val pendingInpaints = mutableListOf<PendingInpaint>()
    private var inpaintTask: Job? = null
    /** In the order in which they are read. */
    @Volatile private var pagesToLoad = emptyList<ReaderPage>()
    /** Counts the calls of `load`. */
    @Volatile private var loadRevision = 0
    private class FailedPage(val page: ReaderPage, val error: CoreException, val retryTask: Job)
    /** Pages whose download failed, until the next attempt. */
    private val failedPages = mutableMapOf<String, FailedPage>()
    private val retryTracker = PageRetryTracker()
    /** Called when the image URLs of this chapter have expired. */
    var onUrlsExpired: (String) -> Unit = {}
    /** Pages whose thumbnails are visible, and images that are measured. Their downloads continue even if the pages aren't in `pagesToLoad`. */
    private val pinnedDownloads = mutableListOf<String>()
    private val downloads = mutableMapOf<String, Job>()
    private var queue = emptyList<ReaderPage>()
    /** Pages to decode before they are visible. */
    private var pagesToDecode = emptyMap<ReaderPage, RenderOptions>()
    /** The borders of the pages, by chapter and crop strength. */
    private val chapterCrops = mutableMapOf<Pair<String, CropStrength>, ChapterCrop>()
    private val decodeAheadTasks = mutableMapOf<String, Job>()
    private val decodeTasks = mutableMapOf<String, Deferred<DecodedPage?>>()
    private val decodedPages = object : LruCache<String, DecodedPage>(MemoryLimits.DECODED_PAGE_CACHE_BYTES) {
        override fun sizeOf(key: String, value: DecodedPage) = value.bytes
    }

    /** Keeps only the visible pages when memory is low, or some time after the user left the app. */
    private val memoryCallbacks = object : ComponentCallbacks2 {
        override fun onTrimMemory(level: Int) {
            // Not immediately after switching to another app, as the user may come back soon.
            if (level != ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) clear()
        }
        @Deprecated("Android asks for it")
        override fun onLowMemory() = clear()
        override fun onConfigurationChanged(new: Configuration) {}
    }
    init { VendettaApp.context.registerComponentCallbacks(memoryCallbacks) }
    private fun clear() {
        decodedPages.evictAll()
        thumbnails.evictAll()
        Inpainting.unload()
    }

    private fun cacheKey(page: ReaderPage, options: RenderOptions) = "${page.cacheName} ${page.erasedCopyName.orEmpty()} $options"
    /** Downloaded pages have a path instead of a name in the cache. */
    private fun file(page: ReaderPage) = if (page.url == null && page.pieces.isEmpty()) File(page.cacheName) else PageFiles.path(page.cacheName)
    /** The original file, or the copy without hidden parts. */
    private fun visibleFile(page: ReaderPage) = page.erasedCopyName?.let { PageFiles.erasedCopyPath(page.cacheName, it) } ?: file(page)
    fun isCached(page: ReaderPage) = file(page).exists()

    fun cachedPage(page: ReaderPage, options: RenderOptions): DecodedPage? = decodedPages[cacheKey(page, options)]

    fun updateMetadata(page: ReaderPage, decodedPage: DecodedPage) {
        page.gaps = decodedPage.gaps
        page.panels = decodedPage.panels
        setSize(page, decodedPage.pageSize)
    }
    private fun setSize(page: ReaderPage, size: IntSize) {
        val previousRatio = page.heightRatio
        page.size = size
        if (previousRatio == null || abs(previousRatio - page.heightRatio!!) >= 0.002f) onSizeChanged(page)
    }
    /** Measures the first cached pages before a chapter shows, to choose its mode. [waitsForDownload] gives two pages up to 0.9 seconds to load. */
    suspend fun measureFirstPages(pages: List<ReaderPage>, waitsForDownload: Boolean) {
        val decided = pages.filter { !it.isUndecided }
        val awaited = if (waitsForDownload) decided.take(2) else emptyList()
        awaited.filter { !isCached(it) && it.cacheName !in downloads }.forEach(::startDownload)
        for (step in 1..30) if (awaited.all(::isCached)) break else delay(30)
        val first = decided.take(5)
        val sizes = withContext(Dispatchers.IO) { first.map { imageSize(file(it)) } }
        first.zip(sizes).forEach { (page, size) -> if (size != null && page.size == null) setSize(page, size) }
    }
    /** Reads the size of a page before it is visible, so that a long strip doesn't jump while scrolling. */
    private suspend fun measure(page: ReaderPage) {
        if (page.isUndecided) return
        val size = if (page.size == null) withContext(Dispatchers.IO) { imageSize(visibleFile(page)) } else null
        if (size != null && page.size == null) setSize(page, size)
        // parity: reader.whole-drawings
        if (needsSpreadDetection(page)) page.isDoubleSpread = withContext(Dispatchers.IO) { grayscaleCopy(visibleFile(page))?.let(::isDoubleSpread) } ?: true
    }
    private fun needsSpreadDetection(page: ReaderPage) = page.isDoubleSpread == null && (page.heightRatio ?: 1f) < (spreadDetectionRatio ?: 0.0)

    // Hiding

    /** Erases other hidden parts from now on. [pages] are the open pages, which are checked again in this order. */
    fun setEraser(eraser: Deferred<PageEraser?>?, pages: List<ReaderPage>) {
        if (eraser == null && this.eraser == null) return
        this.eraser = eraser
        eraserRevision += 1
        pendingInpaints.clear()
        for (page in pages) {
            page.neighborPartialMatches = emptyList()
            // If the file is missing, no check is possible, but nothing is hidden on the page anymore either.
            if (eraser == null && !isCached(page)) applyEraseResult(null, page)
        }
        eraseAllTask?.cancel()
        eraseAllTask = scope.launch { pages.forEach { eraseHiddenParts(it) } }
    }

    /** Has to run before the page is decoded, so that hidden parts are never visible. */
    private suspend fun eraseHiddenParts(page: ReaderPage) {
        // The system may have deleted the copy.
        if (page.erasedCopyName != null && !visibleFile(page).exists()) page.checkedRevision = -1
        while (page.checkedRevision != eraserRevision && isCached(page) && !page.isDiscarded && !page.isUndecided) eraseTasks.getOrPut(page.cacheName) {
            val revision = eraserRevision
            val eraser = eraser
            val neighborPartialMatches = page.neighborPartialMatches
            scope.launch(start = CoroutineStart.LAZY) {
                val result = eraser?.await()?.let { PageCleaner.clean(page.cacheName, file(page), it, neighborPartialMatches) }
                val erased = result?.pageToInpaint
                if (erased != null && revision == eraserRevision && neighborPartialMatches == page.neighborPartialMatches) {
                    page.checkedRevision = -1
                    val job = PendingInpaint(page, erased)
                    queueInpainting(job)
                    // Fast phones finish within this time, and the page never shows the hidden part.
                    withTimeoutOrNull(700) { while (job in pendingInpaints) delay(30) }
                }
                if (page.isDiscarded) return@launch
                eraseTasks.remove(page.cacheName)
                // The hidden parts may have changed, or the page was inpainted meanwhile.
                if (revision == eraserRevision && neighborPartialMatches == page.neighborPartialMatches && page.checkedRevision != eraserRevision) applyEraseResult(result, page)
            }
        }.join()
    }
    private fun applyEraseResult(result: PageCleaner.Result?, page: ReaderPage) {
        val old = page.erasedCopyName to page.isEmpty
        page.checkedRevision = eraserRevision
        page.erasedCopyName = result?.name
        page.isEmpty = result?.isEmpty == true
        page.erasedHashes = result?.found.orEmpty()
        for (match in result?.partialMatches.orEmpty()) {
            val next = onPartialMatch(page, match) ?: continue
            next.checkedRevision = -1
            scope.launch { eraseHiddenParts(next) }
        }
        if (old == page.erasedCopyName to page.isEmpty) return
        // A visible page keeps its size until the new image is decoded.
        if (!page.isLoaded) page.size = null
        onErased(page)
    }

    /** Inpaints one page at a time, in reading order. */
    private fun queueInpainting(job: PendingInpaint) {
        pendingInpaints.removeAll { it.page === job.page }
        pendingInpaints += job
        if (inpaintTask?.isActive == true) return
        inpaintTask = scope.launch {
            while (true) {
                val next = pendingInpaints.minByOrNull { pagesToLoad.indexOf(it.page).toUInt() } ?: break
                val result = PageCleaner.inpaint(next.page.cacheName, file(next.page), next.erased)
                // The hidden parts may have changed meanwhile.
                if (next !in pendingInpaints) continue
                if (result != null) applyEraseResult(result, next.page)
                pendingInpaints -= next
            }
        }
    }

    /** Makes sure that the file is cached and its hidden parts are erased. */
    private suspend fun prepareFile(page: ReaderPage, waitsForRetry: Boolean = false) {
        while (page.isUndecided) delay(50)
        fetch(page, waitsForRetry)
        page.stage = PageLoadStage.OPENING
        eraseHiddenParts(page)
    }

    /** A small grayscale copy to compare the page with others. */
    suspend fun grayscaleCopy(page: ReaderPage): GrayscaleImage {
        prepareFile(page)
        return decodeInBackground { grayscaleCopy(visibleFile(page)) ?: throw notAnImageError }
    }

    /** Downloads of these images continue, wherever the user is in the chapter. */
    fun pin(images: List<ReaderPage>) { pinnedDownloads += images.map { it.cacheName } }
    fun unpin(images: List<ReaderPage>) = images.forEach { pinnedDownloads.remove(it.cacheName) }
    /** A small grayscale copy of an image from the source, before it is known which pages it has. Null for animated images. Meanwhile, [next] are downloaded, too. */
    suspend fun imageCopy(image: ReaderPage, next: List<ReaderPage>): GrayscaleImage? {
        next.filter { !isCached(it) && it.cacheName !in downloads && it.cacheName !in failedPages }.forEach(::startDownload)
        fetch(image, waitsForRetry = false)
        return decodeInBackground { grayscaleCopy(file(image)) }
    }

    /** The size of an image from the source. */
    suspend fun imageSize(image: ReaderPage): IntSize {
        fetch(image, waitsForRetry = false)
        return withContext(Dispatchers.IO) { imageSize(file(image)) } ?: throw notAnImageError
    }

    /** The uncropped page, a grayscale copy to find edges in, and the file of both. */
    suspend fun loadForErasing(page: ReaderPage): Triple<DecodedPage, GrayscaleImage, File> {
        prepareFile(page)
        val file = visibleFile(page)
        return decodeInBackground { Triple(decodeWithinMemory(file, RenderOptions()), grayscaleCopy(file) ?: throw notAnImageError, file) }
    }
    /** A small JPEG image of an area, for the list of hidden parts. */
    suspend fun croppedThumbnail(file: File, area: PixelRect): ByteArray = decodeInBackground {
        val size = imageSize(file) ?: throw notAnImageError
        val page = decode(file, size, size.fittingWidth(size.width)).replacingWith { onWhiteBackground() }
        val thumbnail = partThumbnail(area, page.width.toUInt(), page.height.toUInt(), size.width.toUInt())
        page.replacingWith { thumbnail.area.run { cropped(x.toInt(), y.toInt(), width.toInt(), height.toInt()) } }
            .replacingWith { Bitmap.createScaledBitmap(this, thumbnail.width.toInt(), thumbnail.height.toInt(), true) }.run { jpegData(70).also { recycle() } }
    }

    /** Retries until it succeeds or is canceled. Meanwhile, `page.error` has the error. */
    suspend fun decodedPage(page: ReaderPage, options: RenderOptions): DecodedPage {
        while (true) {
            cachedPage(page, options)?.let { return it }
            prepareFile(page, waitsForRetry = true)
            val file = visibleFile(page)
            val key = cacheKey(page, options)
            // Null means that the error was handled already.
            val decodedPage = decodeTasks.getOrPut(key) { scope.async { decode(page, options, file, key) } }.await() ?: continue
            // More was hidden meanwhile, which is still visible in this image.
            if (file != visibleFile(page)) continue
            updateMetadata(page, decodedPage)
            return decodedPage
        }
    }
    private suspend fun decode(page: ReaderPage, options: RenderOptions, file: File, key: String): DecodedPage? {
        val revision = loadRevision
        try {
            waitForNeighbor(page, options)
            val croppedOptions = withChapterCrop(page, options)
            val decodedPage = withContext(decodeDispatcher) {
                // Other pages may have become more important. A visible page requests it again.
                if (revision != loadRevision && pagesToLoad.isNotEmpty() && page !in pagesToLoad) throw CancellationException()
                decodeWithinMemory(file, croppedOptions)
            }
            decodedPages.put(key, decodedPage)
            retryTracker.recordSuccess(page.cacheName)
            page.error = null
            return decodedPage
        } catch (_: OutOfMemoryError) {
            handleFailure(page, outOfMemoryError)
        } catch (e: CoreException) {
            if (e is CoreException.Source && e.fault == SourceFault.FILE_TOO_LARGE) {
                if (!page.isDiscarded) handleFailure(page, e)
                return null
            }
            // The file isn't an image, so it has to be downloaded again. Not if just the copy without hidden parts was deleted.
            if (!page.isDiscarded && file == visibleFile(page) && file.exists()) {
                deleteFile(page)
                handleFailure(page, null)
            }
        } finally {
            if (decodeTasks[key] === currentCoroutineContext().job) decodeTasks.remove(key)
        }
        return null
    }

    /** Uses a lower resolution if there isn't enough memory. */
    private fun decodeWithinMemory(file: File, options: RenderOptions): DecodedPage {
        val maxWidth = if (options.fullSize) null else maxWidth
        for (divisor in listOf(1, 2)) try { return decodePage(file, options, maxWidth, MemoryLimits.MAX_PAGE_PIXELS / divisor) } catch (_: OutOfMemoryError) { clear() }
        return decodePage(file, options, maxWidth, MemoryLimits.MAX_PAGE_PIXELS / 4)
    }

    // parity: reader.crop-alike
    /** The border can only be the same on both pages of a pair if both are here. A page never waits long for the other one. */
    private suspend fun waitForNeighbor(page: ReaderPage, options: RenderOptions) {
        val neighbor = pagesToLoad.firstOrNull { it.chapter == page.chapter && it.sourceIndex == options.neighbor?.toInt() } ?: return
        withTimeoutOrNull(3000) { while (!isCached(neighbor) && neighbor.cacheName !in failedPages) delay(50) }
    }
    /** Adds how much to cut off this page so that it matches its chapter. Before a page that nobody waits for, the next ones are measured, too. */
    suspend fun withChapterCrop(page: ReaderPage, options: RenderOptions): RenderOptions {
        val processing = options.processing
        if (!processing.matchesChapter) return options
        val crop = chapterCrops.getOrPut(page.chapter to processing.cropStrength) { ChapterCrop(processing.cropStrength) }
        val nextPages = pagesToLoad.filter { it.chapter == page.chapter && it !== page && !it.isUndecided && isCached(it) }
        val neighbor = nextPages.filter { options.neighbor == it.sourceIndex.toUInt() }
        val isVisible = pagesToLoad.firstOrNull().let { it == null || it === page || it in neighbor }
        for (measuredPage in listOf(page) + neighbor + if (isVisible) emptyList() else nextPages.take(8)) {
            val index = measuredPage.sourceIndex.toUInt()
            if (crop.isMeasured(index)) continue
            val file = visibleFile(measuredPage)
            decodeInBackground { grayscaleCopy(file) }?.let { crop.measure(index, it) }
        }
        return options.copy(processing = processing.copy(margins = crop.margins(page.sourceIndex.toUInt(), options.neighbor)))
    }

    // parity: reader.zoom
    /** For zooming in. Not cached, as it takes as much memory as several pages. Null if the file has no higher resolution. */
    suspend fun fullResolutionPage(page: ReaderPage, options: RenderOptions, current: DecodedPage): DecodedPage? {
        val croppedOptions = withChapterCrop(page, options)
        return withContext(decodeDispatcher) {
            try { decodePage(visibleFile(page), croppedOptions, maxWidth * 5 / 2, MemoryLimits.MAX_PAGE_PIXELS / 2) } catch (_: OutOfMemoryError) { null } catch (_: CoreException) { null }
        }?.takeIf { it.size.width > current.size.width }
    }

    /** The image file, without the hidden parts. */
    suspend fun originalData(page: ReaderPage): ByteArray {
        prepareFile(page)
        return withContext(Dispatchers.IO) { visibleFile(page).readBytes() }
    }

    /** Scaled down and cropped for a cover. [centerY] is the center of the crop, from 0 to 1. */
    suspend fun cover(page: ReaderPage, centerY: Double): ByteArray {
        prepareFile(page)
        return decodeInBackground { coverImage(visibleFile(page), centerY) }
    }

    /** The visible part of a long page, or the whole page, in full resolution. Text recognition fails for very long images. */
    suspend fun visibleCrop(page: ReaderPage, centerY: Double): Bitmap {
        prepareFile(page)
        return decodeInBackground {
            val size = imageSize(visibleFile(page)) ?: throw notAnImageError
            decode(visibleFile(page), size, size.fittingWidth(2000)).replacingWith { onWhiteBackground() }.replacingWith { cropAround(centerY, PageCropPurpose.SAVING) }
        }
    }

    suspend fun crop(files: List<File>, sizes: List<CropPage>, plan: CropPlan): ByteArray = decodeInBackground { cropPages(files, sizes, plan) }

    /** The visible crop as JPEG data for a favorite page. */
    suspend fun favoriteImage(page: ReaderPage, centerY: Double): ByteArray {
        val image = visibleCrop(page, centerY)
        return decodeInBackground { image.run { jpegData(90).also { recycle() } } }
    }

    private val thumbnails = object : LruCache<String, ImageBitmap>(MemoryLimits.THUMBNAIL_CACHE_BYTES) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
    fun cachedThumbnail(page: ReaderPage, pixels: Int): ImageBitmap? = thumbnails["${page.cacheName} ${page.erasedCopyName.orEmpty()} $pixels"]
    /** [pixels] is the maximum length of the longer side. */
    suspend fun thumbnail(page: ReaderPage, pixels: Int): ImageBitmap {
        cachedThumbnail(page, pixels)?.let { return it }
        val names = listOf(page.cacheName) + page.pieces.map { (image, _) -> image.cacheName }
        pinnedDownloads += names
        try {
            // Pages to read have priority.
            while (!isCached(page) && downloads.size >= 4) delay(150)
            prepareFile(page, waitsForRetry = true)
        } finally { names.forEach { pinnedDownloads.remove(it) } }
        return decodeInBackground {
            val size = imageSize(visibleFile(page)) ?: throw notAnImageError
            decode(visibleFile(page), size, size.width * pixels / max(size.width, size.height)).asImageBitmap()
        }.also { thumbnails.put("${page.cacheName} ${page.erasedCopyName.orEmpty()} $pixels", it) }
    }

    /** Loads these pages in this order and cancels other downloads. [pagesToDecode] are also decoded before they are visible. */
    fun load(pages: List<ReaderPage>, pagesToDecode: Map<ReaderPage, RenderOptions>) {
        pagesToLoad = pages
        loadRevision++
        this.pagesToDecode = pagesToDecode
        decodeAheadTasks.filterKeys { file -> pagesToDecode.keys.none { it.cacheName == file } }.forEach { (file, job) ->
            decodeAheadTasks.remove(file)
            job.cancel()
        }
        val files = pages.flatMapTo(mutableSetOf()) { page -> listOf(page.cacheName) + page.pieces.map { (image, _) -> image.cacheName } }
        downloads.filterKeys { it !in files && it !in pinnedDownloads }.forEach { (file, task) ->
            downloads.remove(file)
            task.cancel()
        }
        // The end of an image that waits for the next one is left out.
        val (cached, missing) = pages.filter { it.cacheName !in downloads && !(it.isUndecided && it.pieces.isNotEmpty()) }.partition(::isCached)
        // Failed downloads are retried separately.
        queue = missing.filter { it.cacheName !in failedPages }
        queue.forEach { it.stage = PageLoadStage.QUEUED }
        cached.filter { it.size == null || it.checkedRevision != eraserRevision || needsSpreadDetection(it) }.forEach {
            scope.launch {
                eraseHiddenParts(it)
                measure(it)
            }
        }
        startNextDownloads()
        pagesToDecode.keys.forEach(::decodeAhead)
    }
    /** Has to be called when pages are decided that may be in use. */
    fun pagesDecided() = load(pagesToLoad, pagesToDecode)
    /** Does nothing until the page is downloaded. */
    private fun decodeAhead(page: ReaderPage) {
        val options = pagesToDecode[page] ?: return
        if (page.cacheName in decodeAheadTasks || !isCached(page) || cachedPage(page, options) != null) return
        val job = scope.launch(start = CoroutineStart.LAZY) {
            // The visible page has to be decoded first. Otherwise it would wait for this one.
            val visible = pagesToLoad.firstOrNull() ?: page
            for (step in 1..60) if (visible.isLoaded) break else delay(30)
            // The error is reported when the page becomes visible.
            try { failure { decodedPage(page, options) } } finally { decodeAheadTasks.remove(page.cacheName, currentCoroutineContext().job) }
        }
        decodeAheadTasks[page.cacheName] = job
        job.start()
    }

    /** Deletes the files of a page, so that it is downloaded again. */
    fun reload(page: ReaderPage) {
        page.pieces.forEach { (image, _) -> reload(image) }
        downloads.remove(page.cacheName)?.cancel()
        decodeTasks.keys.filter { it.startsWith("${page.cacheName} ") }.forEach { decodeTasks.remove(it)?.cancel() }
        deleteFile(page)
        chapterCrops.clear()
        for (cache in listOf(decodedPages, thumbnails)) cache.snapshot().keys.filter { it.startsWith("${page.cacheName} ") }.forEach { cache.remove(it) }
        page.size = null
        page.isLoaded = false
        page.progress = 0f
        page.error = null
        failedPages.remove(page.cacheName)?.retryTask?.cancel()
        page.reloadToken += 1
    }

    /** Keeps downloaded pages, but not their copies without hidden parts. */
    private fun deleteFile(page: ReaderPage) {
        page.erasedCopyName?.let { PageFiles.erasedCopyPath(page.cacheName, it).delete() }
        if (page.url != null || page.pieces.isNotEmpty()) file(page).delete()
        page.erasedCopyName = null
        page.checkedRevision = if (eraser == null) eraserRevision else -1
    }

    /** Has to be called when the chapters of these pages are closed. */
    fun cancel(pages: List<ReaderPage>) {
        pages.forEach { it.isDiscarded = true }
        queue = emptyList()
        pagesToLoad = emptyList()
        pagesToDecode = emptyMap()
        chapterCrops.clear()
        pendingInpaints.clear()
        eraseAllTask?.cancel()
        val jobs = downloads.values + eraseTasks.values + decodeTasks.values + decodeAheadTasks.values + failedPages.values.map { it.retryTask }
        for (map in listOf(downloads, eraseTasks, decodeTasks, decodeAheadTasks, failedPages)) map.clear()
        jobs.forEach { it.cancel() }
    }
    /** After this, the loader can't be used anymore. */
    fun close(pages: List<ReaderPage>) {
        cancel(pages)
        VendettaApp.context.unregisterComponentCallbacks(memoryCallbacks)
        scope.cancel()
    }

    private fun startNextDownloads() {
        while (downloads.size < 4 && queue.isNotEmpty()) {
            val page = queue.first()
            queue = queue.drop(1)
            if (page.cacheName !in downloads && !isCached(page)) startDownload(page)
        }
    }

    private suspend fun fetch(page: ReaderPage, waitsForRetry: Boolean) {
        while (true) {
            if (page.isDiscarded) throw CancellationException()
            val failedPage = failedPages[page.cacheName]
            if (failedPage != null) {
                if (!waitsForRetry) throw failedPage.error
                failedPage.retryTask.join()
            } else if (isCached(page)) return
            else {
                val job = downloads[page.cacheName] ?: startDownload(page)
                job.join()
                // Canceled in favor of a more important page.
                if (job.isCancelled) throw CancellationException()
            }
            currentCoroutineContext().ensureActive()
        }
    }

    private fun startDownload(page: ReaderPage): Job {
        page.stage = PageLoadStage.DOWNLOADING
        val job = scope.launch(start = CoroutineStart.LAZY) {
            val error = failure { if (page.pieces.isEmpty()) loadFile(page) else join(page) }
            downloads.remove(page.cacheName)
            if (error != null) handleFailure(page, error)
            // The next download can start, even if nothing awaits this task.
            startNextDownloads()
            if (error != null) return@launch
            eraseHiddenParts(page)
            measure(page)
            decodeAhead(page)
        }
        downloads[page.cacheName] = job
        job.start()
        return job
    }

    private suspend fun loadFile(page: ReaderPage) {
        val job = currentCoroutineContext()
        page.progress = 0f
        val timeout = retryTracker.timeout(page.cacheName, page.isDirect).toLong()
        val clientWithTimeout = client.newBuilder().connectTimeout(timeout, TimeUnit.SECONDS).readTimeout(timeout, TimeUnit.SECONDS).build()
        val body = try {
            download(page.url ?: throw CoreException.Plugin(T.downloads.pageNotHere), clientWithTimeout, isAwaited) {
                job.ensureActive()
                page.progress = it
            }
        } catch (_: OutOfMemoryError) { throw outOfMemoryError }
        withContext(Dispatchers.IO) { PageFiles.write(body, file(page)) }
    }

    // parity: reader.separate-pages
    /** Writes a page that is joined from parts of images into a file of its own. After that, it is like any other page. */
    private suspend fun join(page: ReaderPage) {
        val images = page.pieces.map { (image, _) -> image }
        for (image in images) while (!isCached(image)) try { fetch(image, waitsForRetry = false) } catch (e: CancellationException) {
            // Only the download of the image was canceled.
            currentCoroutineContext().ensureActive()
            if (image.isDiscarded) throw e
        }
        val files = images.map(::file)
        val sizes = withContext(Dispatchers.IO) { files.map(::imageSize) }.mapIndexed { index, size ->
            // It has to be downloaded again.
            if (size == null) deleteFile(images[index])
            CropPage((size ?: throw notAnImageError).width.toUInt(), size.height.toUInt())
        }
        val data = crop(files, sizes, planJoinedPage(page.pieces.map { (_, piece) -> piece }, sizes))
        withContext(Dispatchers.IO) { PageFiles.write(data, file(page)) }
    }

    // Failures

    // parity: reader.retries
    /** Schedules the next attempt. [error] is null if the file isn't an image. */
    private fun handleFailure(page: ReaderPage, error: CoreException?) {
        val failure = retryTracker.recordFailure(page.chapter, page.cacheName, error, isDownloaded = !page.isFromSource)
        val pageError = error ?: notAnImageError
        page.stage = PageLoadStage.RETRYING
        if (failure.showsError) page.error = pageError
        page.isMissing = failure.isMissing
        failedPages[page.cacheName]?.retryTask?.cancel()
        val retryTask = scope.launch(start = CoroutineStart.LAZY) {
            failure.retryAfterSeconds?.let { delay((it * 1000).toLong()) } ?: awaitCancellation()
            retry(page)
        }
        failedPages[page.cacheName] = FailedPage(page, pageError, retryTask)
        retryTask.start()
        if (failure.needsNewUrls) onUrlsExpired(page.chapter)
    }
    private fun retry(page: ReaderPage) {
        failedPages.remove(page.cacheName)?.retryTask?.cancel()
        // Pages that aren't needed anymore aren't loaded again.
        if (page in pagesToLoad && !isCached(page)) {
            page.stage = PageLoadStage.QUEUED
            queue = listOf(page) + queue
            startNextDownloads()
        }
    }
    /** Retries all failed pages immediately. */
    fun retryAll() {
        retryTracker.reset()
        retry(failedPages.values.map { it.page })
    }
    /** Has to be called when these pages have new URLs. */
    fun urlsRenewed(pages: List<ReaderPage>) {
        retryTracker.replacePages(pages.firstOrNull()?.chapter ?: return, pages.map { it.cacheName })
        retry(pages.filter { it.cacheName in failedPages })
    }
    private fun retry(pages: List<ReaderPage>) = pages.forEach {
        it.error = null
        retry(it)
    }

    companion object {
        private val client get() = Web.client
        /** Decoding several long strips at once would need more memory than some devices have. */
        private val decodeDispatcher = Dispatchers.Default.limitedParallelism(if (MemoryLimits.isLowMemoryDevice) 1 else 2)
        private suspend fun <T> decodeInBackground(work: () -> T): T = withContext(decodeDispatcher) { try { work() } catch (_: OutOfMemoryError) { throw outOfMemoryError } }

        /** Downloads pages before the reader is open. */
        suspend fun preload(chapter: String, pages: List<PageImage>) {
            val loader = PageLoader(isAwaited = false)
            val all = pages.mapIndexed { index, page -> ReaderPage(chapter, index, page) }
            try { all.forEach { loader.fetch(it, waitsForRetry = false) } } finally { loader.close(all) }
        }

        /** A higher resolution isn't visible, even when zoomed in a little. */
        private val maxWidth get() = VendettaApp.context.resources.displayMetrics.run { min(widthPixels, heightPixels) * (if (MemoryLimits.isLowMemoryDevice) 5 else 6) / 4 }
    }
}
