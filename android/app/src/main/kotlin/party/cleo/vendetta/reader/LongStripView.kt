package party.cleo.vendetta.reader

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.calculateTargetValue
import androidx.compose.animation.core.spring
import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.gestures.FlingBehavior
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.foundation.gestures.ScrollableDefaults
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ScrollAxisRange
import androidx.compose.ui.semantics.scrollBy
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.verticalScrollAxisRange
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.roundToInt
import party.cleo.vendetta.core.ChapterTransition
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.core.ScreenRect
import party.cleo.vendetta.core.longStripMargin
import party.cleo.vendetta.core.longStripWidth
import party.cleo.vendetta.design.PinchDetector
import party.cleo.vendetta.design.isVertical

/** The width of the pages of a long strip in a window of this size. */
private fun pageWidth(options: ReaderOptions, window: IntSize, density: Float): Int {
    val margin = longStripMargin(options.sidePadding, options.sidePaddingUsage, window.width > window.height)
    return (longStripWidth(window.width.toDouble(), window.height.toDouble(), density.toDouble()) * (1 - 2 * margin)).roundToInt()
}

/** A long strip that keeps clear of the camera, on the side where it would cover the pages. */
@Composable
fun LongStripReader(model: ReaderModel) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val options = model.options
    val size = IntSize(constraints.maxWidth, constraints.maxHeight)
    val window = rememberReaderWindow(size.toSize(), options.showsBehindCamera)
    val insets = remember(window, options.sidePadding, options.sidePaddingUsage) {
        val side = (size.width - pageWidth(options, size, density.density)) / 2.0
        window.insets(ScreenRect(side, 0.0, size.width - side, size.height.toDouble()))
    }
    val padding = with(density) { insets.run { listOf(left, top, right, bottom) }.map { it.toFloat().toDp() } }
    Box(Modifier.fillMaxSize().padding(padding[0], padding[1], padding[2], padding[3])) { LongStrip(model) }
}

