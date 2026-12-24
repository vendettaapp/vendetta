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

sealed interface StripRow {
    data class Page(val page: ReaderPage) : StripRow
    data class Turn(val turn: ReaderTurn) : StripRow
}

fun ReaderModel.rows() = listOfNotNull(leadingTurn?.let(StripRow::Turn)) + opened.filter { it.isReady }.flatMap { chapter ->
    chapter.pages.map(StripRow::Page) + listOfNotNull(turnAfter(chapter)?.let(StripRow::Turn))
}

/**
 * Chapters below each other in one long strip.
 * Lays pages out itself, so that pages above the reader can find out their height without anything jumping.
 * Everything is in the strip's own pixels, which are the screen's while nothing is zoomed.
 */
@Stable
class StripState(private val model: ReaderModel, private val scope: CoroutineScope) : ReaderPager {
    var rows by mutableStateOf(emptyList<StripRow>())
        private set
    /** Where each row starts, and at last where everything ends. */
    var tops by mutableStateOf(listOf(0.0))
        private set
    /** What is at the top of the screen. */
    var top by mutableDoubleStateOf(0.0)
        private set
    /** What is at its left. */
    var left by mutableDoubleStateOf(0.0)
        private set
    var zoom by mutableDoubleStateOf(1.0)
        private set
    var frame by mutableStateOf(IntSize.Zero)
        private set
    var column = 0
        private set
    var gap = 0
        private set
    private var turnHeight = 0
    private var isGoingUp = false
    /** How far the current chapter was scrolled by hand. */
    private var way = 0.0
    /** Where to be, for as long as pages on the way there may still change their height. */
    private var goal: Pair<ReaderPage, Double>? = model.current.pages.getOrNull(model.page)?.let { it to model.offset }
    /** Where a tap is scrolling to. */
    private var target: Double? = null
    private var motion: Job? = null

    val scrolling = ScrollableState { delta ->
        goal = null
        val before = top
        top = within(top - delta / zoom)
        if (top != before) isGoingUp = top < before
        val chapter = model.current
        report()
        way = if (chapter === model.current) way + top - before else 0.0
        if (abs(way) >= height) model.readOn()
        ((before - top) * zoom).toFloat()
    }

    private val height get() = frame.height / zoom
    private val limit get() = max(tops.last() - height, 0.0)
    private fun within(top: Double) = top.coerceIn(0.0, limit)


    fun place(rows: List<StripRow>, frame: IntSize, column: Int, gap: Int, turnHeight: Int) {
        // When the screen turns, the middle stays the middle.
        if (frame != this.frame && goal == null) (middle?.first as? StripRow.Page)?.let { goal = it.page to middle!!.second }
        if (frame != this.frame) {
            zoom = 1.0
            left = 0.0
        }
        this.frame = frame
        this.column = column
        this.gap = gap
        this.turnHeight = turnHeight
        place(rows)
    }
    override fun measured(page: ReaderPage) { if (frame != IntSize.Zero) place(rows) }

    /** Works out where every row goes, while what is being looked at stays where it is. */
    private fun place(new: List<StripRow>) {
        val old = rows
        val oldTops = tops
        val index = row(top)
        // Pages of one chapter tend to be alike.
        var guess = USUAL_SHAPE
        rows = new
        tops = new.runningFold(0.0) { y, row ->
            y + when (row) {
                is StripRow.Page -> {
                    guess = row.page.shape ?: guess
                    (guess * column).roundToInt() + gap
                }
                is StripRow.Turn -> turnHeight
            }
        }
        // Hidden before it was reached, so the one that took its place is meant.
        this.goal?.first?.let { page ->
            val pages = model.chapter(page.chapter)?.pages ?: return@let
            if (page !in pages) this.goal = pages.getOrNull(min(page.index, pages.lastIndex))?.let { it to 0.0 }
        }
        val goal = goal
        val seen = old.getOrNull(index)
        if (goal != null && new.any { it == StripRow.Page(goal.first) }) return show(new.indexOf(StripRow.Page(goal.first)), goal.second)
        if (seen == null) return
        val same = index(seen)
        val moved = if (same >= 0) {
            // Reading down, a page that arrives grows out of view. Going up, it grows away from what was just read.
            val grew = (tops[same + 1] - tops[same]) - (oldTops[index + 1] - oldTops[index])
            tops[same] - oldTops[index] + if (isGoingUp) grew else 0.0
        } else {
            // A break that had nothing to say is gone, so what came after it stays put.
            val next = (index + 1 until old.size).firstOrNull { index(old[it]) >= 0 } ?: return
            tops[index(old[next])] - oldTops[next]
        }
        top = within(top + moved)
        target = target?.let { within(it + moved) }
    }

    private fun index(row: StripRow) = when (row) {
        is StripRow.Page -> rows.indexOf(row)
        is StripRow.Turn -> rows.indexOf(row).takeIf { it >= 0 } ?: rows.indexOfFirst { it is StripRow.Turn && row.turn.became(it.turn) }
    }

