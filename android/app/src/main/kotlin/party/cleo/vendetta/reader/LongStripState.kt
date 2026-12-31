package party.cleo.vendetta.reader

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.stopScroll
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.scrollBy
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.util.lerp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.ChapterTransition
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.EraseArea
import party.cleo.vendetta.core.LongStripTransition
import party.cleo.vendetta.core.LongStripItem
import party.cleo.vendetta.core.ReaderPart
import party.cleo.vendetta.core.ReaderTransition
import party.cleo.vendetta.core.doubleTapZoom
import party.cleo.vendetta.core.visibleMiddleOffset
import party.cleo.vendetta.core.minLongStripPinchScale
import party.cleo.vendetta.core.snapToTransition
import party.cleo.vendetta.core.ReaderFrame
import party.cleo.vendetta.core.longStripScrollDistance
import party.cleo.vendetta.settings.AppSettings

sealed interface LongStripRow {
    data class Page(val page: ReaderPage) : LongStripRow
    data class Transition(val transition: ReaderTransition) : LongStripRow
}

fun ReaderModel.rows() = parts.flatMap { part ->
    when (part) {
        is ReaderPart.Pages -> openChapters[part.chapter.toInt()].pages.map(LongStripRow::Page)
        is ReaderPart.Transition -> listOf(LongStripRow.Transition(part.transition))
    }
}

/**
 * Chapters below each other in one long strip.
 * Lays pages out itself, so that pages above the reader can find out their height without anything jumping.
 * Everything is in the strip's own pixels, which are the screen's while nothing is zoomed.
 */
@Stable
class LongStripState(private val model: ReaderModel, private val scope: CoroutineScope) : ReaderViewer {
    var rows by mutableStateOf(emptyList<LongStripRow>())
        private set
    /** The top of each row, and the end of the last one. */
    var tops by mutableStateOf(listOf(0.0))
        private set
    /** The position at the top of the screen. */
    var top by mutableDoubleStateOf(0.0)
        private set
    /** The position at the left of the screen. */
    var left by mutableDoubleStateOf(0.0)
        private set
    var zoom by mutableDoubleStateOf(1.0)
        private set
    var viewport by mutableStateOf(IntSize.Zero)
        private set
    /** The regions of the pages that are split or rotated. */
    private var regions by mutableStateOf(emptyMap<ReaderPage, PageRegion>())
    fun region(page: ReaderPage) = regions[page] ?: PageRegion.WHOLE
    var pageWidth = 0
        private set
    var gap = 0
        private set
    private var transitionHeight = { _: ChapterTransition -> 0 }
    private var isScrollingUp = false
    /** The position to keep until the user scrolls, as pages above it may still change their height. */
    private var pendingPosition: Pair<ReaderPage, Double>? = model.current.pages.getOrNull(model.page)?.let { it to model.offset }
    /** The end of a scroll that a tap started. */
    private var scrollTarget: Double? = null
    private var scrollAnimation: Job? = null

    val scrolling = ScrollableState { delta ->
        pendingPosition = null
        val before = top
        top = limitTop(top - delta / zoom)
        if (top != before) isScrollingUp = top < before
        reportPosition()
        ((before - top) * zoom).toFloat()
    }

    private val height get() = viewport.height / zoom
    private val maxTop get() = max(tops.last() - height, 0.0)
    private fun limitTop(top: Double) = top.coerceIn(0.0, maxTop)


    fun layOut(rows: List<LongStripRow>, viewport: IntSize, pageWidth: Int, gap: Int, transitionHeight: (ChapterTransition) -> Int) {
        // The same point stays in the middle when the screen rotates or the margins change.
        if ((viewport != this.viewport || pageWidth != this.pageWidth) && pendingPosition == null) pendingPosition = pageInMiddle()
        if (viewport != this.viewport || isPinched) {
            zoom = 1.0
            left = 0.0
            isPinched = false
        }
        this.viewport = viewport
        this.pageWidth = pageWidth
        this.gap = gap
        this.transitionHeight = transitionHeight
        layOut(rows)
    }
    override fun adjacentPages(page: ReaderPage): AdjacentPages {
        val pages = model.chapter(page.chapter)?.pages.orEmpty()
        val index = pages.indexOf(page)
        return AdjacentPages(if (index < 0) listOf(page) else pages.subList(max(index - 1, 0), min(index + 2, pages.size)), isStacked = true)
    }
    override fun pageSizeChanged(page: ReaderPage) { if (viewport != IntSize.Zero) layOut(rows) }

