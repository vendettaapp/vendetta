package party.cleo.vendetta.reader

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.pow
import kotlinx.coroutines.launch
import party.cleo.vendetta.core.InputAction
import party.cleo.vendetta.core.ReaderInput
import party.cleo.vendetta.core.ReaderKey
import party.cleo.vendetta.core.EraseArea
import party.cleo.vendetta.core.RubTracker
import party.cleo.vendetta.settings.AppSettings

/** Handles the taps, double taps and long presses of all modes. The core decides what each of them does. A touch that stops a scroll does nothing else. */
// parity: reader.gestures
fun Modifier.readerTaps(model: ReaderModel, isMoving: () -> Boolean, page: (Offset) -> ReaderPage?, toggleZoom: (Offset) -> Unit, zoomBy: (Offset, Float) -> Unit) = composed {
    val view = LocalView.current
    fun perform(input: ReaderInput, point: Offset) {
        when (val action = model.options.inputAction(input, model.state) ?: return) {
            InputAction.MENU -> model.menuPage = page(point)?.takeIf { it.isLoaded } ?: return
            InputAction.TOGGLE_FAVORITE_PAGE -> {
                val favorite = page(point)?.takeIf { it.isLoaded } ?: return
                model.app.scope.launch { model.toggleFavorite(favorite) }
            }
            InputAction.ZOOM -> toggleZoom(point)
            InputAction.MAGNIFY -> model.isMagnifying = true
            InputAction.NOTHING -> return
            InputAction.TOGGLE_CONTROLS, InputAction.FORWARD, InputAction.BACK, InputAction.NEXT_CHAPTER, InputAction.PREVIOUS_CHAPTER, InputAction.TOGGLE_AUTOMATIC_READING, InputAction.CLOSE -> model.perform(action)
        }
        if (input == ReaderInput.LongPress && AppSettings.options.vibrates) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    }
    val magnification by animateFloatAsState(if (model.isMagnifying) 2.5f else 1f, tween(200))
    pointerInput(model, isMoving, page, toggleZoom, zoomBy) {
        fun moveMagnifier(point: Offset) { model.magnifierPoint = Offset(point.x / size.width, point.y / size.height) }
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val onlyStopsScroll = isMoving()
            // The same touch after the views inside have seen it.
            val down = awaitPointerEvent().changes.first()
            val point = down.position
            suspend fun AwaitPointerEventScope.finishDoubleTap(secondDown: PointerInputChange) {
                if (model.options.inputAction(ReaderInput.DoubleTap, model.state) == InputAction.ZOOM && zoomByDragging(secondDown, zoomBy)) return
                waitForUpOrCancellation()?.let {
                    it.consume()
                    perform(ReaderInput.DoubleTap, it.position)
                }
            }
            if (onlyStopsScroll) {
                // The tap does nothing else, but it can be the first of a double tap.
                if (!waitForUpIgnoringConsumed(down) || !model.options.shouldWaitForDoubleTap(point.x.toDouble() / size.width, point.y.toDouble() / size.height, model.state)) return@awaitEachGesture
                val secondDown = withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown() } ?: return@awaitEachGesture
                if ((secondDown.position - point).getDistance() <= MAX_DOUBLE_TAP_DISTANCE.toPx()) finishDoubleTap(secondDown)
                return@awaitEachGesture
            }
            if (down.isConsumed) return@awaitEachGesture
            val fingerCount = try {
                withTimeout(viewConfiguration.longPressTimeoutMillis) { waitForUpInPlace(down) }
            } catch (_: PointerEventTimeoutCancellationException) {
                moveMagnifier(point)
                try {
                    perform(ReaderInput.LongPress, point)
                    // Uses the initial pass, so that nothing scrolls meanwhile.
                    while (model.isMagnifying) {
                        val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                        changes.forEach { it.consume() }
                        moveMagnifier((changes.firstOrNull { it.pressed } ?: break).position)
                    }
                // Also runs when the layout changes under the finger.
                } finally { model.isMagnifying = false }
                return@awaitEachGesture
            }
            // While the thumbnails are open, a tap only closes them.
            if (fingerCount > 0 && model.isScrubbing) model.isScrubbing = false else when (fingerCount) {
                1 -> {
                    fun tap(point: Offset) = ReaderInput.Tap(point.x.toDouble() / size.width, point.y.toDouble() / size.height)
                    val firstTap = tap(point)
                    val secondDown = if (model.options.shouldWaitForDoubleTap(firstTap.x, firstTap.y, model.state)) withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown() } else null
                    if (secondDown != null && (secondDown.position - point).getDistance() > MAX_DOUBLE_TAP_DISTANCE.toPx()) {
                        // Two separate taps.
                        perform(firstTap, point)
                        if (waitForUpInPlace(secondDown) == 1) perform(tap(secondDown.position), secondDown.position)
                    } else if (secondDown != null) finishDoubleTap(secondDown)
                    else perform(firstTap, point)
                }
                2 -> perform(ReaderInput.TwoFingerTap, point)
            }
        }
    // The gestures are handled outside of the magnified layer, so the layout of the pages doesn't change.
    // parity: reader.closer
    }.graphicsLayer {
        scaleX = magnification
        scaleY = magnification
        transformOrigin = TransformOrigin(model.magnifierPoint.x, model.magnifierPoint.y)
    }
}

