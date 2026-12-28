package party.cleo.vendetta.design

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.DecayAnimationSpec
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.core.tween
import androidx.compose.animation.splineBasedDecay
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.util.lerp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.PageZoom
import party.cleo.vendetta.core.SpreadViewport
import party.cleo.vendetta.core.isEndVisible
import party.cleo.vendetta.core.isOnlyMarginHidden
import party.cleo.vendetta.core.nextScrollPosition
import party.cleo.vendetta.core.panelStepForDrag

/** Where a picture is that can be larger than its frame. Pages of the reader and covers move the same way. */
@Stable
class ZoomState(private val scope: CoroutineScope, private val decay: DecayAnimationSpec<Offset>) {
    var scale by mutableFloatStateOf(1f)
        private set
    /** The picture's top left corner in the frame. */
    var imageOffset by mutableStateOf(Offset.Zero)
        private set
    /** Without zoom. */
    var imageSize by mutableStateOf(Size.Zero)
        private set
    var frameSize by mutableStateOf(Size.Zero)
        private set
    private var start = Offset.Zero
    private var animation: Job? = null
    /** What fills the frame one after the other, in the measure of the picture without zoom. */
    private var panels = emptyList<Rect>()
    var stop by mutableIntStateOf(0)
        private set
    /** Until a finger leads somewhere else. */
    var isAtPanel by mutableStateOf(false)
        private set
    private var isMirrored = false

    fun setPanels(panels: List<Rect>, startsAtEnd: Boolean, isMirrored: Boolean) {
        this.isMirrored = isMirrored
        stop = if (this.panels.isNotEmpty()) min(stop, max(panels.lastIndex, 0)) else if (startsAtEnd) max(panels.lastIndex, 0) else 0
        this.panels = panels
        if (panels.isNotEmpty()) show(stop, isAnimated = false)
    }
    private fun show(index: Int, isAnimated: Boolean) {
        val new = min(frameSize.width / panels[index].width, frameSize.height / panels[index].height).coerceIn(1f, 6f)
        val offset = clampOffset(Offset(frameSize.width, frameSize.height) / 2f - panels[index].center * new, new)
        if (isAnimated) animateTo(new, offset) else {
            scale = new
            moveTo(offset)
        }
        stop = index
        isAtPanel = true
    }
    /** Drags lead from one to the next. False when there is none on that side. */
    fun stepByDrag(drag: Offset): Boolean {
        return scrollStep(panelStepForDrag(drag.x.toDouble(), drag.y.toDouble(), isMirrored), isMirrored, isAnimated = true)
    }

    /** How large a double tap makes it. */
    private var doubleTapScale = 2.5f
    /** It never rests between the left half and the right one, which are as wide as the frame. */
    private var hasTwoHalves = false
    private val showsHalf get() = hasTwoHalves && scale < 1.01f
    /** How close the picture before was, if that stays. */
    private var savedZoom by mutableStateOf<PageZoom?>(null)
    // parity: reader.keep-zoom
    /** What is out at the sides stays there. */
    private val keepsMarginsHidden by derivedStateOf { savedZoom != null && isZoomed && isOnlyMarginHidden((imageSize.width * scale).toDouble(), frameSize.width.toDouble()) }
    /** How close it is looked at. Nothing where a stop decides that. */
    val zoomToSave get() = if (isAtPanel || imageSize.width <= 0) null
        else PageZoom(scale.toDouble(), if (keepsMarginsHidden) (imageOffset.x / (frameSize.width - imageSize.width * scale)).toDouble().coerceIn(0.0, 1.0) else 0.5)

    /** [start] is the part that shows first of a picture that doesn't fit, from 0 to 1 each way. */
    fun layOut(frameSize: Size, imageSize: Size, start: Offset = Offset.Zero, doubleTapScale: Float = 2.5f, hasTwoHalves: Boolean = false, savedZoom: PageZoom? = null) {
        stop()
        this.frameSize = frameSize
        this.imageSize = imageSize
        this.start = start
        this.doubleTapScale = doubleTapScale
        this.hasTwoHalves = hasTwoHalves
        this.savedZoom = savedZoom
        scale = savedZoom?.scale?.toFloat() ?: 1f
        isAtPanel = false
        val side = if (savedZoom != null && keepsMarginsHidden) savedZoom.horizontalPosition.toFloat() else start.x
        imageOffset = clampOffset(Offset((frameSize.width - imageSize.width * scale) * side, (frameSize.height - imageSize.height * scale) * start.y))
    }