    /** The row at this height. */
    private fun row(y: Double): Int = tops.binarySearch { if (it <= y) -1 else 1 }.let { -it - 2 }.coerceIn(0, max(rows.size - 1, 0))

    /** `offset` 0 puts the top of the row at the top of the screen, anything else that part of it in the middle. */
    private fun show(index: Int, offset: Double) {
        top = within(if (offset > 0) round(tops[index] + (tops[index + 1] - tops[index]) * offset - height / 2) else tops[index])
    }


    /** Rows on screen, and a screen's height around it. */
    val near by derivedStateOf {
        val margin = frame.height.toDouble()
        if (rows.isEmpty()) IntRange.EMPTY else row(top - margin)..row(top + height + margin)
    }

    data class Sight(val pages: List<ReaderPage>, val seen: List<ReaderPage>, val turns: List<ReaderTurn>, val rows: Int, val isReading: Boolean, val ahead: UInt)
    fun sight(margin: Float): Sight {
        val first = top + 1
        val bottom = top + height - 1
        val shown = if (rows.isEmpty()) IntRange.EMPTY else row(first)..row(bottom)
        val pages = shown.mapNotNull { index -> (rows[index] as? StripRow.Page)?.let { index to it.page } }
        // Only once its picture was there to see, all the way down.
        val seen = pages.filter { (index, page) -> page.isLoaded && bottom >= tops[index + 1] - gap - margin }
        return Sight(pages.map { it.second }, seen.map { it.second }, shown.mapNotNull { (rows[it] as? StripRow.Turn)?.turn }, rows.size, model.isReading, model.options.ahead)
    }

    private val middle: Pair<StripRow, Double>?
        get() {
            if (rows.isEmpty()) return null
            val y = top + height / 2
            val index = row(y)
            return rows[index] to ((y - tops[index]) / max(tops[index + 1] - tops[index], 1.0)).coerceIn(0.0, 1.0)
        }
    private fun report() {
        val (row, offset) = middle ?: return
        when (row) {
            is StripRow.Page -> model.reached(row.page, offset)
            is StripRow.Turn -> model.reached(row.turn)
        }
    }
    fun page(at: Offset) = rows.getOrNull(row(top + at.y / zoom))?.let { (it as? StripRow.Page)?.page }


    fun dragged() {
        goal = null
        target = null
        model.moved()
    }

    override fun go(page: ReaderPage, offset: Double) {
        goal = page to offset
        target = null
        way = 0.0
        scope.launch { scrolling.stopScroll() }
        val index = rows.indexOf(StripRow.Page(page))
        if (index < 0) return
        show(index, offset)
        model.reached(page, offset)
    }

    override fun turn(step: Int) {
        val next = within((target ?: top) + step * height * model.options.tapScroll)
        if (abs(next - top) < 1) return
        if (!model.options.animatesTurns) {
            scrolling.dispatchRawDelta(((top - next) * zoom).toFloat())
            return
        }
        target = next
        motion?.cancel()
        motion = scope.launch {
            scrolling.scroll(MutatePriority.Default) {
                var before = 0f
                // The place to go to may move meanwhile, but not how far it is.
                animate(0f, ((top - next) * zoom).toFloat(), animationSpec = tween(250)) { now, _ -> before += scrollBy(now - before) }
            }
            target = null
        }
    }

    suspend fun automate(density: Float) {
        goal = null
        var last = withFrameNanos { it }
        while (true) {
            val now = withFrameNanos { it }
            val step = model.options.scrollSpeed * density * (now - last) / 1e9
            last = now
            if (scrolling.isScrollInProgress) continue
            if (top < limit - 1) scrolling.dispatchRawDelta(-step.toFloat())
            // More may still be loading.
            else if (model.opened.last().isReady) return model.automate(false)
        }
    }

    fun zoom(centre: Offset, by: Offset, factor: Float) {
        goal = null
        val new = (zoom * factor).coerceIn(1.0, 3.0)
        aim(new, left + centre.x / zoom - (centre.x + by.x) / new, top + centre.y / zoom - (centre.y + by.y) / new)
    }
    fun slide(by: Float) = aim(zoom, left - by / zoom, top)
    private fun aim(zoom: Double, left: Double, top: Double) {
        this.zoom = zoom
        this.left = left.coerceIn(0.0, frame.width - frame.width / zoom)
        this.top = within(top)
    }
    fun toggleZoom(at: Offset) {
        val (oldZoom, oldLeft, oldTop) = Triple(zoom, left, top)
        val new = if (zoom > 1.01) 1.0 else 2.0
        val x = left + at.x / zoom
        val y = top + at.y / zoom
        val newTop = if (new > 1) y - frame.height / new / 2 else y - at.y
        scope.launch {
            animate(0f, 1f, animationSpec = tween(250)) { part, _ ->
                aim(lerp(oldZoom.toFloat(), new.toFloat(), part).toDouble(), oldLeft + (x - frame.width / new / 2 - oldLeft) * part, oldTop + (newTop - oldTop) * part)
            }
        }
    }
}