/**
 * Detects a finger that rubs from side to side to erase something. It sees all touches first, but only takes them once it is sure.
 * [dragOffset] is how far the page has moved with the finger, as the area under the finger stays the same.
 */
// parity: reader.hide-page
fun Modifier.rubbing(model: ReaderModel, onRubStart: () -> Unit, dragOffset: () -> Double, onErase: (EraseArea) -> Unit) = composed {
    val view = LocalView.current
    pointerInput(model, onRubStart, dragOffset, onErase) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            if (!model.options.erasesByRubbing) return@awaitEachGesture
            onRubStart()
            RubTracker(size.width.toDouble()).use { tracker ->
                var isDone = false
                fun track(finger: PointerInputChange) {
                    val area = tracker.track(finger.position.x.toDouble(), finger.position.y + dragOffset(), finger.uptimeMillis / 1000.0) ?: return
                    isDone = true
                    if (AppSettings.options.vibrates) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    onErase(area)
                }
                track(down)
                while (true) {
                    val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                    // A moving finger also belongs to the magnifier.
                    if ((changes.size > 1 || model.isMagnifying) && !isDone) break
                    if (!isDone && changes.first().pressed) track(changes.first())
                    // Stops the scroll that the finger started.
                    if (isDone) changes.forEach { it.consume() }
                    if (changes.none { it.pressed }) break
                }
            }
        }
    }
}

/** The largest distance between the taps of a double tap. */
private val MAX_DOUBLE_TAP_DISTANCE = 45.dp

/** Zooms while the second tap is held and moves up or down. Returns false if the finger lifts or moves elsewhere. */
// parity: reader.drag-zoom
private suspend fun AwaitPointerEventScope.zoomByDragging(down: PointerInputChange, zoomBy: (Offset, Float) -> Unit): Boolean {
    var isDragging = false
    while (true) {
        // Uses the initial pass, so that nothing scrolls meanwhile.
        val changes = awaitPointerEvent(PointerEventPass.Initial).changes
        val finger = changes.singleOrNull()
        if (!isDragging) {
            // The event isn't consumed, so the caller can handle it.
            if (finger == null || !finger.pressed) return false
            val distance = finger.position - down.position
            if (distance.getDistance() < viewConfiguration.touchSlop) continue
            if (abs(distance.x) > abs(distance.y)) return false
            isDragging = true
        }
        changes.forEach { it.consume() }
        if (finger == null || !finger.pressed) return true
        zoomBy(down.position, 2f.pow(finger.positionChangeIgnoreConsumed().y * 5 / size.height))
    }
}

/** Waits until the finger lifts, and returns whether that was a short tap in place. The scroll that it stopped consumes its events. */
private suspend fun AwaitPointerEventScope.waitForUpIgnoringConsumed(down: PointerInputChange): Boolean {
    while (true) {
        val finger = awaitPointerEvent().changes.singleOrNull() ?: return false
        if ((finger.position - down.position).getDistance() > viewConfiguration.touchSlop || finger.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis) return false
        if (!finger.pressed) return true
    }
}

/** Waits until all fingers lift, and returns their number. Returns 0 if one of them moved. */
private suspend fun AwaitPointerEventScope.waitForUpInPlace(first: PointerInputChange): Int {
    val startPositions = mutableMapOf(first.id to first.position)
    while (true) {
        val changes = awaitPointerEvent().changes
        changes.forEach { startPositions.putIfAbsent(it.id, it.position) }
        if (changes.any { it.isConsumed || (it.position - startPositions.getValue(it.id)).getDistance() > viewConfiguration.touchSlop }) return 0
        if (changes.all { it.changedToUp() }) {
            changes.forEach { it.consume() }
            return startPositions.size
        }
        // A view around this one may consume the event later.
        if (awaitPointerEvent(PointerEventPass.Final).changes.any { it.isConsumed }) return 0
    }
}

/** The key as the core knows it. Null if the reader doesn't use it. */
fun readerKey(key: Key, isShifted: Boolean) = when (key) {
    Key.DirectionLeft -> ReaderKey.LEFT
    Key.DirectionRight -> ReaderKey.RIGHT
    Key.DirectionUp -> ReaderKey.UP
    Key.DirectionDown -> ReaderKey.DOWN
    Key.PageUp -> ReaderKey.PAGE_UP
    Key.PageDown -> ReaderKey.PAGE_DOWN
    Key.Spacebar -> if (isShifted) ReaderKey.PAGE_UP else ReaderKey.SPACE
    Key.Enter, Key.DirectionCenter -> ReaderKey.ENTER
    Key.Escape -> ReaderKey.ESCAPE
    Key.N -> ReaderKey.NEXT
    Key.P -> ReaderKey.PREVIOUS
    Key.VolumeUp -> ReaderKey.VOLUME_UP
    Key.VolumeDown -> ReaderKey.VOLUME_DOWN
    else -> null
}
