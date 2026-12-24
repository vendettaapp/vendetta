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
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.TransformOrigin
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
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Where a picture is that can be larger than its frame. Pages of the reader and covers move the same way. */
@Stable
class ZoomState(private val scope: CoroutineScope, private val decay: DecayAnimationSpec<Offset>) {
    var scale by mutableFloatStateOf(1f)
        private set
    /** The picture's top left corner in the frame. */
    var corner by mutableStateOf(Offset.Zero)
        private set
    /** Without zoom. */
    var picture by mutableStateOf(Size.Zero)
        private set
    var frame by mutableStateOf(Size.Zero)
        private set
    private var start = Offset.Zero
    private var motion: Job? = null

    /** [start] is the part that shows first of a picture that doesn't fit, from 0 to 1 each way. */
    fun place(frame: Size, picture: Size, start: Offset = Offset.Zero) {
        stop()
        this.frame = frame
        this.picture = picture
        this.start = start
        scale = 1f
        corner = within(Offset((frame.width - picture.width) * start.x, (frame.height - picture.height) * start.y))
    }

    /** What fits stands in the middle, and the rest leaves no gap at its edges. */
    private fun within(at: Offset, scale: Float = this.scale): Offset {
        fun one(at: Float, size: Float, room: Float) = if (size <= room) (room - size) / 2 else at.coerceIn(room - size, 0f)
        return Offset(one(at.x, picture.width * scale, frame.width), one(at.y, picture.height * scale, frame.height))
    }

    fun canMove(by: Offset): Boolean {
        val moved = within(corner + by) - corner
        return if (abs(by.x) > abs(by.y)) abs(moved.x) > 0.5f else abs(moved.y) > 0.5f
    }
    fun move(by: Offset) { corner = within(corner + by) }
    fun zoom(centre: Offset, by: Offset, factor: Float) {
        val new = (scale * factor).coerceIn(1f, 4f)
        val moved = centre + by - (centre - corner) * (new / scale)
        scale = new
        corner = within(moved)
    }

    fun stop() { motion?.cancel() }
    /** Zoom doesn't stay behind on pictures that were left. */
    fun reset() { if (scale > 1) place(frame, picture, start) }

    val isAtTop get() = scale < 1.01f && corner.y > -1
    fun isAtBottom(margin: Float) = frame.height > 0 && corner.y + picture.height * scale <= frame.height + margin

    /** Moves on inside the picture. False when there is nothing more of it in that direction. */
    fun advance(step: Int, isMirrored: Boolean): Boolean {
        val sideways = if (isMirrored) -step else step
        val across = within(corner - Offset(sideways * frame.width * 0.8f, 0f))
        val down = within(corner - Offset(0f, step * frame.height * 0.8f))
        val isWide = picture.width * scale > frame.width + 8
        // Across first, then the next row.
        if (isWide && abs(across.x - corner.x) > 8) moveTo(across)
        else if (abs(down.y - corner.y) > 8) moveTo(if (isWide) down.copy(x = if (sideways > 0) 0f else -Float.MAX_VALUE) else down)
        else return false
        return true
    }

    fun fling(speed: Velocity) = start {
        val from = corner
        AnimationState(Offset.VectorConverter, Offset.Zero, Offset(speed.x, speed.y)).animateDecay(decay) { corner = within(from + value) }
    }
    /** In, with [at] in the middle, or out again. */
    fun toggle(at: Offset) {
        val new = if (scale > 1.01f) 1f else 2.5f
        glide(new, within(Offset(frame.width, frame.height) / 2f - (at - corner) / scale * new, new))
    }
    private fun moveTo(corner: Offset) = glide(scale, within(corner))
    private fun glide(scale: Float, corner: Offset) = start {
        val oldScale = this.scale
        val oldCorner = this.corner
        animate(0f, 1f, animationSpec = tween(250)) { part, _ ->
            this.scale = lerp(oldScale, scale, part)
            this.corner = lerp(oldCorner, corner, part)
        }
    }
    private fun start(work: suspend () -> Unit) {
        stop()
        motion = scope.launch { work() }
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
            val inside = measurable.measure(Constraints.fixed(state.picture.width.roundToInt(), state.picture.height.roundToInt()))
            layout(room.maxWidth, room.maxHeight) {
                inside.placeWithLayer(0, 0) {
                    transformOrigin = TransformOrigin(0f, 0f)
                    scaleX = state.scale
                    scaleY = state.scale
                    // Between two pixels, all of it would look soft.
                    translationX = state.corner.x.roundToInt().toFloat()
                    translationY = state.corner.y.roundToInt().toFloat()
                }
            }
        }) { content() }
    }
}

private suspend fun PointerInputScope.moveAndZoom(state: ZoomState) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = false)
    state.stop()
    var moved = Offset.Zero
    var isMine = false
    val tracker = VelocityTracker()
    while (true) {
        val event = awaitPointerEvent()
        val fingers = event.changes.filter { it.pressed }
        if (fingers.isEmpty()) {
            if (isMine) event.changes.forEach { it.consume() }
            break
        }
        // Somebody else took the drag.
        if (!isMine && event.changes.any { it.isConsumed }) return@awaitEachGesture
        if (fingers.size > 1) {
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
                if (!state.canMove(moved)) return@awaitEachGesture
                isMine = true
            }
            state.move(by)
        }
        event.changes.forEach { it.consume() }
    }
    if (isMine) state.fling(tracker.calculateVelocity())
}
