package party.cleo.vendetta.reader

import androidx.compose.ui.geometry.Offset
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.PartialMatch
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.ImageHash
import party.cleo.vendetta.core.ReaderNotice
import party.cleo.vendetta.core.EraseArea
import party.cleo.vendetta.core.mapAreaToPage
import party.cleo.vendetta.core.RepeatedPart
import party.cleo.vendetta.core.pagesToCompare
import party.cleo.vendetta.core.findEraseTarget
import party.cleo.vendetta.settings.AppSettings

/** A page on which the user selects an area to hide in all chapters. [file] is the decoded file, and [area] the suggested area in its pixels. */
class EraseDraft(val file: File, val page: DecodedPage, val copy: GrayscaleImage, val area: PixelRect)

/** Has to be called when the hidden parts or the availability of inpainting may have changed. */
// parity: reader.hide-page
fun ReaderModel.updateHiddenParts() {
    val hiddenPages = logErrors { app.core.hiddenPages() }.orEmpty().map { it.hash }
    if (hiddenPages == hiddenHashes && canInpaint == Inpainting.isReady) return
    hiddenHashes = hiddenPages
    canInpaint = Inpainting.isReady
    // The visible page first, then the pages after it, then those before it.
    val pages = openChapters.flatMap { it.allPages }
    val currentIndex = sourceIndex(page)
    val start = pages.indexOfFirst { it.chapter == current.id && it.sourceIndex >= currentIndex }.coerceAtLeast(0)
    val canInpaint = canInpaint
    // Preparing the eraser takes too long for the main thread.
    val eraser = if (hiddenPages.isEmpty()) null else readerScope.async(Dispatchers.Default) { logErrors { app.core.createPageEraser(canInpaint) } }
    loader.setEraser(eraser, pages.drop(start) + pages.take(start).reversed())
}

/** Shows a page again after hidden parts were erased or restored. */
fun ReaderModel.pageErased(page: ReaderPage) {
    chapter(page.chapter)?.let(::updateVisiblePages)
    // Otherwise pages further away would change their size when they become visible.
    if (page.isLoaded && !page.isEmpty) readerScope.launch { failure { loader.decodedPage(page, renderOptions(neighbor = neighbor(page))) } }
}

/** Tells the neighboring page that a hidden part is cut off at the edge, as the rest alone may be too small to be recognized. Returns that page if this is new. */
fun ReaderModel.shareNeighborMatch(page: ReaderPage, match: PartialMatch): ReaderPage? {
    val neighborIndex = page.sourceIndex + if (match.isOnPreviousPage) -1 else 1
    val next = chapter(page.chapter)?.allPages?.find { it.sourceIndex == neighborIndex } ?: return null
    if (next.neighborPartialMatches.any { it.hash == match.hash && it.isOnPreviousPage == match.isOnPreviousPage }) return null
    next.neighborPartialMatches += match
    return next
}

/** The user rubbed over an area of a page. */
fun ReaderModel.pageRubbed(page: ReaderPage, region: PageRegion, area: EraseArea) {
    if (eraseDraft != null || menuPage != null || !page.isLoaded) return
    readerScope.launch { failure { selectArea(page, region, area) }?.tell() }
}

/** Opens the screen to hide an area of a page. [area] is relative to the visible region, from 0 to 1. Null means the whole page. */
suspend fun ReaderModel.selectArea(page: ReaderPage, region: PageRegion, area: EraseArea?) {
    val (decodedPage, copy, file) = loader.loadForErasing(page)
    val target = if (area == null) PixelRect(0u, 0u, copy.originalWidth, copy.originalHeight)
        else {
            val processing = loader.withChapterCrop(page, renderOptions(region, neighbor(page))).processing
            app.runInBackground { findEraseTarget(copy, mapAreaToPage(copy, area, region, processing)) }
        }
    // The user may have opened another chapter meanwhile.
    if (eraseDraft != null || openChapters.none { page in it.allPages }) return
    switchAutomatic(false)
    dismissNotice(ReaderNotice.EraseHint)
    eraseDraft = EraseDraft(file, decodedPage, copy, target)
}

/** Offers to hide what is repeated at the end of a chapter, such as credits and banners. Has to be called when the end is visible. */
// parity: reader.repeats
fun ReaderModel.checkRepeatedParts(chapter: ReaderChapter) {
    if (!options.asksAboutRepeatedPages || isPrivate || chapter.isEndCompared) return
    chapter.isEndCompared = true
    val pages = pagesToCompare(chapter.sourcePageCount.toUInt())
    readerScope.launch {
        failure {
            val copies = pages.mapNotNull { chapter.allPages.getOrNull(it.toInt()) }.map { loader.grayscaleCopy(it) }
            val parts = app.runInBackground { findRepeatedParts(tracker, item.id, chapter.id, pages, copies) }
            if (parts.isNotEmpty()) showNotice(ReaderNotice.PartsRepeated(chapter.chapter, parts))
        }
    }
}
/** Hides parts of a chapter's pages in all chapters. */
suspend fun ReaderModel.hide(parts: List<RepeatedPart>, chapter: ReaderChapter) {
    val hashes = parts.mapNotNull { part ->
        val (_, copy, file) = loader.loadForErasing(chapter.allPages.getOrNull(part.page.toInt()) ?: return@mapNotNull null)
        val thumbnail = loader.croppedThumbnail(file, part.area)
        app.runInBackground { hidePageRegion(copy, part.area, thumbnail) }
    }
    if (hashes.isNotEmpty()) showNotice(ReaderNotice.ContentHidden(hashes))
    updateHiddenParts()
    AppSettings.reload()
}

/** Hides an area in all chapters. Returns false if the area is too plain to be recognized. */
suspend fun ReaderModel.hideArea(area: PixelRect, draft: EraseDraft): Boolean {
    val thumbnail = loader.croppedThumbnail(draft.file, area)
    val hash = app.runInBackground { hidePageRegion(draft.copy, area, thumbnail) } ?: return false
    eraseDraft = null
    val isStillVisible = app.runInBackground { canErase(hash, draft.copy, Inpainting.isReady) } == false
    showNotice(if (isStillVisible) ReaderNotice.EraseSkipped(hash) else ReaderNotice.ContentHidden(listOf(hash)))
    updateHiddenParts()
    AppSettings.reload()
    return true
}

/** Shows hidden parts again in all chapters. */
fun ReaderModel.unhide(hashes: List<ImageHash>, offersUndo: Boolean = true) {
    val step = app.core.showErrors { unhidePages(hashes) }
    if (offersUndo) app.offerUndo(step)
    updateHiddenParts()
    AppSettings.reload()
}

/** Shows the hint about rubbing once. */
fun ReaderModel.showEraseHint() {
    if (options.erasesByRubbing && logErrors { app.core.shouldShowEraseHint() } == true) showNotice(ReaderNotice.EraseHint)
}

/** Converts an area on the screen to an area of the view with this position and size. */
fun EraseArea.relativeTo(left: Double, top: Double, width: Double, height: Double): EraseArea {
    fun relativeX(x: Double) = (x - left) / width.coerceAtLeast(1.0)
    fun relativeY(y: Double) = (y - top) / height.coerceAtLeast(1.0)
    return EraseArea(relativeX(this.left), relativeY(this.top), relativeX(right), relativeY(bottom))
}
val EraseArea.center get() = Offset(((left + right) / 2).toFloat(), ((top + bottom) / 2).toFloat())
