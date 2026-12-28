package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlinx.coroutines.launch

/** What a row does when it is swiped to one side. */
class SwipeAction(val title: String, @DrawableRes val icon: Int, val color: Color, val perform: () -> Unit)

/** A row that does one thing at once for each side it is swiped to. */
@Composable
fun SwipeRow(left: SwipeAction?, right: SwipeAction?, content: @Composable () -> Unit) {
    if (left == null && right == null) return content()
    val offset = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val threshold = with(LocalDensity.current) { 70.dp.toPx() }
    // How far the finger went. The row gets heavier once that is enough.
    val dragDistance = remember { floatArrayOf(0f) }
    val side by remember { derivedStateOf { sign(offset.value) } }
    val isPastThreshold by remember { derivedStateOf { abs(offset.value) >= threshold } }
    fun action(side: Float) = if (side < 0) left else if (side > 0) right else null
    val drag = rememberDraggableState {
        val to = dragDistance[0] + it
        dragDistance[0] = if (action(sign(to)) == null) 0f else to
        val way = abs(dragDistance[0])
        scope.launch { offset.snapTo((minOf(way, threshold) + maxOf(0f, way - threshold) * 0.3f) * sign(dragDistance[0])) }
    }
    val back = palette.background
    Box(
        // Only cut off while it moves, as there is one for every row.
        Modifier.drawWithContent { if (side == 0f) drawContent() else clipRect { this@drawWithContent.drawContent() } }.draggable(drag, Orientation.Horizontal, onDragStarted = { dragDistance[0] = 0f }, onDragStopped = {
            val done = action(dragDistance[0]).takeIf { abs(dragDistance[0]) >= threshold }
            scope.launch { offset.animateTo(0f) }
            done?.perform?.invoke()
        }).semantics {
            customActions = listOfNotNull(left, right).map { one ->
                CustomAccessibilityAction(one.title) {
                    one.perform()
                    true
                }
            }
        },
    ) {
        action(side)?.let {
            Box(Modifier.matchParentSize().background(it.color.faded(if (isPastThreshold) 1f else 0.18f)).padding(horizontal = 24.dp), if (side < 0) Alignment.CenterEnd else Alignment.CenterStart) {
                Symbol(it.icon, size = 24.dp, tint = if (isPastThreshold) Color.White else it.color)
            }
        }
        // What is below doesn't shine through a row without a color of its own.
        Box(Modifier.offset { IntOffset(offset.value.roundToInt(), 0) }.background(if (side == 0f) Color.Transparent else back)) { content() }
    }
    SelectionFeedback(isPastThreshold)
}
