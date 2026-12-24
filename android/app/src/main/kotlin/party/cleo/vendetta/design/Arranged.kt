package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import party.cleo.vendetta.app.T

/** Rows of one height that can be dragged to another place by their handle. Those that are fixed stay behind the others. */
@Composable
fun <T> Arranged(items: List<T>, id: (T) -> String, moved: (List<T>) -> Unit, isFixed: (T) -> Boolean = { false }, row: @Composable (T, handle: Modifier) -> Unit) {
    var order by remember(items) { mutableStateOf(items) }
    var dragged by remember { mutableStateOf<String?>(null) }
    var offset by remember { mutableFloatStateOf(0f) }
    var height by remember { mutableIntStateOf(1) }
    fun move(item: T, by: Int): Boolean {
        val at = order.indexOf(item)
        if (at + by !in order.indices || isFixed(order[at + by])) return false
        order = order.toMutableList().apply { add(at + by, removeAt(at)) }
        return true
    }
    Column {
        order.forEachIndexed { index, item ->
            key(id(item)) {
                val isDragged = dragged == id(item)
                val drag = rememberDraggableState {
                    offset += it
                    val step = if (offset > height / 2) 1 else if (offset < -height / 2) -1 else 0
                    if (step != 0 && move(item, step)) offset -= step * height
                }
                Box(
                    Modifier.zIndex(if (isDragged) 1f else 0f).graphicsLayer { translationY = if (isDragged) offset else 0f }
                        .background(if (isDragged) palette.fill else palette.group).onSizeChanged { height = it.height },
                ) {
                    row(item, Modifier.draggable(
                        drag, Orientation.Vertical, startDragImmediately = true,
                        onDragStarted = {
                            offset = 0f
                            dragged = id(item)
                        },
                        onDragStopped = {
                            dragged = null
                            if (order != items) moved(order)
                        },
                    ).semantics {
                        customActions = listOf(T.android.moveUp to -1, T.android.moveDown to 1).map { (name, step) ->
                            CustomAccessibilityAction(name) { move(item, step).also { if (it) moved(order) } }
                        }
                    })
                    if (index < order.lastIndex && !isDragged) Line(Modifier.padding(start = 50.dp).align(androidx.compose.ui.Alignment.BottomStart))
                }
            }
        }
    }
    SelectionFeedback(order)
}
