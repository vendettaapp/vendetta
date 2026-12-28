package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalDensity
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.spreadPanels
import party.cleo.vendetta.core.PlacedPage
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.rememberZoom

/** A page that can be zoomed, or two next to each other. */
// parity: reader.fit
@Composable
fun SpreadView(spread: Spread.Pages, state: PagedReaderState, viewport: Size, isShown: Boolean, /** When turning back, a page starts at its end. */ startsAtEnd: Boolean) {
    val model = state.model
    val zoom = rememberZoom()
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    // From left to right.
    val pages = if (isMirrored) spread.pages.reversed() else spread.pages
    val layout = remember(viewport, pages.map { it.page.heightRatio(it.region) }, model.options) { pages.layOut(viewport, model.options) }
    val height = layout.height.toFloat()
    val widths = pages.map { (height / it.page.heightRatio(it.region)).roundToInt() }
    val side = if (isMirrored != startsAtEnd) 1f else 0f
    // parity: reader.panels
    val panels = remember(spread, pages.map { it.page.panels }, widths, height, viewport, isMirrored) { spread.panels(widths, height, viewport, isMirrored) }
    val keepsZoom = model.options.keepsZoom
    remember(viewport, layout, widths, side, panels, keepsZoom) {
        zoom.layOut(viewport, Size(widths.sum().toFloat(), height.roundToInt().toFloat()), Offset(side, if (startsAtEnd) 1f else 0f),
            layout.doubleTapZoom.toFloat(), layout.showsHalves, state.lastZoom.takeIf { keepsZoom })
        zoom.setPanels(panels, startsAtEnd, isMirrored)
    }
    // parity: reader.keep-zoom
    LaunchedEffect(isShown, keepsZoom, if (isShown) null else state.lastZoom) { if (!isShown) zoom.reset(state.lastZoom.takeIf { keepsZoom }) }
    LaunchedEffect(isShown, keepsZoom) {
        if (isShown && keepsZoom) snapshotFlow { zoom.zoomToSave }.collectLatest { newZoom ->
            // Skips the steps of an animation.
            delay(100)
            newZoom?.let { state.lastZoom = it }
        }
    }
    DisposableEffect(spread) {
        state.zooms[spread] = zoom
        onDispose { state.zooms.remove(spread) }
    }
    val density = LocalDensity.current
    ZoomFrame(zoom, Modifier.fillMaxSize()) {
        Row {
            pages.forEachIndexed { index, spreadPage -> PageView(spreadPage.page, model, Modifier.width(with(density) { widths[index].toDp() }).fillMaxHeight(), spreadPage.region) { widths[index] * zoom.scale } }
        }
    }
}

/** The panels of all pages in reading order. Empty if panels aren't shown one by one. */
private fun Spread.Pages.panels(widths: List<Int>, height: Float, viewport: Size, isMirrored: Boolean): List<Rect> {
    // Most pages have no panels, so this saves a call to the core.
    if (pages.all { it.page.panels.isEmpty() }) return emptyList()
    val placedPages = (if (isMirrored) pages.reversed() else pages).mapIndexed { index, spreadPage -> PlacedPage(spreadPage.region, widths.take(index).sum().toDouble(), widths[index].toDouble(), spreadPage.page.panels) }
    return spreadPanels(placedPages, height.toDouble(), viewport.width.toDouble(), viewport.height.toDouble(), isMirrored).map { Rect(it.left.toFloat(), it.top.toFloat(), it.right.toFloat(), it.bottom.toFloat()) }
}