    /** What fits stands in the middle, and the rest leaves no gap at its edges. */
    private fun clampOffset(at: Offset, scale: Float = this.scale): Offset {
        fun one(at: Float, size: Float, room: Float) = if (size <= room) (room - size) / 2 else at.coerceIn(room - size, 0f)
        return Offset(one(at.x, imageSize.width * scale, frameSize.width), one(at.y, imageSize.height * scale, frameSize.height))
    }

    fun canMove(by: Offset): Boolean {
        if (keepsMarginsHidden && abs(by.x) > abs(by.y)) return false
        val moved = clampOffset(imageOffset + by) - imageOffset
        return if (abs(by.x) > abs(by.y)) abs(moved.x) > 0.5f else abs(moved.y) > 0.5f
    }
    fun move(by: Offset) { imageOffset = clampOffset(imageOffset + if (keepsMarginsHidden) by.copy(x = 0f) else by) }
    fun zoom(center: Offset, by: Offset, factor: Float) {
        stop()
        isAtPanel = false
        val new = (scale * factor).coerceIn(1f, 4f)
        val moved = center + by - (center - imageOffset) * (new / scale)
        scale = new
        imageOffset = clampOffset(moved)
    }

    fun stop() { animation?.cancel() }
    /** Zoom doesn't stay behind on pictures that were left. */
    fun reset(savedZoom: PageZoom? = null) {
        this.savedZoom = savedZoom
        if (panels.isNotEmpty()) return show(stop, isAnimated = false)
        if (scale != (savedZoom?.scale?.toFloat() ?: 1f)) layOut(frameSize, imageSize, start, doubleTapScale, hasTwoHalves, savedZoom)
        else if (savedZoom != null && keepsMarginsHidden) imageOffset = clampOffset(imageOffset.copy(x = (frameSize.width - imageSize.width * scale) * savedZoom.horizontalPosition.toFloat()))
    }

    val isZoomed get() = scale > 1.01f && !isAtPanel
    val isAtTop get() = (scale < 1.01f || keepsMarginsHidden) && imageOffset.y > -1
    /** All of it was there to see, but for this margin. */
    fun isAtEnd(margin: Float, isMirrored: Boolean): Boolean {
        if (isAtPanel) return stop == panels.lastIndex
        val width = (imageSize.width * scale).toDouble()
        val height = (imageSize.height * scale).toDouble()
        if (frameSize.height <= 0 || width <= 0 || height <= 0) return false
        val left = if (keepsMarginsHidden) 0.0 else (-imageOffset.x - margin) / width
        val right = if (keepsMarginsHidden) 1.0 else (frameSize.width - imageOffset.x + margin) / width
        return isEndVisible(isMirrored, left, right, (frameSize.height - imageOffset.y + margin) / height)
    }

    /** Moves on inside the picture. False when there is nothing more of it in that direction. */
    fun scrollStep(step: Int, isMirrored: Boolean, isAnimated: Boolean): Boolean {
        if (panels.isNotEmpty()) {
            // Back to the one that was left, and then on from there.
            val next = if (isAtPanel) stop + step else stop
            if (next !in panels.indices) return false
            show(next, isAnimated)
            return true
        }
        val now = SpreadViewport(
            -imageOffset.x.toDouble(), -imageOffset.y.toDouble(), (imageSize.width * scale).toDouble(), (imageSize.height * scale).toDouble(),
            frameSize.width.toDouble(), frameSize.height.toDouble(), showsHalf, keepsMarginsHidden,
        )
        val next = nextScrollPosition(now, step, isMirrored)?.let { clampOffset(Offset(-it.x.toFloat(), -it.y.toFloat())) } ?: return false
        if (isAnimated) animateTo(scale, next) else moveTo(next)
        return true
    }

