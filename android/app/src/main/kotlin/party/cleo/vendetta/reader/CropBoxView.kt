package party.cleo.vendetta.reader

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.longStripWidth
import party.cleo.vendetta.design.BehindPicture
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.semibold

/** Pages with a box that the user drags around an area. [box] and the rects of the pages are in pixels of [canvas], which holds all pages. */
@Composable
fun CropBoxScreen(
    pages: List<Pair<DecodedPage, Rect>>, canvas: Size, hint: String, box: Rect, onChange: (Rect) -> Unit, cancel: () -> Unit,
    /** The box is what is below a line. */ onlyMovesTop: Boolean = false,
    /** Each button needs the modifier to get its share of the row. */ buttons: @Composable (Modifier) -> Unit,
) {
    BackHandler(onBack = cancel)
    Box(Modifier.fillMaxSize().background(BehindPicture)) {
        CropBoxView(pages, canvas, onlyMovesTop, box, onChange)
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = Sizes.margin, vertical = 8.dp)) {
            // In the same place as in the reader.
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundButton(T.common.cancel, R.drawable.ic_close, onClick = cancel)
                Box(Modifier.weight(1f), Alignment.Center) {
                    Box(Modifier.background(ControlBackground, CircleShape).edged(CircleShape).heightIn(min = 44.dp).padding(horizontal = Sizes.margin, vertical = 4.dp), Alignment.Center) {
                        Text(hint, style = Fonts.subheadline.semibold.copy(textAlign = TextAlign.Center), color = OnPicture, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
                Spacer(Modifier.width(44.dp))
            }
            Spacer(Modifier.weight(1f))
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { buttons(Modifier.weight(1f)) }
        }
    }
}

/** The edges that are being dragged, and the box and finger position at the start. */
private class DraggedEdges(val left: Boolean, val top: Boolean, val right: Boolean, val bottom: Boolean, val from: Rect, val start: Offset) {
    val isAny get() = left || top || right || bottom
}

/** The pages at the width of the screen. Dragging an edge of the box changes the box, dragging elsewhere scrolls. */
@Composable
private fun CropBoxView(pages: List<Pair<DecodedPage, Rect>>, canvas: Size, onlyMovesTop: Boolean, box: Rect, onChange: (Rect) -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val screen = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
    val scale = remember(screen, canvas) { longStripWidth(screen.width.toDouble(), screen.height.toDouble(), density.density.toDouble()).toFloat() / canvas.width }
    val size = Size(canvas.width * scale, canvas.height * scale)
    // Leaves room for the buttons above and below.
    val above = with(density) { WindowInsets.safeDrawing.getTop(this) + 68.dp.toPx() }
    val below = with(density) { WindowInsets.safeDrawing.getBottom(this) + 72.dp.toPx() }
    val visibleHeight = screen.height - above - below
    val centering = max((visibleHeight - size.height) / 2, 0f)
    val scroll = rememberScrollState(max(box.center.y * scale - visibleHeight / 2, 0f).toInt())
    var draggedEdges by remember { mutableStateOf<DraggedEdges?>(null) }
    /** The position on the page, minus the scroll offset. */
    var finger by remember { mutableStateOf(Offset.Zero) }
    val currentBox by rememberUpdatedState(box)
    val currentOnChange by rememberUpdatedState(onChange)
    fun updateBox() {
        val draggedEdges = draggedEdges ?: return
        val minSize = with(density) { 24.dp.toPx() } / scale
        val moved = (finger + Offset(0f, scroll.value.toFloat()) - draggedEdges.start) / scale
        val from = draggedEdges.from
        currentOnChange(Rect(
            if (draggedEdges.left) (from.left + moved.x).coerceIn(0f, max(from.right - minSize, 0f)) else from.left,
            if (draggedEdges.top) (from.top + moved.y).coerceIn(0f, max(from.bottom - minSize, 0f)) else from.top,
            if (draggedEdges.right) (from.right + moved.x).coerceIn(min(from.left + minSize, canvas.width), canvas.width) else from.right,
            if (draggedEdges.bottom) (from.bottom + moved.y).coerceIn(min(from.top + minSize, canvas.height), canvas.height) else from.bottom,
        ))
    }
    // Scrolls when an edge is dragged to the top or bottom, as the box can be taller than the screen.
    LaunchedEffect(draggedEdges) {
        if (draggedEdges?.top != true && draggedEdges?.bottom != true) return@LaunchedEffect
        var last = withFrameNanos { it }
        while (true) {
            val time = withFrameNanos { it }
            val y = finger.y + above + centering
            val edge = with(density) { 30.dp.toPx() }
            val step = min(y - above - edge, 0f) + max(y - (screen.height - below - edge), 0f)
            if (step != 0f && scroll.scrollBy(step * 6 * (time - last) / 1e9f) != 0f) updateBox()
            last = time
        }
    }
    Column(Modifier.fillMaxSize().verticalScroll(scroll), horizontalAlignment = Alignment.CenterHorizontally) {
        fun dp(pixels: Float): Dp = with(density) { pixels.toDp() }
        Spacer(Modifier.height(dp(above + centering)))
        Box(Modifier.size(dp(size.width), dp(size.height)).pointerInput(canvas, scale) {
            awaitEachGesture {
                val down = awaitFirstDown()
                val edges = edgesNear(Rect(currentBox.left * scale, currentBox.top * scale, currentBox.right * scale, currentBox.bottom * scale), down.position, currentBox, 28.dp.toPx(), onlyMovesTop)
                if (!edges.isAny) return@awaitEachGesture
                down.consume()
                finger = down.position - Offset(0f, scroll.value.toFloat())
                draggedEdges = edges
                try {
                    while (true) {
                        val change = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                        change.consume()
                        if (!change.pressed) break
                        finger = change.position - Offset(0f, scroll.value.toFloat())
                        updateBox()
                    }
                } finally { draggedEdges = null }
            }
        }) {
            for ((page, rect) in pages) Box(Modifier.offset(dp(rect.left * scale), dp(rect.top * scale)).size(dp(rect.width * scale), dp(rect.height * scale))) { SlicedImage(page) }
            Canvas(Modifier.fillMaxSize()) { drawCropBox(Rect(box.left * scale, box.top * scale, box.right * scale, box.bottom * scale)) }
        }
        Spacer(Modifier.height(dp(below + centering)))
    }
}