    /** Computes the position of all rows and keeps the visible part in place. */
    private fun layOut(newRows: List<LongStripRow>) {
        val oldRows = rows
        val oldTops = tops
        val index = rowAt(top)
        // Pages of a chapter often have the same size.
        var estimate = DEFAULT_HEIGHT_RATIO
        rows = newRows
        regions = model.regionsInLongStrip()
        tops = newRows.runningFold(0.0) { y, row ->
            y + when (row) {
                is LongStripRow.Page -> {
                    estimate = if (row.page.heightRatio == null) estimate else row.page.heightRatio(region(row.page))
                    (estimate * pageWidth).roundToInt() + gap
                }
                is LongStripRow.Transition -> transitionHeight(row.transition.shows)
            }
        }
        // The page to scroll to may be hidden by now, so the one that follows takes its place.
        this.pendingPosition?.first?.let { page ->
            val pages = model.chapter(page.chapter)?.pages ?: return@let
            if (page !in pages) this.pendingPosition = pages.getOrNull(min(page.index, pages.lastIndex))?.let { it to 0.0 }
        }
        val pendingPosition = pendingPosition
        val topRow = oldRows.getOrNull(index)
        if (pendingPosition != null && newRows.any { it == LongStripRow.Page(pendingPosition.first) }) return scrollToRow(newRows.indexOf(LongStripRow.Page(pendingPosition.first)), pendingPosition.second)
        if (topRow == null) return
        val newIndex = index(topRow)
        val offset = if (newIndex >= 0) {
            // When scrolling down, a new page grows downwards. When scrolling up, it grows upwards.
            val growth = (tops[newIndex + 1] - tops[newIndex]) - (oldTops[index + 1] - oldTops[index])
            tops[newIndex] - oldTops[index] + if (isScrollingUp) growth else 0.0
        } else {
            // The transition was removed, so the row after it stays in place.
            val next = (index + 1 until oldRows.size).firstOrNull { index(oldRows[it]) >= 0 } ?: return
            tops[index(oldRows[next])] - oldTops[next]
        }
        top = limitTop(top + offset)
        scrollTarget = scrollTarget?.let { limitTop(it + offset) }
    }

    private fun index(row: LongStripRow) = when (row) {
        is LongStripRow.Page -> rows.indexOf(row)
        is LongStripRow.Transition -> rows.indexOf(row).takeIf { it >= 0 } ?: row.transition.indexIn(rows) { (it as? LongStripRow.Transition)?.transition }
    }

    /** The row at the position [y]. */
    private fun rowAt(y: Double): Int = tops.binarySearch { if (it <= y) -1 else 1 }.let { -it - 2 }.coerceIn(0, max(rows.size - 1, 0))

    /** With `offset` 0 the top of the row is at the top of the screen. Otherwise that part of the row is in the middle. */
    private fun scrollToRow(index: Int, offset: Double) {
        top = limitTop(if (offset > 0) round(tops[index] + (tops[index + 1] - tops[index]) * offset - height / 2) else tops[index])
    }


    /** The visible rows, and those up to one screen height away. */
    val rowsNearScreen by derivedStateOf {
        val margin = viewport.height.toDouble()
        if (rows.isEmpty()) IntRange.EMPTY else rowAt(top - margin)..rowAt(top + height + margin)
    }

    /** What the model needs to know about the visible rows. The last three are only part of it so that the model is told when they change. */
    data class VisibleRows(val pages: List<ReaderPage>, val pagesWithVisibleEnd: List<ReaderPage>, val transitions: List<ReaderTransition>, val rowCount: Int, val isReading: Boolean, val preloadPageCount: UInt)
    fun visibleRows(margin: Float): VisibleRows {
        val first = top + 1
        val bottom = top + height - 1
        val visible = if (rows.isEmpty()) IntRange.EMPTY else rowAt(first)..rowAt(bottom)
        val pages = visible.mapNotNull { index -> (rows[index] as? LongStripRow.Page)?.let { index to it.page } }
        // A page counts as seen once it is loaded or missing, and its end was visible.
        val pagesWithVisibleEnd = pages.filter { (index, page) -> page.isSettled && bottom >= tops[index + 1] - gap - margin }
        return VisibleRows(pages.map { it.second }, pagesWithVisibleEnd.map { it.second }, visible.mapNotNull { (rows[it] as? LongStripRow.Transition)?.transition }, rows.size, model.isReading, model.options.preloadPageCount)
    }

    /** The width of a zoomed row on the screen. 0 if it isn't zoomed or not visible. */
    fun widthOnScreen(row: LongStripRow): Float {
        val index = if (isZoomed) rows.indexOf(row) else -1
        return if (index < 0 || tops[index + 1] < top || tops[index] > top + height) 0f else (pageWidth * zoom).toFloat()
    }

