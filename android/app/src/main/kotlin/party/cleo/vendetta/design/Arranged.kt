package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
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
                    if (index < order.lastIndex && !isDragged) HorizontalLine(Modifier.padding(start = 50.dp).align(androidx.compose.ui.Alignment.BottomStart))
                }
            }
        }
    }
    SelectionFeedback(order)
}

/** The same for as many as there are, which scroll along when one is dragged to an edge. */
@Composable
fun <T> ArrangedList(items: List<T>, id: (T) -> String, moved: (List<T>) -> Unit, row: @Composable (T, handle: Modifier) -> Unit) {
    var order by remember { mutableStateOf(items) }
    var dragged by remember { mutableStateOf<String?>(null) }
    // How far it is from its place in the list.
    var offset by remember { mutableFloatStateOf(0f) }
    val list = rememberLazyListState()
    fun move(from: Int, to: Int) {
        // Otherwise the list goes along with the row at its top.
        list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
        order = order.toMutableList().apply { add(to, removeAt(from)) }
    }
    fun place() = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == dragged }
    /** Changes places with the one that it lies on. */
    fun settle() {
        val here = place() ?: return
        // The list hasn't followed the last move yet.
        if (order.getOrNull(here.index)?.let(id) != dragged) return
        val middle = here.offset + offset + here.size / 2f
        val other = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index != here.index && middle >= it.offset && middle < it.offset + it.size } ?: return
        move(here.index, other.index)
        offset += here.offset - other.offset
    }
    LaunchedEffect(dragged) {
        while (dragged != null) {
            withFrameNanos {}
            val here = place() ?: continue
            val (top, bottom) = here.offset + offset to here.offset + offset + here.size
            val beyond = if (top < list.layoutInfo.viewportStartOffset) top - list.layoutInfo.viewportStartOffset else (bottom - list.layoutInfo.viewportEndOffset).coerceAtLeast(0f)
            if (beyond == 0f) continue
            offset += list.scrollBy(beyond.coerceIn(-here.size / 4f, here.size / 4f))
            settle()
        }
    }
    LazyColumn(state = list) {
        items(order, id) { item ->
            val isDragged = dragged == id(item)
            val drag = rememberDraggableState {
                offset += it
                settle()
            }
            val space = if (isDragged) Modifier.zIndex(1f).graphicsLayer { translationY = offset } else Modifier.animateItem()
            Box(space.background(if (isDragged) palette.fill else palette.background)) {
                row(item, Modifier.draggable(
                    drag, Orientation.Vertical, startDragImmediately = true,
                    onDragStarted = {
                        offset = 0f
                        dragged = id(item)
                    },
                    onDragStopped = {
                        dragged = null
                        moved(order)
                    },
                ).semantics {
                    val at = order.indexOf(item)
                    customActions = listOf(T.android.moveUp to at - 1, T.android.moveDown to at + 1).filter { it.second in order.indices }.map { (name, to) ->
                        CustomAccessibilityAction(name) {
                            move(at, to)
                            moved(order)
                            true
                        }
                    }
                })
                if (!isDragged) HorizontalLine(Modifier.padding(start = Sizes.text()).align(androidx.compose.ui.Alignment.BottomStart))
            }
        }
    }
    SelectionFeedback(order)
}
