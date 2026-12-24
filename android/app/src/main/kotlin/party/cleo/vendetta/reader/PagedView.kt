package party.cleo.vendetta.reader

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitVerticalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.verticalDrag
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.VerticalPager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlin.math.max
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.design.ZoomState

@Stable
class PagedState(val model: ReaderModel, isSideways: Boolean, private val scope: CoroutineScope) : ReaderPager {
    var leaves by mutableStateOf(model.leaves(isSideways))
        private set
    val pager = PagerState(leaves.indexOfFirst { it.has(model.current.pages.getOrNull(model.page)) }.coerceAtLeast(0)) { leaves.size }
    val current get() = leaves.getOrNull(pager.currentPage)
    /** Of the pages that are ready to be seen. */
    val zooms = mutableStateMapOf<Leaf, ZoomState>()
    private var isGoingBack = false

    fun change(new: List<Leaf>) {
        if (new == leaves) return
        val at = locate(left(), new)
        leaves = new
        pager.requestScrollToPage(at)
    }

    /** A page that was hidden is gone, and what came after it takes its place. */
    private fun left(): Leaf? {
        fun isThere(leaf: Leaf) = leaf is Leaf.Pages && leaf.pieces.any { model.chapter(it.page.chapter)?.pages?.contains(it.page) == true }
        val now = current
        // A chapter that was closed is another matter.
        if (now !is Leaf.Pages || isThere(now) || now.pieces.all { model.chapter(it.page.chapter) == null }) return now
        val at = pager.currentPage
        return (leaves.drop(at) + leaves.take(at).reversed()).firstOrNull(::isThere) ?: now
    }

    /** Which leaf shows what is being looked at, now that the leaves are different. */
    private fun locate(leaf: Leaf?, new: List<Leaf>): Int = when (leaf) {
        is Leaf.Turn -> {
            val same = new.indexOfFirst { it is Leaf.Turn && leaf.turn.became(it.turn) }
            val last = if (isGoingBack) model.chapter(leaf.turn.before)?.pages?.lastOrNull() else null
            val end = new.indexOfLast { last != null && it.has(last) }
            val next = model.chapter(leaf.turn.after) ?: model.chapter(leaf.turn.before)
            // When it was left out, reading goes on where it led.
            if (same >= 0) same else if (end >= 0) end else new.indexOfFirst { it.has(next?.pages?.firstOrNull()) }
        }
        is Leaf.Pages -> new.indexOf(leaf).takeIf { it >= 0 } ?: new.indexOfFirst { other -> leaf.pieces.any { other.has(it.page) } }
        null -> 0
    }.coerceAtLeast(0)

    override fun measured(page: ReaderPage) {}

    override fun go(page: ReaderPage, offset: Double) {
        val at = leaves.indexOfFirst { it.has(page) }
        if (at >= 0) scope.launch { pager.scrollToPage(at) }
    }

    override fun turn(step: Int) {
        // A page that doesn't fit is read to its end first.
        if (zooms[current]?.advance(step, model.mode == ReaderMode.RIGHT_TO_LEFT) == true) return
        val at = pager.targetPage + step
        if (at !in leaves.indices) return
        scope.launch { if (model.options.animatesTurns) pager.animateScrollToPage(at, animationSpec = tween(250)) else pager.scrollToPage(at) }
    }

    fun arrived(leaf: Leaf, wasAt: Int) {
        isGoingBack = pager.currentPage < wasAt
        when (leaf) {
            is Leaf.Turn -> {
                model.reached(leaf.turn)
                val next = listOf(1, -1).firstNotNullOfOrNull { leaves.getOrNull(pager.currentPage + it) as? Leaf.Pages }
                next?.let { model.look(listOf(it.pieces.first().page)) }
            }
            is Leaf.Pages -> {
                model.reached(leaf.pieces.first().page, 0.0)
                model.look(leaf.pieces.map { it.page })
            }
        }
    }

    /** The page whose end is there to see. */
    fun seen(margin: Float): ReaderPage? {
        val leaf = current as? Leaf.Pages ?: return null
        val last = leaf.pieces.last().page
        val isWhole = leaves.getOrNull(pager.currentPage + 1)?.has(last) != true
        return last.takeIf { isWhole && it.isLoaded && zooms[leaf]?.isAtBottom(margin) == true }
    }
}

