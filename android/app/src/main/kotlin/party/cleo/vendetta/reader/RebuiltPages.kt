package party.cleo.vendetta.reader

import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.max
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PageRebuilder

// Puts pages back together that a website glued into one image or cut in the middle.
// parity: reader.separate-pages

/** Has to be called when settings change. The chapter opens again at the same place if it gets other pages. */
fun ReaderModel.updateRebuilding() {
    val isOn = logErrors { app.core.rebuildsPages(tracker, item.id, direction) } ?: false
    if (isOn == rebuildsPages) return
    rebuildsPages = isOn
    session.forgetPageShapes()
    defaultMode = session.defaultMode()
    reopen()
}

/** Finds the first pages of a chapter that isn't visible yet. */
suspend fun ReaderModel.startRebuilding(chapter: ReaderChapter) {
    chapter.rebuilder = logErrors { app.core.pageRebuilder(tracker, item.id, chapter.id, chapter.images.map { it.cacheName }, rebuildsPages) }
    // The place can only be found among all pages.
    if (session.startsElsewhere(chapter.id, startPosition.takeIf { chapter === current }, chapter.wasEnteredFromEnd)) measureImages(chapter, isOpening = true) { true }
    setPages(chapter)
    chapter.pages = chapter.visiblePages
    chapter.pages.forEachIndexed { index, page -> page.index = index }
}
/** Finds the other pages while the first ones are read. */
fun ReaderModel.rebuildPages(chapter: ReaderChapter) {
    if (chapter.rebuilder?.isComplete() != false) return
    chapter.rebuildTask = readerScope.launch {
        measureImages(chapter) {
            // Usual pages are only downloaded as far ahead as always. Others need a look at the whole chapter.
            val place = if (chapter === current) page else 0
            chapter.rebuilder?.hasChanges() == true || chapter.pages.takeWhile { !it.isUndecided }.size - place < max(options.preloadPageCount.toInt(), 2)
        }
    }
}
/** Measures the images in their order. Those that aren't downloaded wait until [isNeeded]. [isOpening] means that nothing is visible yet. */
private suspend fun ReaderModel.measureImages(chapter: ReaderChapter, isOpening: Boolean = false, isNeeded: () -> Boolean) {
    val rebuilder = chapter.rebuilder ?: return
    loader.pin(chapter.images)
    try {
        for ((index, image) in chapter.images.withIndex()) {
            if (!rebuilder.needsMeasuring(index.toUInt())) continue
            var copy: GrayscaleImage? = null
            var isLoaded = false
            while (!isLoaded) {
                if (loader.isCached(image) || isNeeded()) {
                    val next = if (rebuilder.hasChanges()) chapter.images.drop(index + 1).take(2) else emptyList()
                    val error = try {
                        failure {
                            copy = loader.imageCopy(image, next)
                            isLoaded = true
                        }
                    } catch (_: CancellationException) {
                        // Only the download was canceled, such as when the page is loaded again.
                        currentCoroutineContext().ensureActive()
                        null
                    }
                    // Until the image can be had, reading goes on with the images as they are.
                    if (error != null && (isOpening || image.error != null) && rebuilder.pause()) showRebuiltPages(chapter)
                    if (error != null && isOpening) return
                }
                if (!isLoaded) delay(300)
            }
            val measured = copy
            var height = 0
            if (measured == null) failure { height = loader.imageSize(image).height }
            // Looking for pages takes too long for the main thread.
            val hasNewPages = withContext(Dispatchers.Default) {
                if (measured != null) rebuilder.measure(index.toUInt(), measured) else rebuilder.keepWhole(index.toUInt(), height.toUInt())
            }
            // First, as progress that is saved from now on refers to them.
            if (rebuilder.isComplete()) saveRebuiltPages(chapter)
            if (hasNewPages) showRebuiltPages(chapter)
        }
    } finally { loader.unpin(chapter.images) }
}
private fun ReaderModel.saveRebuiltPages(chapter: ReaderChapter) {
    val rebuilder = chapter.rebuilder ?: return
    if (!isPrivate) logErrors { app.core.saveRebuiltPages(tracker, item.id, chapter.id, rebuilder) }
}
private fun ReaderModel.setPages(chapter: ReaderChapter) {
    // A chapter can have the same image twice.
    val known = chapter.allPages.filter { it.pieces.isNotEmpty() }.groupByTo(mutableMapOf()) { it.cacheName }
    chapter.allPages = chapter.rebuilder?.pages()?.mapIndexed { index, plan ->
        val name = plan.cacheName
        val page = if (name == null) chapter.images[plan.pieces[0].image.toInt()]
        else known[name]?.removeLastOrNull() ?: ReaderPage(chapter.id, index, name, pieces = plan.pieces.map { chapter.images[it.image.toInt()] to it })
        page.sourceIndex = index
        page.isUndecided = !plan.isReady
        page
    } ?: chapter.images
    chapter.sourcePageCount = if (chapter.rebuilder?.isComplete() == false) 0 else chapter.allPages.size
    loadPageMarks(chapter)
}
private fun ReaderModel.showRebuiltPages(chapter: ReaderChapter) {
    if (!chapter.isReady) return
    val oldPage = if (chapter === current) chapter.pages.getOrNull(page) else null
    setPages(chapter)
    // The viewer goes to the page that shows the same, which isn't reading.
    if (oldPage != null && oldPage !in chapter.allPages) session.startSkimming()
    updateVisiblePages(chapter)
    loader.pagesDecided()
    // Paged viewers do that themselves, once no finger moves them.
    if (mode.isLongStrip()) oldPage?.let(::replacement)?.let { viewer?.goTo(it, 0.0) }
}
/** The page that begins with the same row of an image as [page], which isn't in the chapter anymore. Null if it still is. */
fun ReaderModel.replacement(page: ReaderPage): ReaderPage? {
    val chapter = chapter(page.chapter) ?: return null
    val image = chapter.images.indexOf(page.images.first())
    if (image < 0 || page in chapter.allPages) return null
    val index = chapter.rebuilder?.pageAt(image.toUInt(), page.pieces.firstOrNull()?.second?.rows?.start ?: 0u)?.toInt()
    return chapter.pages.find { it.sourceIndex == index }
}