    fun fling(speed: Velocity) {
        if (!showsHalf) return glide(if (keepsMarginsHidden) speed.copy(x = 0f) else speed)
        val isRight = if (abs(speed.x) > 400) speed.x < 0 else imageOffset.x < (frameSize.width - imageSize.width) / 2
        animateTo(scale, clampOffset(Offset(if (isRight) frameSize.width - imageSize.width else 0f, imageOffset.y)))
    }
    private fun glide(speed: Velocity) = start {
        val from = imageOffset
        AnimationState(Offset.VectorConverter, Offset.Zero, Offset(speed.x, speed.y)).animateDecay(decay) { imageOffset = clampOffset(from + value) }
    }
    /** In, with [at] in the middle, or out again. */
    fun toggle(at: Offset) {
        val isLarge = scale > 1.01f
        if (!isLarge && panels.isNotEmpty()) return show(panels.indexOfFirst { (at - imageOffset) in it }.takeIf { it >= 0 } ?: stop, isAnimated = true)
        isAtPanel = false
        val new = if (isLarge) 1f else doubleTapScale
        animateTo(new, clampOffset(Offset(frameSize.width, frameSize.height) / 2f - (at - imageOffset) / scale * new, new))
    }
    private fun moveTo(offset: Offset) {
        stop()
        imageOffset = offset
    }
    private fun animateTo(scale: Float, offset: Offset) = start {
        val oldScale = this.scale
        val oldOffset = imageOffset
        animate(0f, 1f, animationSpec = tween(250)) { part, _ ->
            this.scale = lerp(oldScale, scale, part)
            imageOffset = lerp(oldOffset, offset, part)
        }
    }
    private fun start(work: suspend () -> Unit) {
        stop()
        animation = scope.launch { work() }
    }
}

@Composable
fun rememberZoom(): ZoomState {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    return remember { ZoomState(scope, splineBasedDecay(density)) }
}

/** The frame. Drags that lead out of the picture are left to whatever is around it, which then goes on to the next one. */
@Composable
fun ZoomFrame(state: ZoomState, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier.clipToBounds().pointerInput(state) { moveAndZoom(state) }) {
        Box(Modifier.layout { measurable, room ->
            val inside = measurable.measure(Constraints.fixed(state.imageSize.width.roundToInt(), state.imageSize.height.roundToInt()))
            layout(room.maxWidth, room.maxHeight) {
                inside.placeWithLayer(0, 0) {
                    transformOrigin = TransformOrigin(0f, 0f)
                    scaleX = state.scale
                    scaleY = state.scale
                    // Between two pixels, all of it would look soft.
                    translationX = state.imageOffset.x.roundToInt().toFloat()
                    translationY = state.imageOffset.y.roundToInt().toFloat()
                }
            }
        }) { content() }
    }
}

/** Whether a finger went so straight up or down that a zoomed page shouldn't drift to the side. */
fun isVertical(moved: Offset) = abs(moved.x) < abs(moved.y) * 0.4f

/** Two fingers that only tap don't zoom. */
class PinchDetector(private val slop: Float) {
    private var zoom = 1f
    private var pan = Offset.Zero
    fun hasStarted(event: PointerEvent): Boolean {
        zoom *= event.calculateZoom()
        pan += event.calculatePan()
        return abs(1 - zoom) * event.calculateCentroidSize(useCurrent = false) > slop || pan.getDistance() > slop
    }
}

private suspend fun PointerInputScope.moveAndZoom(state: ZoomState) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = false)
    state.stop()
    var moved = Offset.Zero
    var isMine = false
    var hasFollowed = false
    var isUpright = false
    val pinch = PinchDetector(viewConfiguration.touchSlop)
    val tracker = VelocityTracker()
    while (true) {
        val event = awaitPointerEvent()
        val fingers = event.changes.filter { it.pressed }
        if (fingers.isEmpty()) {
            if (isMine) event.changes.forEach { it.consume() }
            break
        }
        // Another gesture took the drag.
        if (!isMine && event.changes.any { it.isConsumed }) return@awaitEachGesture
        if (fingers.size > 1) {
            if (!isMine && !pinch.hasStarted(event)) continue
            isMine = true
            tracker.resetTracking()
            state.zoom(event.calculateCentroid(useCurrent = false), event.calculatePan(), event.calculateZoom())
        } else {
            val finger = fingers.single()
            tracker.addPointerInputChange(finger)
            val by = finger.positionChange()
            if (!isMine) {
                moved += by
                if (moved.getDistance() < viewConfiguration.touchSlop) continue
                hasFollowed = state.isAtPanel
                if (if (hasFollowed) !state.stepByDrag(moved) else !state.canMove(moved)) return@awaitEachGesture
                isMine = true
                isUpright = isVertical(moved)
            }
            if (!hasFollowed) state.move(if (isUpright) by.copy(x = 0f) else by)
        }
        event.changes.forEach { it.consume() }
    }
    if (isMine && !hasFollowed) state.fling(tracker.calculateVelocity().let { if (isUpright) it.copy(x = 0f) else it })
}
