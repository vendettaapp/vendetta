package party.cleo.vendetta.reader

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitVerticalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.verticalDrag
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.AutomaticStep
import party.cleo.vendetta.core.PageZoom
import party.cleo.vendetta.core.ReaderFrame
import party.cleo.vendetta.core.PageTurn
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.EraseArea
import party.cleo.vendetta.core.canPairPages
import party.cleo.vendetta.design.ZoomState
import party.cleo.vendetta.design.isEink

@Stable
class PagedReaderState(val model: ReaderModel, frame: ReaderFrame, private val scope: CoroutineScope) : ReaderViewer {
    override var frame by mutableStateOf(frame)
    // Grouping the pages is too slow to repeat at the start and end of every swipe.
    /** What the spreads will be as soon as nothing moves anymore. */
    val newestSpreads: List<Spread> by derivedStateOf { model.spreads(this.frame) }
    var spreads: List<Spread> by mutableStateOf(newestSpreads)
        private set
    val pagerState = PagerState(spreads.indexOfFirst { it.has(model.current.pages.getOrNull(model.page)) }.coerceAtLeast(0)) { spreads.size }
    val current get() = spreads.getOrNull(pagerState.currentPage)
    /** The zoom of each composed spread. */
    val zooms = mutableStateMapOf<Spread, ZoomState>()
    /** Where the pages of each composed spread are. */
    val places = mutableMapOf<Spread, SpreadPlaces>()
    /** The zoom of the last page, for the setting to keep it. */
    var lastZoom by mutableStateOf(PageZoom(1.0, 0.5))
    private var isGoingBack = false
    /** The page that the user turned to. Turning the device can put another one before it, and turning it back leads here again. */
    private var keptPage: ReaderPage? = null
    /** Goes up with every page turn that isn't a swipe. */
    var turnCount by mutableIntStateOf(0)
        private set

    /** The page to show as soon as it is in `spreads`, such as one that was hidden until now, and the point of it. */
    private var pendingPage: Pair<ReaderPage, Double>? = null

    fun updateSpreads(newSpreads: List<Spread>) {
        if (newSpreads == spreads) return
        val pendingIndex = pendingPage?.let { (page, offset) -> index(page, offset, newSpreads) } ?: -1
        val replacement = (current as? Spread.Pages)?.pages?.first()?.page?.let(model::replacement)
        val replacementIndex = if (replacement == null) -1 else newSpreads.indexOfFirst { it.has(replacement) }
        val index = if (pendingIndex >= 0) pendingIndex else if (replacementIndex >= 0) replacementIndex else spreadIndex(currentOrNext(), newSpreads)
        spreads = newSpreads
        pagerState.requestScrollToPage(index)
    }

    /** If the current page was hidden, the next one is shown. */
    private fun currentOrNext(): Spread? {
        fun isOpen(other: Spread) = other is Spread.Pages && other.pages.any { model.chapter(it.page.chapter)?.pages?.contains(it.page) == true }
        val spread = current
        // If the chapter was closed, its pages aren't just hidden.
        if (spread !is Spread.Pages || isOpen(spread) || spread.pages.all { model.chapter(it.page.chapter) == null }) return spread
        val index = pagerState.currentPage
        return (spreads.drop(index) + spreads.take(index).reversed()).firstOrNull(::isOpen) ?: spread
    }

    /** The index of the same page or transition in the new spreads. */
    private fun spreadIndex(spread: Spread?, newSpreads: List<Spread>): Int = when (spread) {
        is Spread.Transition -> {
            val sameIndex = spread.transition.indexIn(newSpreads) { (it as? Spread.Transition)?.transition }
            val lastPage = if (isGoingBack) model.chapter(spread.transition.before)?.pages?.lastOrNull() else null
            val lastPageIndex = newSpreads.indexOfLast { lastPage != null && it.has(lastPage) }
            val nextChapter = model.chapter(spread.transition.after) ?: model.chapter(spread.transition.before)
            // If the transition was removed, the page behind it is shown.
            if (sameIndex >= 0) sameIndex else if (lastPageIndex >= 0) lastPageIndex else newSpreads.indexOfFirst { it.has(nextChapter?.pages?.firstOrNull()) }
        }
        is Spread.Pages -> newSpreads.indexOf(spread).takeIf { it >= 0 } ?: newSpreads.indexOfFirst { spread.has(keptPage) && it.has(keptPage) }.takeIf { it >= 0 } ?: newSpreads.indexOfFirst { other -> spread.pages.any { other.has(it.page) } }
        null -> 0
    }.coerceAtLeast(0)