// By hand

fun ReaderModel.canJoin(page: ReaderPage) = chapter(page.chapter)?.allPages?.getOrNull(page.sourceIndex + 1)?.let { !it.isUndecided && it.isVisible } == true
fun ReaderModel.hasRebuiltPages(page: ReaderPage) = chapter(page.chapter)?.rebuilder?.hasChanges() == true
suspend fun ReaderModel.joinWithNext(page: ReaderPage) = changePages(page, isWithNext = true) { rebuilder, _ -> rebuilder.joinWithNext(page.sourceIndex.toUInt()) }
/** [height] is the place of the line, from 0 to 1. */
suspend fun ReaderModel.split(page: ReaderPage, height: Double) = changePages(page) { rebuilder, sizes ->
    rebuilder.split(page.sourceIndex.toUInt(), height, page.images.mapNotNull { sizes[it]?.width?.toUInt() })
}
/** Whether the user wanted the original images, although the setting is on. */
fun ReaderModel.canRebuildAgain(page: ReaderPage) = rebuildsPages && !hasRebuiltPages(page) && chapter(page.chapter)?.rebuilder?.isByHand() == true
fun ReaderModel.rebuildAgain(page: ReaderPage) {
    val chapter = chapter(page.chapter) ?: return
    chapter.rebuilder?.restart()
    saveRebuiltPages(chapter)
    reopen()
}
suspend fun ReaderModel.showOriginalImages(page: ReaderPage) = changePages(page) { rebuilder, _ ->
    rebuilder.reset()
    true
}
private val ReaderPage.images get() = if (pieces.isEmpty()) listOf(this) else pieces.map { (image, _) -> image }
private suspend fun ReaderModel.changePages(page: ReaderPage, isWithNext: Boolean = false, change: (PageRebuilder, Map<ReaderPage, IntSize>) -> Boolean) {
    val chapter = chapter(page.chapter) ?: return
    val rebuilder = chapter.rebuilder ?: return
    val next = if (isWithNext) chapter.allPages.getOrNull(page.sourceIndex + 1) else null
    val sizes = mutableMapOf<ReaderPage, IntSize>()
    // The parts of a page can only be told by the size of their images.
    failure { for (image in page.images + next?.images.orEmpty()) sizes[image] = loader.imageSize(image) }?.let { return it.tell() }
    if (chapter !in openChapters) return
    for ((image, size) in sizes) rebuilder.setHeight(chapter.images.indexOf(image).toUInt(), size.height.toUInt())
    if (!change(rebuilder, sizes)) return
    saveRebuiltPages(chapter)
    val skipped = chapter.allPages.filter { it.isSkipped }
    val unpaired = chapter.allPages.filter { it in unpairedPages }
    showRebuiltPages(chapter)
    restoreMarks(skipped, unpaired, chapter)
}