    /** The distance from the middle of a row to the middle of its visible part. */
    fun visibleMiddleOffset(row: LongStripRow, room: Float): Int {
        val index = rows.indexOf(row)
        return if (index < 0) 0 else visibleMiddleOffset(tops[index] - top, tops[index + 1] - gap - top, height, room.toDouble()).roundToInt()
    }

    private val rowInMiddle: Pair<LongStripRow, Double>?
        get() {
            if (rows.isEmpty()) return null
            val y = top + height / 2
            val index = rowAt(y)
            return rows[index] to ((y - tops[index]) / max(tops[index + 1] - tops[index], 1.0)).coerceIn(0.0, 1.0)
        }
    private fun reportPosition() {
        val (row, offset) = rowInMiddle ?: return
        when (row) {
            is LongStripRow.Page -> model.pageReached(row.page, offset)
            is LongStripRow.Transition -> model.transitionReached(row.transition)
        }
    }
    fun onErase(area: EraseArea) {
        scrollAnimation?.cancel()
        scope.launch { scrolling.stopScroll(MutatePriority.PreventUserInput) }
        val index = rowAt((area.top + area.bottom) / 2 / zoom)
        val page = (rows.getOrNull(index) as? LongStripRow.Page)?.page ?: return
        val pageLeft = ((viewport.width - pageWidth) / 2 - left) * zoom
        model.pageRubbed(page, region(page), area.relativeTo(pageLeft, tops[index] * zoom, pageWidth * zoom, (tops[index + 1] - tops[index] - gap) * zoom))
    }
    fun page(point: Offset) = rows.getOrNull(rowAt(top + point.y / zoom))?.let { (it as? LongStripRow.Page)?.page }


    fun userStartedDrag() {
        pendingPosition = null
        scrollTarget = null
        scrollAnimation?.cancel()
        model.userMovedPages()
    }

    override fun goTo(page: ReaderPage, offset: Double) {
        pendingPosition = page to offset
        scrollTarget = null
        scrollAnimation?.cancel()
        scope.launch { scrolling.stopScroll() }
        val index = rows.indexOf(LongStripRow.Page(page))
        if (index < 0) return
        scrollToRow(index, offset)
        model.pageReached(page, offset)
    }

    override fun turn(step: Int) {
        val start = scrollTarget ?: top
        val newTop = limitTop(start + step * scrollDistance(start, step > 0))
        if (abs(newTop - top) < 1) return
        if (!model.options.animatesTurns) {
            scrolling.dispatchRawDelta(((top - newTop) * zoom).toFloat())
            return
        }
        scrollTarget = newTop
        scrollAnimation?.cancel()
        scrollAnimation = scope.launch {
            // Uses dispatchRawDelta, because a tap during a normal scroll only stops the scroll. This way a quick second tap continues.
            scrolling.stopScroll()
            var scrolled = 0f
            // The target may move meanwhile, but the distance stays the same.
            animate(0f, ((top - newTop) * zoom).toFloat(), animationSpec = tween(250)) { distance, _ -> scrolled += scrolling.dispatchRawDelta(distance - scrolled) }
            scrollTarget = null
        }
    }

    // parity: reader.stop-at-breaks
    /** The distance that a fling should scroll to stop at a transition, in pixels of the screen. Null if it needs no change. */
    fun snapDistance(distance: Float): Float? {
        if (distance >= 0 || !model.options.stopsAtTransitions) return null
        val end = limitTop(top - distance / zoom)
        val transitions = rows.indices.filter { rows[it] is LongStripRow.Transition }.map { LongStripTransition(tops[it], tops[it + 1]) }
        val stop = snapToTransition(transitions, top, end, height)
        return if (stop == end) null else ((top - stop) * zoom).toFloat()
    }

    // parity: reader.stop-at-panels
    /** The distance that a tap scrolls from [from]. */
    private fun scrollDistance(from: Double, isForward: Boolean): Double {
        val items = if (rows.isEmpty()) emptyList() else (rowAt(from - height * 2)..rowAt(from + height * 3)).map { index ->
            val rowTop = tops[index] - from
            val rowBottom = tops[index + 1] - from
            when (val row = rows[index]) {
                is LongStripRow.Page -> LongStripItem(rowTop, rowBottom - gap, if (region(row.page) == PageRegion.WHOLE) row.page.gaps else emptyList())
                is LongStripRow.Transition -> LongStripItem(rowTop, rowBottom, emptyList())
            }
        }
        return longStripScrollDistance(items, height, isForward, model.options.longStripTap)
    }

