package party.cleo.vendetta.reader

import androidx.compose.foundation.gestures.Orientation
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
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
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import party.cleo.vendetta.core.MarginUse
import party.cleo.vendetta.core.ReaderMode

// parity: reader.zoom, reader.auto
@Composable
fun StripPages(model: ReaderModel) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val state = remember { StripState(model, scope) }
    val touches = remember { MutableInteractionSource() }
    val options = model.options
    val frame = IntSize(constraints.maxWidth, constraints.maxHeight)
    val margin = when (options.paddingUse) {
        MarginUse.ALWAYS -> options.padding
        MarginUse.UPRIGHT -> if (frame.width > frame.height) 0.0 else options.padding
        MarginUse.SIDEWAYS -> if (frame.width > frame.height) options.padding else 0.0
    }
    // Strips get unreadably large across a wide screen.
    val column = (min(frame.width.toDouble(), max(with(density) { 500.dp.toPx() }.toDouble(), frame.height * 0.8)) * (1 - 2 * margin)).roundToInt()
    val gap = if (model.mode == ReaderMode.STRIP_WITH_GAPS) with(density) { options.stripGap.dp.roundToPx() } else 0
    val turnHeight = with(density) { 420.dp.roundToPx() }
    val rows = model.rows()
    remember(rows, frame, column, gap) { state.place(rows, frame, column, gap, turnHeight) }

    DisposableEffect(state) {
        model.pager = state
        onDispose { if (model.pager === state) model.pager = null }
    }
    LaunchedEffect(state) {
        val room = with(density) { 8.dp.toPx() }
        snapshotFlow { state.sight(room) }.collect { sight ->
            sight.turns.forEach(model::see)
            sight.seen.forEach(model::seen)
            if (sight.pages.isNotEmpty()) model.look(sight.pages)
        }
    }
    LaunchedEffect(touches) { touches.interactions.collect { if (it is DragInteraction.Start) state.dragged() } }
    LaunchedEffect(model.isRunning) { if (model.isRunning) state.automate(density.density) }

    val isMoving = remember { { state.scrolling.isScrollInProgress } }
    val pageAt = remember { state::page }
    val zoom = remember { state::toggleZoom }
    Box(
        Modifier.fillMaxSize().clipToBounds()
            .semantics {
                verticalScrollAxisRange = ScrollAxisRange({ state.top.toFloat() }, { state.tops.last().toFloat() })
                scrollBy { _, y -> state.scrolling.dispatchRawDelta(-y) != 0f }
            }
            .readerTaps(model, isMoving, pageAt, zoom)
            .pointerInput(state) { pinch(state) }
            .scrollable(state.scrolling, Orientation.Vertical, interactionSource = touches),
    ) {
        Box(Modifier.fillMaxSize().graphicsLayer {
            transformOrigin = TransformOrigin(0f, 0f)
            scaleX = state.zoom.toFloat()
            scaleY = scaleX
            translationX = (-state.left * state.zoom).toFloat()
            // Between two pixels, all of it would look soft.
            translationY = if (state.zoom == 1.0) 0f else (-(state.top - floor(state.top)) * state.zoom).toFloat()
        }) {
            for (index in state.near) {
                val row = state.rows[index]
                key(row) {
                    Box(Modifier.layout { measurable, _ ->
                        // Rows may have moved since this was composed.
                        val at = state.rows.indexOf(row)
                        val isPage = row is StripRow.Page
                        val width = if (isPage) state.column else frame.width
                        val height = if (at < 0) 0 else (state.tops[at + 1] - state.tops[at]).toInt() - if (isPage) state.gap else 0
                        val placed = measurable.measure(Constraints.fixed(width, height))
                        layout(frame.width, frame.height) {
                            if (at >= 0) placed.placeWithLayer((frame.width - width) / 2, (state.tops[at] - floor(state.top)).toInt())
                        }
                    }) {
                        when (row) {
                            is StripRow.Page -> PageView(row.page, model, Modifier.fillMaxSize())
                            is StripRow.Turn -> TurnCard(row.turn, model, Modifier.fillMaxSize())
                        }
                    }
                }
            }
        }
    }
}

/** Goes first, so that the strip doesn't scroll under two fingers. */
private suspend fun PointerInputScope.pinch(state: StripState) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
    var isPinching = false
    while (true) {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        val fingers = event.changes.filter { it.pressed }
        if (fingers.size > 1) {
            isPinching = true
            state.zoom(event.calculateCentroid(useCurrent = false), event.calculatePan(), event.calculateZoom())
        } else if (!isPinching && fingers.isNotEmpty()) {
            state.slide(fingers.single().positionChange().x)
        }
        if (isPinching) event.changes.forEach { it.consume() }
        if (fingers.isEmpty()) break
    }
}