/** One leaf at a time, side by side or one below the other. */
// parity: reader.spreads, reader.close
@Composable
fun PagedPages(model: ReaderModel) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val isSideways = maxWidth > maxHeight
    val frame = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
    val state = remember { PagedState(model, isSideways, scope) }
    val pager = state.pager
    // A finger that pulls the page down closes the reader.
    var pull by remember { mutableFloatStateOf(0f) }

    DisposableEffect(state) {
        model.pager = state
        onDispose { if (model.pager === state) model.pager = null }
    }
    LaunchedEffect(isSideways) { snapshotFlow { model.leaves(isSideways) to pager.isScrollInProgress }.collect { (leaves, isMoving) ->
        if (isMoving) return@collect
        state.change(leaves)
        model.hasPairs = model.alone.isNotEmpty() || leaves.any { it is Leaf.Pages && it.pieces.size > 1 }
    } }
    LaunchedEffect(state) {
        var at = pager.currentPage
        snapshotFlow { state.current }.collect { leaf ->
            if (leaf != null) state.arrived(leaf, at)
            at = pager.currentPage
        }
    }
    LaunchedEffect(state) {
        val margin = with(density) { 8.dp.toPx() }
        snapshotFlow { state.seen(margin) to model.isReading }.collect { (page, _) -> page?.let(model::seen) }
    }
    LaunchedEffect(state) { pager.interactionSource.interactions.collect { if (it is DragInteraction.Start) model.moved() } }
    LaunchedEffect(model.isRunning) {
        while (model.isRunning) {
            delay((model.options.pageSeconds * 1000).toLong())
            val leaf = state.current
            // A page that is still loading gets its time once it is there.
            if (pager.currentPage == state.leaves.lastIndex) model.automate(false)
            else if (leaf !is Leaf.Pages || leaf.pieces.all { it.page.isLoaded }) model.turn(1)
        }
    }

    val isVertical = model.mode == ReaderMode.VERTICAL
    val isMoving = remember { { false } }
    val pageAt = remember { { at: Offset -> state.pageAt(at) } }
    val zoom = remember { { at: Offset -> state.zooms[state.current]?.toggle(at) ?: Unit } }
    val modifier = Modifier.fillMaxSize().readerTaps(model, isMoving, pageAt, zoom)
    val page: @Composable (Int) -> Unit = { index ->
        when (val leaf = state.leaves.getOrNull(index)) {
            is Leaf.Turn -> TurnCard(leaf.turn, model, Modifier.fillMaxSize())
            is Leaf.Pages -> LeafView(leaf, state, frame, isShown = index == pager.settledPage, startsAtEnd = remember(leaf) { index < pager.currentPage })
            null -> {}
        }
    }
    val key = { index: Int -> state.leaves.getOrNull(index)?.name ?: index }
    if (isVertical) VerticalPager(pager, modifier, beyondViewportPageCount = 1, pageSpacing = 16.dp, key = key) { page(it) }
    else HorizontalPager(
        pager,
        modifier.then(if (!model.options.swipeCloses) Modifier else Modifier.pointerInput(state) {
            pullDown({ state.zooms[state.current]?.isAtTop != false }, { pull = it }) { distance, speed ->
                if (distance > 140.dp.toPx() || speed > 1200.dp.toPx()) model.wantsClose = true
                else scope.launch { animate(distance, 0f, animationSpec = tween(250)) { now, _ -> pull = now } }
            }
        }).graphicsLayer { translationY = pull },
        beyondViewportPageCount = 1, pageSpacing = 16.dp, reverseLayout = model.mode == ReaderMode.RIGHT_TO_LEFT, key = key,
    ) { page(it) }
}

private fun PagedState.pageAt(at: Offset): ReaderPage? {
    val leaf = current as? Leaf.Pages ?: return null
    val zoom = zooms[leaf] ?: return null
    // Two pages of a spread are about as wide as each other.
    val isRight = leaf.pieces.size > 1 && at.x > zoom.corner.x + zoom.picture.width * zoom.scale / 2
    return leaf.pieces[if (isRight != (model.mode == ReaderMode.RIGHT_TO_LEFT) && leaf.pieces.size > 1) 1 else 0].page
}

private suspend fun PointerInputScope.pullDown(canPull: () -> Boolean, moved: (Float) -> Unit, ended: (distance: Float, speed: Float) -> Unit) = awaitEachGesture {
    val down = awaitFirstDown(requireUnconsumed = false)
    val tracker = VelocityTracker()
    var distance = 0f
    val start = awaitVerticalTouchSlopOrCancellation(down.id) { change, past ->
        if (past > 0 && canPull()) {
            change.consume()
            distance = past
        }
    } ?: return@awaitEachGesture
    verticalDrag(start.id) {
        tracker.addPointerInputChange(it)
        distance = max(distance + it.positionChange().y, 0f)
        moved(distance)
        it.consume()
    }
    ended(distance, tracker.calculateVelocity().y)
}
