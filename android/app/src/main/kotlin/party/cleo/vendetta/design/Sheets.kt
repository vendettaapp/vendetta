package party.cleo.vendetta.design

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusTarget
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.first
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
    // Its round corners would run through the clock and the battery otherwise.
    val hasRoomBeside = !isEink && LocalConfiguration.current.screenWidthDp.dp > BottomSheetDefaults.SheetMaxWidth
    val nearTop = with(LocalDensity.current) { 12.dp.toPx() }
    // Until it is there, the page behind it decides which color can be read. There is no offset before it was measured.
    val isBehindStatusBar by remember(state, hasRoomBeside, nearTop) { derivedStateOf { !hasRoomBeside && runCatching { state.requireOffset() < nearTop }.getOrDefault(false) } }
    ModalBottomSheet(onClosed, if (hasRoomBeside) Modifier.statusBarsPadding() else Modifier, sheetState = state,
        // Nothing darkens the page there, so what stuck out at both sides would look like a part of the sheet.
        sheetMaxWidth = if (isEink) Dp.Unspecified else BottomSheetDefaults.SheetMaxWidth, containerColor = palette.background.faded(opacity()), contentColor = palette.text, scrimColor = if (isHalf || isEink) Color.Transparent else BottomSheetDefaults.ScrimColor,
        properties = ModalBottomSheetProperties(isAppearanceLightStatusBars = !(if (isBehindStatusBar) palette.isDark else isStatusBarDark), isAppearanceLightNavigationBars = !palette.isDark),
        dragHandle = { Box(Modifier.fillMaxWidth().graphicsLayer { alpha = opacity() }.sheetEdge(), Alignment.Center) { BottomSheetDefaults.DragHandle() } }) {
        TouchIndicators.ShowInDialog()
        FirstFocus()
        UndoableSheet(isClosing, opacity) {
            content {
                isClosing = true
                scope.launch { state.hide() }.invokeOnCompletion { onClosed() }
            }
        }
    }
}

/**
 * Before Android 9, the system focuses the first element of a new window that can be focused. With touch, only text fields can, so the keyboard
 * would open together with a sheet that has one. This invisible element is above them and gets the focus instead, until something else asks
 * for it. An element without a height wouldn't get it, and the drag handle shows its name while it has the focus.
 *
 * A field that asks for the focus on purpose does so before the window can have a keyboard, and the system forgets that. So it is asked for again.
 */
@Composable
private fun FirstFocus() {
    if (Build.VERSION.SDK_INT >= 28) return
    val input = LocalInputModeManager.current
    val window = LocalWindowInfo.current
    val keyboard = LocalSoftwareKeyboardController.current
    var hasFocus by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        snapshotFlow { window.isWindowFocused && !hasFocus }.first { it }
        if (input.inputMode == InputMode.Touch) keyboard?.show()
    }
    Spacer(
        Modifier.fillMaxWidth().height(1.dp).onFocusChanged { hasFocus = it.isFocused }
            .focusProperties { canFocus = input.inputMode == InputMode.Touch }.focusTarget(),
    )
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