/** The edges near a finger. */
private fun edgesNear(rect: Rect, at: Offset, box: Rect, tolerance: Float, onlyMovesTop: Boolean): DraggedEdges {
    if (onlyMovesTop) return DraggedEdges(false, abs(at.y - rect.top) <= tolerance, false, false, box, at)
    /** -1 for the low edge, 1 for the high edge, 0 for none. In a small box, the closer edge. */
    fun near(low: Float, high: Float, value: Float): Int {
        val a = abs(value - low)
        val b = abs(value - high)
        return if (min(a, b) > tolerance || value > low && value < high && min(a, b) > max((high - low) / 3, tolerance * 0.3f)) 0 else if (a < b) -1 else 1
    }
    val isNear = rect.inflate(tolerance).contains(at)
    val across = if (isNear) near(rect.left, rect.right, at.x) else 0
    val down = if (isNear) near(rect.top, rect.bottom, at.y) else 0
    return DraggedEdges(across < 0, down < 0, across > 0, down > 0, box, at)
}

private fun DrawScope.drawCropBox(rect: Rect) {
    val shade = if (isEink) Color.Transparent else Color.Black.copy(alpha = 0.6f)
    drawRect(shade, size = Size(size.width, rect.top))
    drawRect(shade, Offset(0f, rect.bottom), Size(size.width, size.height - rect.bottom))
    drawRect(shade, Offset(0f, rect.top), Size(rect.left, rect.height))
    drawRect(shade, Offset(rect.right, rect.top), Size(size.width - rect.right, rect.height))
    val inner = rect.deflate(2.5.dp.toPx())
    val markLength = min(22.dp.toPx(), min(inner.width, inner.height) / 3)
    // With a shadow, to be visible on white pages, too.
    for ((color, wider) in listOf(Color.Black.faded(0.35f) to 2.dp.toPx(), Color.White to 0f)) {
        drawRect(color, rect.topLeft, rect.size, style = Stroke(1.5.dp.toPx() + wider))
        for ((corner, h, v) in listOf(Triple(inner.topLeft, 1, 1), Triple(inner.topRight, -1, 1), Triple(inner.bottomLeft, 1, -1), Triple(inner.bottomRight, -1, -1))) {
            drawLine(color, corner, corner + Offset(h * markLength, 0f), 5.dp.toPx() + wider, StrokeCap.Round)
            drawLine(color, corner, corner + Offset(0f, v * markLength), 5.dp.toPx() + wider, StrokeCap.Round)
        }
    }
}
