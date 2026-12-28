package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.components.text

/** Slides up over part of the screen. The content gets a way to close it, the only one if it [preventsDismissal]. [isHalf] leaves the upper half in view until it is pulled up. */
// parity: app.solid-sheets
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(onClosed: () -> Unit, isHalf: Boolean = false, preventsDismissal: Boolean = false, /** Of the sheet itself. */ opacity: () -> Float = { 1f }, content: @Composable ColumnScope.(close: () -> Unit) -> Unit) = Themed(palette.onSheet) {
    val stays by rememberUpdatedState(preventsDismissal)
    var isClosing by remember { mutableStateOf(false) }
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = !isHalf) { it != SheetValue.Hidden || isClosing || !stays }
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onClosed, sheetState = state, containerColor = palette.background.faded(opacity()), contentColor = palette.text, scrimColor = if (isHalf || isEink) Color.Transparent else BottomSheetDefaults.ScrimColor,
        dragHandle = { Box(Modifier.fillMaxWidth().graphicsLayer { alpha = opacity() }.sheetEdge(), Alignment.Center) { BottomSheetDefaults.DragHandle() } }) {
        TouchIndicators.ShowInDialog()
        content {
            isClosing = true
            scope.launch { state.hide() }.invokeOnCompletion { onClosed() }
        }
    }
}

/** The title of a sheet, between its buttons, or below them where they leave it no room. */
@Composable
fun SheetBar(title: String, leading: @Composable () -> Unit = {}, trailing: @Composable () -> Unit = {}) = LimitTextScale {
    Layout(listOf(leading, trailing, { Text(title, Modifier.semantics { heading() }, style = Fonts.headline, maxLines = 1, overflow = TextOverflow.Ellipsis) }), Modifier.fillMaxWidth().padding(horizontal = 4.dp)) { (first, last, name), room ->
        val free = room.copy(minWidth = 0, minHeight = 0)
        val left = first.firstOrNull()?.measure(free)
        val right = last.firstOrNull()?.measure(free)
        val gap = 8.dp.roundToPx()
        val from = (left?.width ?: 0) + gap
        val until = room.maxWidth - (right?.width ?: 0) - gap
        val wanted = name.first().maxIntrinsicWidth(Constraints.Infinity)
        val isBelow = wanted > until - from && until - from < 120.dp.roundToPx()
        val words = name.first().measure(Constraints(maxWidth = (if (isBelow) room.maxWidth - 2 * gap else until - from).coerceAtLeast(0)))
        val height = maxOf(48.dp.roundToPx(), left?.height ?: 0, right?.height ?: 0)
        val below = if (isBelow) words.height + gap else 0
        layout(room.maxWidth, height + below) {
            left?.placeRelative(0, (height - left.height) / 2)
            right?.placeRelative(room.maxWidth - right.width, (height - right.height) / 2)
            // In the middle of the sheet, as far as the buttons let it.
            val middle = (room.maxWidth - words.width) / 2
            words.placeRelative(if (isBelow) middle else middle.coerceIn(from, until - words.width), if (isBelow) height else (height - words.height) / 2)
        }
    }
}
