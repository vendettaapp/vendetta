package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalDensity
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
fun SpreadView(spread: Spread.Pages, state: PagedReaderState, window: ReaderWindow, isShown: Boolean, /** When turning back, a page starts at its end. */ startsAtEnd: Boolean) {
    val model = state.model
    val zoom = rememberZoom()
    val isMirrored = model.mode == ReaderMode.RIGHT_TO_LEFT
    // From left to right.
    val pages = if (isMirrored) spread.pages.reversed() else spread.pages
    val places = remember(window, pages.map { it.page.heightRatio(it.region) to it.page.widePageChoice }, model.options) { pages.layOut(window, model.options) }
    val layout = places.layout
    val viewport = places.frame
    val side = if (isMirrored != startsAtEnd) 1f else 0f
    // parity: reader.panels
    val panels = remember(spread, pages.map { it.page.panels }, places, isMirrored) { spread.panels(places, isMirrored) }
    val keepsZoom = model.options.keepsZoom
    remember(places, side, panels, keepsZoom) {
        zoom.layOut(viewport, places.size, Offset(side, if (startsAtEnd) 1f else 0f),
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
    DisposableEffect(spread, places) {
        state.places[spread] = places
        onDispose { state.places.remove(spread, places) }
    }
    val density = LocalDensity.current
    val area = with(density) { Modifier.offset(places.corner.x.toDp(), places.corner.y.toDp()).size(viewport.width.toDp(), viewport.height.toDp()) }
    Box(Modifier.fillMaxSize()) {
        ZoomFrame(zoom, area) {
            Row {
                pages.forEachIndexed { index, spreadPage ->
                    // Pages only leave a gap where the screen folds.
                    val gap = places.lefts[index] - if (index == 0) 0 else places.lefts[index - 1] + places.widths[index - 1]
                    val place = with(density) { Modifier.padding(start = gap.coerceAtLeast(0).toDp()).width(places.widths[index].toDp()) }
                    PageView(spreadPage.page, model, place.fillMaxHeight(), spreadPage.region, neighbor = pages.firstOrNull { it.page !== spreadPage.page }?.page) { places.widths[index] * zoom.scale }
                }
            }
        }
    }
}

/** The panels of all pages in reading order. Empty if panels aren't shown one by one. */
private fun Spread.Pages.panels(places: SpreadPlaces, isMirrored: Boolean): List<Rect> {
    // Most pages have no panels, so this saves a call to the core.
    if (pages.all { it.page.panels.isEmpty() }) return emptyList()
    val placedPages = (if (isMirrored) pages.reversed() else pages).mapIndexed { index, spreadPage -> PlacedPage(spreadPage.region, places.lefts[index].toDouble(), places.widths[index].toDouble(), spreadPage.page.panels) }
    return spreadPanels(placedPages, places.layout.height, places.frame.width.toDouble(), places.frame.height.toDouble(), isMirrored).map { Rect(it.left.toFloat(), it.top.toFloat(), it.right.toFloat(), it.bottom.toFloat()) }
}