// parity: reader.zoom, reader.auto
@Composable
private fun LongStrip(model: ReaderModel) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val state = remember { LongStripState(model, scope) }
    val interactions = remember { MutableInteractionSource() }
    val options = model.options
    val viewport = IntSize(constraints.maxWidth, constraints.maxHeight)
    val pageWidth = remember(options.sidePadding, options.sidePaddingUsage, viewport) { pageWidth(options, viewport, density.density) }
    val gap = if (model.mode == ReaderMode.LONG_STRIP_WITH_GAPS) with(density) { options.longStripGap.dp.roundToPx() } else 0
    val transitionHeight = { transition: ChapterTransition ->
        with(density) {
            when (transition) {
                ChapterTransition.CARD -> 420.dp.roundToPx()
                ChapterTransition.LINE -> 56.dp.roundToPx()
            }
        }
    }
    val rows by remember(model) { derivedStateOf { model.rows() } }
    remember(rows, viewport, pageWidth, gap, options.longStripWidePages) { state.layOut(rows, viewport, pageWidth, gap, transitionHeight) }

    DisposableEffect(state) {
        model.viewer = state
        onDispose { if (model.viewer === state) model.viewer = null }
    }
    LaunchedEffect(state) {
        val endMargin = with(density) { 8.dp.toPx() }
        snapshotFlow { state.visibleRows(endMargin) }.collect { visible ->
            visible.transitions.forEach(model::transitionShown)
            visible.pagesWithVisibleEnd.forEach(model::pageEndSeen)
            if (visible.pages.isNotEmpty()) model.loadAround(visible.pages)
        }
    }
    LaunchedEffect(interactions) { interactions.interactions.collect { if (it is DragInteraction.Start) state.userStartedDrag() } }
    LaunchedEffect(model.isRunning) { if (model.isRunning) state.scrollAutomatically(density.density) }

    val isMoving = remember { { state.scrolling.isScrollInProgress } }
    val pageAt = remember { state::page }
    val zoom = remember { state::toggleZoom }
    val zoomBy = remember { { point: Offset, factor: Float -> state.zoomBy(point, Offset.Zero, factor) } }
    val onRubStart = remember { {} }
    val dragOffset = remember { { state.top * state.zoom } }
    val onErase = remember { state::onErase }
    val room = with(density) { 48.dp.toPx() }
    Box(
        Modifier.fillMaxSize().clipToBounds()
            .semantics {
                verticalScrollAxisRange = ScrollAxisRange({ state.top.toFloat() }, { state.tops.last().toFloat() })
                scrollBy { _, y -> state.scrolling.dispatchRawDelta(-y) != 0f }
            }
            .rubbing(model, onRubStart, dragOffset, onErase)
            .readerTaps(model, isMoving, pageAt, zoom, zoomBy)
            .pointerInput(state) { detectPinch(state) }
            .scrollable(state.scrolling, Orientation.Vertical, flingBehavior = rememberSnappingFling(state), interactionSource = interactions),
    ) {
        Box(Modifier.fillMaxSize().graphicsLayer {
            transformOrigin = TransformOrigin(0f, 0f)
            scaleX = state.zoom.toFloat()
            scaleY = scaleX
            translationX = (-state.left * state.zoom).toFloat()
            // A position between two pixels would blur the page.
            translationY = if (state.zoom == 1.0) 0f else (-(state.top - floor(state.top)) * state.zoom).toFloat()
        }) {
            for (rowIndex in state.rowsNearScreen) {
                val row = state.rows[rowIndex]
                key(row) {
                    Box(Modifier.layout { measurable, _ ->
                        // The rows may have changed since the composition.
                        val index = state.rows.indexOf(row)
                        val isPage = row is LongStripRow.Page
                        val width = if (isPage) state.pageWidth else viewport.width
                        val height = if (index < 0) 0 else (state.tops[index + 1] - state.tops[index]).toInt() - if (isPage) state.gap else 0
                        val placeable = measurable.measure(Constraints.fixed(width, height))
                        layout(viewport.width, viewport.height) {
                            if (index >= 0) placeable.placeWithLayer((viewport.width - width) / 2, (state.tops[index] - floor(state.top)).toInt())
                        }
                    }) {
                        when (row) {
                            is LongStripRow.Page -> PageView(row.page, model, Modifier.fillMaxSize(), state.region(row.page), { state.visibleMiddleOffset(row, room) }) { state.widthOnScreen(row) }
                            is LongStripRow.Transition -> TransitionCard(row.transition, model, Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
    }
}

/** A normal fling that can stop at a transition. */
@Composable
private fun rememberSnappingFling(state: LongStripState): FlingBehavior {
    val defaultFling = ScrollableDefaults.flingBehavior()
    val decay = rememberSplineBasedDecay<Float>()
    return remember(state, defaultFling, decay) {
        object : FlingBehavior {
            override suspend fun ScrollScope.performFling(initialVelocity: Float): Float {
                val distance = state.snapDistance(decay.calculateTargetValue(0f, initialVelocity)) ?: return with(defaultFling) { performFling(initialVelocity) }
                var scrolled = 0f
                animate(0f, distance, initialVelocity, spring(stiffness = Spring.StiffnessLow)) { value, _ ->
                    val target = max(value, distance)
                    scrollBy(target - scrolled)
                    scrolled = target
                }
                return 0f
            }
        }
    }
}

/** Uses the initial pass, so that the strip doesn't scroll during a pinch. */
private suspend fun PointerInputScope.detectPinch(state: LongStripState) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
    var isPinching = false
    val pinch = PinchDetector(viewConfiguration.touchSlop)
    var moved = Offset.Zero
    while (true) {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        val fingers = event.changes.filter { it.pressed }
        if (fingers.size > 1) {
            if (!isPinching && !pinch.hasStarted(event)) continue
            if (!isPinching) state.beginPinch()
            isPinching = true
            state.zoomBy(event.calculateCentroid(useCurrent = false), event.calculatePan(), event.calculateZoom())
        } else if (!isPinching && fingers.isNotEmpty()) {
            val change = fingers.single().positionChange()
            val isDragging = moved.getDistance() >= viewConfiguration.touchSlop
            if (!isDragging) moved += change
            // A vertical scroll doesn't move the page sideways.
            if (isDragging && !isVertical(moved)) state.scrollSideways(change.x)
        }
        if (isPinching) event.changes.forEach { it.consume() }
        if (fingers.isEmpty()) break
    }
    if (isPinching) state.endPinch()
}