    suspend fun scrollAutomatically(density: Float) {
        pendingPosition = null
        var lastFrame = withFrameNanos { it }
        while (true) {
            val now = withFrameNanos { it }
            val step = model.options.automaticScrollSpeed * density * (now - lastFrame) / 1e9
            lastFrame = now
            if (scrolling.isScrollInProgress || scrollTarget != null) continue
            if (top >= maxTop - 1) {
                // The next chapter may still be loading.
                if (!model.openChapters.last().isLoading) return model.switchAutomatic(false)
            } else if ((rowInMiddle?.first as? LongStripRow.Page)?.page?.isSettled != false) scrolling.dispatchRawDelta(-step.toFloat())
            // Waits for pages that are still loading.
        }
    }

    override val isZoomed get() = zoom > 1.01
    override val frame get() = ReaderFrame(viewport.width.toDouble(), viewport.height.toDouble(), 1.0, null)
    fun zoomBy(centroid: Offset, pan: Offset, factor: Float) {
        pendingPosition = null
        val newZoom = (zoom * factor).coerceIn(minZoom, 3.0)
        setViewport(newZoom, left + centroid.x / zoom - (centroid.x + pan.x) / newZoom, top + centroid.y / zoom - (centroid.y + pan.y) / newZoom)
    }
    /** The smallest zoom that a pinch can reach. */
    private var minZoom = 1.0
    /** Whether a pinch changed the margins. The zoom is reset with the next layout. */
    private var isPinched = false
    // parity: reader.pinch-width
    /** A pinch that starts zoomed in stops at the normal width. */
    fun beginPinch() {
        // parity: reader.disable-zoom-out
        val options = model.options
        minZoom = if (!isZoomed && !options.disablesZoomOut) minLongStripPinchScale(options.sidePadding, options.sidePaddingUsage, viewport.width > viewport.height) else 1.0
    }
    fun endPinch() {
        val scale = zoom
        val notice = if (scale != 1.0) model.logErrors { model.app.core.pinchLongStrip(model.scope, scale, viewport.width > viewport.height) } else null
        if (notice != null) {
            model.showNotice(notice)
            pendingPosition = pageInMiddle()
            isPinched = true
            AppSettings.reload()
        } else if (scale < 1) animateZoomOut()
        minZoom = 1.0
    }
    /** The page in the middle of the screen. For a transition it is the end of the page before it. */
    private fun pageInMiddle(): Pair<ReaderPage, Double>? {
        val (row, offset) = rowInMiddle ?: return null
        if (row is LongStripRow.Page) return row.page to offset
        return (rows.getOrNull(rows.indexOf(row) - 1) as? LongStripRow.Page)?.let { it.page to 1.0 }
    }
    private fun animateZoomOut() {
        val from = zoom
        val middle = top + height / 2
        scope.launch {
            animate(from.toFloat(), 1f, animationSpec = tween(200)) { newZoom, _ -> setViewport(newZoom.toDouble(), 0.0, middle - viewport.height / newZoom / 2.0) }
        }
    }
    fun scrollSideways(distance: Float) = setViewport(zoom, left - distance / zoom, top)
    private fun setViewport(zoom: Double, left: Double, top: Double) {
        this.zoom = zoom
        // Pages narrower than the screen stay in the middle, as with other margins. Wider ones can be moved up to their
        // sides, but not into the margins.
        val hiddenWidth = viewport.width - viewport.width / zoom
        val side = min((viewport.width - pageWidth) / 2.0, hiddenWidth / 2)
        this.left = left.coerceIn(side, max(hiddenWidth - side, side))
        this.top = limitTop(top)
    }
    fun toggleZoom(point: Offset) {
        val (oldZoom, oldLeft, oldTop) = Triple(zoom, left, top)
        val newZoom = if (isZoomed) 1.0 else doubleTapZoom(pageWidth.toDouble(), viewport.width.toDouble(), viewport.height.toDouble(), true)
        val x = left + point.x / zoom
        val y = top + point.y / zoom
        val newTop = if (newZoom > 1) y - viewport.height / newZoom / 2 else y - point.y
        scope.launch {
            animate(0f, 1f, animationSpec = tween(250)) { progress, _ ->
                setViewport(lerp(oldZoom.toFloat(), newZoom.toFloat(), progress).toDouble(), oldLeft + (x - viewport.width / newZoom / 2 - oldLeft) * progress, oldTop + (newTop - oldTop) * progress)
            }
        }
    }
}
