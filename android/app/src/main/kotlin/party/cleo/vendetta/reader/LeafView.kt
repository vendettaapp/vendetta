package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalDensity
import kotlin.math.roundToInt
import party.cleo.vendetta.core.PageStart
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.rememberZoom

/** A page, or two next to each other, that can be zoomed. */
// parity: reader.fit
@Composable
fun LeafView(leaf: Leaf.Pages, state: PagedState, frame: Size, isShown: Boolean, /** Going back, a page starts where reading it ended. */ startsAtEnd: Boolean) {
    val model = state.model
    val zoom = rememberZoom()
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    // From left to right.
    val pieces = if (isMirrored) leaf.pieces.reversed() else leaf.pieces
    val height = pieces.height(frame, model.options)
    val widths = pieces.map { (height / it.page.shape(it.part)).roundToInt() }
    val side = when (model.options.start) {
        PageStart.AUTOMATIC -> if (isMirrored != startsAtEnd) 1f else 0f
        PageStart.LEFT -> 0f
        PageStart.CENTER -> 0.5f
        PageStart.RIGHT -> 1f
    }
    remember(frame, height, widths, side) {
        zoom.place(frame, Size(widths.sum().toFloat(), height.roundToInt().toFloat()), Offset(side, if (startsAtEnd && model.options.start == PageStart.AUTOMATIC) 1f else 0f))
    }
    LaunchedEffect(isShown) { if (!isShown) zoom.reset() }
    DisposableEffect(leaf) {
        state.zooms[leaf] = zoom
        onDispose { state.zooms.remove(leaf) }
    }
    val density = LocalDensity.current
    ZoomFrame(zoom, Modifier.fillMaxSize()) {
        Row {
            pieces.forEachIndexed { index, piece -> PageView(piece.page, model, Modifier.width(with(density) { widths[index].toDp() }).fillMaxHeight(), piece.part) }
        }
    }
}