    /** The spread that the finger touched. The scroll may have turned to another one since. */
    private var touchedSpread: Spread? = null
    fun onRubStart() { touchedSpread = spreads.getOrNull(pagerState.settledPage) }
    val dragOffset get() = -(zooms[touchedSpread]?.imageOffset?.y ?: 0f).toDouble()
    fun onErase(area: EraseArea) {
        val spread = touchedSpread as? Spread.Pages ?: return
        val zoom = zooms[spread] ?: return
        // Reverts the page turn that the finger started, once it has ended.
        scope.launch {
            // Between the drag and the fling the scroll stops for a frame.
            do {
                snapshotFlow { pagerState.isScrollInProgress }.first { !it }
                delay(80)
            } while (pagerState.isScrollInProgress)
            spreads.indexOf(spread).takeIf { it >= 0 }?.let { pagerState.scrollToPage(it) }
        }
        val pages = if (model.mode == ReaderMode.RIGHT_TO_LEFT) spread.pages.reversed() else spread.pages
        val places = places[spread] ?: return
        val index = places.pageIndex(area.center.x, zoom)
        val left = places.corner.x + zoom.imageOffset.x + places.lefts[index] * zoom.scale
        val rubbedArea = area.relativeTo(left.toDouble(), places.corner.y.toDouble(), (places.widths[index] * zoom.scale).toDouble(), (zoom.imageSize.height * zoom.scale).toDouble())
        model.pageRubbed(pages[index].page, pages[index].region, rubbedArea)
    }
    fun pageAt(point: Offset): ReaderPage? {
        val spread = current as? Spread.Pages ?: return null
        val index = places[spread]?.pageIndex(point.x, zooms[spread] ?: return null) ?: return null
        return (if (model.mode == ReaderMode.RIGHT_TO_LEFT) spread.pages.reversed() else spread.pages)[index].page
    }
    /** The index of the page at this distance from the left of the window, counted from the left. */
    private fun SpreadPlaces.pageIndex(x: Float, zoom: ZoomState): Int = lefts.indexOfLast { corner.x + zoom.imageOffset.x + it * zoom.scale <= x }.coerceAtLeast(0)
    /** A point of the window in the frame of the current spread. */
    fun inFrame(point: Offset) = point - (places[current]?.corner ?: Offset.Zero)

    override fun pageSizeChanged(page: ReaderPage) {}
    override fun adjacentPages(page: ReaderPage): AdjacentPages {
        // A split page would be in the list twice.
        val pages = spreads.firstNotNullOfOrNull { spread -> (spread as? Spread.Pages)?.takeIf { it.has(page) } }?.pages?.map { it.page }?.distinct() ?: listOf(page)
        return AdjacentPages(if (model.mode == ReaderMode.RIGHT_TO_LEFT) pages.reversed() else pages, isStacked = false)
    }
    override val isZoomed get() = zooms[current]?.isZoomed == true

    override fun goTo(page: ReaderPage, offset: Double) {
        pendingPage = page to offset
        if (newestSpreads != spreads) return updateSpreads(newestSpreads)
        val index = index(page, offset, spreads)
        if (index >= 0) scope.launch { pagerState.scrollToPage(index) }
    }
    /** The second half of a split page is a spread of its own. */
    private fun index(page: ReaderPage, offset: Double, spreads: List<Spread>) = if (offset < 0.5) spreads.indexOfFirst { it.has(page) } else spreads.indexOfLast { it.has(page) }

    override fun turn(step: Int) {
        turnCount += 1
        // A page larger than the screen scrolls to its end first.
        if (zooms[current]?.scrollStep(step, model.mode == ReaderMode.RIGHT_TO_LEFT, model.options.animatesTurns) == true) return
        val index = pagerState.targetPage + step
        if (index !in spreads.indices) return
        scope.launch { if (model.options.animatesTurns) pagerState.animateScrollToPage(index, animationSpec = tween(250)) else pagerState.scrollToPage(index) }
    }

    fun spreadSettled(spread: Spread, previousIndex: Int) {
        isGoingBack = pagerState.currentPage < previousIndex
        pendingPage = null
        when (spread) {
            is Spread.Transition -> {
                model.transitionReached(spread.transition)
                val nearbySpread = listOf(1, -1).firstNotNullOfOrNull { spreads.getOrNull(pagerState.currentPage + it) as? Spread.Pages }
                nearbySpread?.let { model.loadAround(listOf(it.pages.first().page)) }
            }
            is Spread.Pages -> {
                if (!spread.has(keptPage)) keptPage = spread.pages.first().page
                model.pageReached(spread.pages.first().page, 0.0, lastPage = spread.pages.last().page)
                model.loadAround(spread.pages.map { it.page })
            }
        }
    }

