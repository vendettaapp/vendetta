package party.cleo.vendetta.reader

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.VolumeKeys
import party.cleo.vendetta.settings.AppSettings

/** Taps, double taps and long presses, the same in every mode. A touch that stops moving pages does nothing else. */
fun Modifier.readerTaps(model: ReaderModel, isMoving: () -> Boolean, page: (Offset) -> ReaderPage?, zoom: (Offset) -> Unit) = composed {
    val view = LocalView.current
    pointerInput(model, isMoving, page, zoom) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val stops = isMoving()
            // The same touch once more, after everything inside had a look at it.
            val down = awaitPointerEvent().changes.first()
            if (stops || down.isConsumed) return@awaitEachGesture
            val at = down.position
            val x = at.x.toDouble() / size.width
            val y = at.y.toDouble() / size.height
            val up = try {
                withTimeout(viewConfiguration.longPressTimeoutMillis) { waitForUpInPlace(at) }
            } catch (_: PointerEventTimeoutCancellationException) {
                page(at)?.takeIf { it.isLoaded }?.let {
                    if (AppSettings.options.vibrates) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    model.menu = it
                }
                null
            } ?: return@awaitEachGesture
            up.consume()
            // Turning pages can't wait to see whether a second tap follows.
            if (model.options.doubleTapZooms && (model.showsControls || model.step(x, y) == 0)) {
                if (withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown() } != null) {
                    waitForUpOrCancellation()?.let {
                        it.consume()
                        zoom(it.position)
                    }
                    return@awaitEachGesture
                }
            }
            model.tap(x, y)
        }
    }
}

/** Nothing when the finger moves away, also where nothing scrolls that way. */
private suspend fun AwaitPointerEventScope.waitForUpInPlace(start: Offset): PointerInputChange? {
    while (true) {
        val changes = awaitPointerEvent().changes
        if (changes.all { it.changedToUp() }) return changes.first()
        if (changes.any { it.isConsumed || (it.position - start).getDistance() > viewConfiguration.touchSlop }) return null
        // Something around this may take it afterwards.
        if (awaitPointerEvent(PointerEventPass.Final).changes.any { it.isConsumed }) return null
    }
}

/** Which way a key goes, or 0 for closing. */
fun step(key: Key, mode: ReaderMode, volume: VolumeKeys): Int? {
    val forward = if (mode == ReaderMode.RIGHT_TO_LEFT) -1 else 1
    return when (key) {
        Key.DirectionRight -> forward
        Key.DirectionLeft -> -forward
        Key.DirectionDown, Key.Spacebar, Key.PageDown -> 1
        Key.DirectionUp, Key.PageUp -> -1
        Key.VolumeDown, Key.VolumeUp -> when (volume) {
            VolumeKeys.ON -> if (key == Key.VolumeDown) 1 else -1
            VolumeKeys.REVERSED -> if (key == Key.VolumeDown) -1 else 1
            VolumeKeys.OFF -> null
        }
        Key.Escape -> 0
        else -> null
    }
}
