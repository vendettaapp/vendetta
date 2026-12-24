package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.components.text

/** Slides up over part of the screen. The content gets a way to close it, the only one while it [isHeld]. [isHalf] leaves the upper half in view until it is pulled up. */
// parity: app.solid-sheets
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(onClosed: () -> Unit, isHalf: Boolean = false, isHeld: Boolean = false, content: @Composable ColumnScope.(close: () -> Unit) -> Unit) = Themed(palette.onSheet) {
    val stays by rememberUpdatedState(isHeld)
    var isClosing by remember { mutableStateOf(false) }
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = !isHalf) { it != SheetValue.Hidden || isClosing || !stays }
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onClosed, sheetState = state, containerColor = palette.background, contentColor = palette.text, scrimColor = if (isHalf) Color.Transparent else BottomSheetDefaults.ScrimColor) {
        content {
            isClosing = true
            scope.launch { state.hide() }.invokeOnCompletion { onClosed() }
        }
    }
}

/** The title of a sheet, between its buttons. */
@Composable
fun SheetBar(title: String, leading: @Composable () -> Unit = {}, trailing: @Composable () -> Unit = {}) {
    Box(Modifier.fillMaxWidth().padding(horizontal = 4.dp).heightIn(min = 48.dp), Alignment.Center) {
        Box(Modifier.align(Alignment.CenterStart)) { leading() }
        Text(title, Modifier.padding(horizontal = 88.dp), style = Fonts.headline, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Box(Modifier.align(Alignment.CenterEnd)) { trailing() }
    }
}