    /** The last page of the spread, if its end is visible. */
    fun pageWithVisibleEnd(margin: Float): ReaderPage? {
        val spread = current as? Spread.Pages ?: return null
        val lastPage = spread.pages.last().page
        val isLastPart = spreads.getOrNull(pagerState.currentPage + 1)?.has(lastPage) != true
        return lastPage.takeIf { isLastPart && it.isSettled && zooms[spread]?.isAtEnd(margin, model.mode == ReaderMode.RIGHT_TO_LEFT) == true }
    }
}

/** Shows one spread at a time, side by side or below each other. */
// parity: reader.spreads, reader.close
@Composable
fun PagedReader(model: ReaderModel) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val window = rememberReaderWindow(Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat()), model.options.showsBehindCamera)
    val state = remember { PagedReaderState(model, window.frame, scope) }
    val pagerState = state.pagerState
    // The distance of a swipe down, which closes the reader.
    var pullDistance by remember { mutableFloatStateOf(0f) }

    DisposableEffect(state) {
        model.viewer = state
        onDispose { if (model.viewer === state) model.viewer = null }
    }
    LaunchedEffect(window.frame) { state.frame = window.frame }
    LaunchedEffect(state) { snapshotFlow { state.newestSpreads to pagerState.isScrollInProgress }.collect { (spreads, isMoving) ->
        if (isMoving) return@collect
        state.updateSpreads(spreads)
        model.hasPairs = canPairPages(model.options, model.mode, state.frame)
    } }
    LaunchedEffect(state) {
        var previousIndex = pagerState.currentPage
        snapshotFlow { state.current }.collect { spread ->
            if (spread != null) state.spreadSettled(spread, previousIndex)
            previousIndex = pagerState.currentPage
        }
    }
    LaunchedEffect(state) {
        val margin = with(density) { 8.dp.toPx() }
        snapshotFlow { state.pageWithVisibleEnd(margin) to model.isReading }.collect { (page, _) -> page?.let(model::pageEndSeen) }
    }
    LaunchedEffect(state) { pagerState.interactionSource.interactions.collect { if (it is DragInteraction.Start) model.userMovedPages() } }
    LaunchedEffect(model.isRunning) {
        // Starts again after every page turn and when a page has loaded, so each page gets its full time.
        if (model.isRunning) snapshotFlow {
            val isLoaded = (state.current as? Spread.Pages)?.pages?.all { it.page.isSettled } != false
            (state.turnCount to state.zooms[state.current]?.stop) to model.options.nextAutomaticStep(isLoaded, pagerState.currentPage == state.spreads.lastIndex, model.openChapters.last().isLoading) to state.current
        }.collectLatest { (turnAndStep, _) ->
            when (val step = turnAndStep.second) {
                is AutomaticStep.TurnAfter -> {
                    delay((step.seconds * 1000).toLong())
                    model.turn(1)
                }
                AutomaticStep.WaitForPage -> {}
                AutomaticStep.Stop -> model.switchAutomatic(false)
            }
        }
    }

    val isVertical = model.mode == ReaderMode.VERTICAL
    val isMoving = remember { { false } }
    val pageAt = remember { state::pageAt }
    val zoom = remember { { point: Offset -> state.zooms[state.current]?.toggle(state.inFrame(point)) ?: Unit } }
    val zoomBy = remember { { point: Offset, factor: Float -> state.zooms[state.current]?.zoom(state.inFrame(point), Offset.Zero, factor) ?: Unit } }
    val onRubStart = remember<() -> Unit> { state::onRubStart }
    val dragOffset = remember { { state.dragOffset } }
    val onErase = remember { state::onErase }
    val modifier = Modifier.fillMaxSize().rubbing(model, onRubStart, dragOffset, onErase).readerTaps(model, isMoving, pageAt, zoom, zoomBy)
    val pageTurn = model.options.pageTurn
    // Pages that follow a finger only flicker on e-readers, so a swipe turns them when it is over.
    val isFollowing = !isEink
    val swipes = if (isFollowing) Modifier else Modifier.swiped(isVertical) { model.turn(if (it == (model.mode == ReaderMode.RIGHT_TO_LEFT)) 1 else -1) }
    val page: @Composable (Int) -> Unit = { index ->
        Box(Modifier.pageTurnEffect(pageTurn, pagerState, index, model.mode)) {
            when (val spread = state.spreads.getOrNull(index)) {
                is Spread.Transition -> TransitionCard(spread.transition, model, Modifier.fillMaxSize())
                is Spread.Pages -> SpreadView(spread, state, window, isShown = index == pagerState.settledPage, startsAtEnd = remember(spread) { index < pagerState.currentPage })
                null -> {}
            }
        }
    }
    val key = { index: Int -> state.spreads.getOrNull(index)?.name ?: index }
    if (isVertical) VerticalPager(pagerState, modifier.then(swipes), userScrollEnabled = isFollowing, beyondViewportPageCount = 1, pageSpacing = Gap, key = key) { page(it) }
    else HorizontalPager(
        pagerState,
        modifier.then(swipes).then(if (!model.options.swipeCloses) Modifier else Modifier.pointerInput(state) {
            detectPullDown({ state.zooms[state.current]?.isAtTop != false }, { pullDistance = it }) { distance, velocity ->
                if (distance > 140.dp.toPx() || velocity > 1200.dp.toPx()) model.wantsClose = true
                else scope.launch { animate(distance, 0f, animationSpec = tween(250)) { value, _ -> pullDistance = value } }
            }
        }).graphicsLayer { translationY = pullDistance }, userScrollEnabled = isFollowing,
        beyondViewportPageCount = 1, pageSpacing = Gap, reverseLayout = model.mode == ReaderMode.RIGHT_TO_LEFT, key = key,
    ) { page(it) }
}

private val Gap = 16.dp

/** Tells once whether a finger moved on towards the end of the screen. */
private fun Modifier.swiped(isVertical: Boolean, onSwipe: (isTowardsEnd: Boolean) -> Unit) = pointerInput(isVertical) {
    var distance = 0f
    val end = { if (abs(distance) > 40.dp.toPx()) onSwipe(distance > 0) }
    if (isVertical) detectVerticalDragGestures({ distance = 0f }, end) { change, amount -> change.consume(); distance += amount }
    else detectHorizontalDragGestures({ distance = 0f }, end) { change, amount -> change.consume(); distance += amount }
}

/** Applies the page turn effect. The spreads are side by side in the scroll view, so an effect other than sliding has to keep them in place. */
// parity: reader.page-turns
private fun Modifier.pageTurnEffect(style: PageTurn, pagerState: PagerState, index: Int, mode: ReaderMode): Modifier {
    if (style == PageTurn.SLIDE) return this
    // 0 for the current spread, 1 when it is turned away, and negative before it appears.
    fun progress() = pagerState.currentPage + pagerState.currentPageOffsetFraction - index
    fun staysInPlace(progress: Float) = abs(progress) < 1 && (style == PageTurn.FADE || progress > 0)
    val isVertical = mode == ReaderMode.VERTICAL
    val isMirrored = mode == ReaderMode.RIGHT_TO_LEFT
    return graphicsLayer {
        val progress = progress()
        val offset = if (staysInPlace(progress)) progress * ((if (isVertical) size.height else size.width) + Gap.toPx()) else 0f
        if (isVertical) translationY = offset else translationX = if (isMirrored) -offset else offset
        if (style == PageTurn.FADE) alpha = (1 - abs(progress)).coerceIn(0f, 1f)
    }.drawWithContent {
        val progress = progress()
        if (style != PageTurn.COVER || !staysInPlace(progress)) return@drawWithContent drawContent()
        // Pages have transparent margins, so the lower page is cut off where the upper one begins.
        val length = if (isVertical) size.height else size.width
        val visibleLength = ((1 - progress) * (length + Gap.toPx()) - Gap.toPx()).coerceAtLeast(0f)
        if (isVertical) clipRect(bottom = visibleLength) { this@drawWithContent.drawContent() }
        else clipRect(left = if (isMirrored) length - visibleLength else 0f, right = if (isMirrored) length else visibleLength) { this@drawWithContent.drawContent() }
    }
}

private suspend fun PointerInputScope.detectPullDown(canPull: () -> Boolean, onMove: (Float) -> Unit, onEnd: (distance: Float, velocity: Float) -> Unit) = awaitEachGesture {
    val down = awaitFirstDown(requireUnconsumed = false)
    val tracker = VelocityTracker()
    var distance = 0f
    val start = awaitVerticalTouchSlopOrCancellation(down.id) { change, overSlop ->
        if (overSlop > 0 && canPull()) {
            change.consume()
            distance = overSlop
        }
    } ?: return@awaitEachGesture
    verticalDrag(start.id) {
        tracker.addPointerInputChange(it)
        distance = max(distance + it.positionChange().y, 0f)
        onMove(distance)
        it.consume()
    }
    onEnd(distance, tracker.calculateVelocity().y)
}
