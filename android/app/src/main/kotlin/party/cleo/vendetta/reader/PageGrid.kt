package party.cleo.vendetta.reader

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.page
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** The pages in a row, with the current one in the middle. Moving the row moves the pages. */
// parity: reader.scrub
@Composable
fun PageStrip(model: ReaderModel, shown: Int) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val slot = 56.dp
    val pages = model.current.pages
    val list = remember(model.current) { LazyListState(shown) }
    val scope = rememberCoroutineScope()
    /** Whether a finger set it in motion, and not the slider. */
    var isHeld by remember(list) { mutableStateOf(false) }
    val middle by remember(list) {
        derivedStateOf {
            val room = list.layoutInfo.run { (viewportStartOffset + viewportEndOffset) / 2 }
            list.layoutInfo.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - room) }?.index
        }
    }
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) isHeld = true } }
    LaunchedEffect(list) { snapshotFlow { middle.takeIf { isHeld } }.collect { if (it != null) model.skim(it) } }
    LaunchedEffect(list, shown) {
        // Its own moves come back from the pages a moment later.
        if (isHeld && list.isScrollInProgress || middle == shown) return@LaunchedEffect
        isHeld = false
        list.scrollToItem(shown)
    }
    LazyRow(
        Modifier.fillMaxWidth(), list, PaddingValues(horizontal = (maxWidth - slot) / 2), horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.Bottom, flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Center),
    ) {
        items(pages, { it.index }) { page ->
            val isCurrent = page.index == (middle.takeIf { isHeld } ?: shown)
            val width by animateDpAsState(if (isCurrent) 68.dp else 48.dp)
            Column(
                Modifier.width(slot).zIndex(if (isCurrent) 1f else 0f).pressable {
                    isHeld = false
                    model.skim(page.index)
                    scope.launch { list.animateScrollToItem(page.index) }
                }.semantics(mergeDescendants = true) { contentDescription = T.reader.page(page.index + 1) },
                Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
            ) {
                Thumbnail(model, page, isCurrent, Modifier.requiredWidth(width), isSmall = true)
                Text(
                    if (isCurrent) "${page.index + 1} / ${pages.size}" else "${page.index + 1}", Modifier.wrapContentWidth(unbounded = true).clearAndSetSemantics {},
                    style = (if (isCurrent) Fonts.caption.semibold else Fonts.caption2).digits.copy(textDirection = TextDirection.Ltr), maxLines = 1,
                )
            }
        }
    }
}

/** Every page of the chapter, small. */
@Composable
fun PageSheet(model: ReaderModel, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    SheetBar(T.reader.pages, trailing = { BarButton(T.common.done, onClick = close) })
    LazyVerticalGrid(
        GridCells.Adaptive(100.dp), state = rememberLazyGridState(model.page), contentPadding = PaddingValues(16.dp, 8.dp, 16.dp, 24.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        items(model.current.pages, { it.index }) { page ->
            val isCurrent = page.index == model.page
            Column(
                Modifier.pressable {
                    close()
                    model.skim(page.index)
                }.semantics(mergeDescendants = true) { contentDescription = T.reader.page(page.index + 1) },
                Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
            ) {
                Thumbnail(model, page, isCurrent)
                Text("${page.index + 1}", Modifier.clearAndSetSemantics {}, style = Fonts.caption.digits, fontWeight = if (isCurrent) FontWeight.Bold else null)
            }
        }
    }
}

@Composable
private fun Thumbnail(model: ReaderModel, page: ReaderPage, isCurrent: Boolean, modifier: Modifier = Modifier.fillMaxWidth(), isSmall: Boolean = false) {
    val shape = RoundedCornerShape(6.dp)
    // A long page would shrink to a line, so its height is allowed more.
    val pixels = if (isSmall && (page.shape ?: 0f) < 3) 300 else 900
    val image by produceState(model.store.readyThumbnail(page, pixels), page) {
        // Not for those that only pass by.
        if (value == null && isSmall) delay(250)
        while (value == null) {
            try {
                if (failure { value = model.store.thumbnail(page, pixels) } != null) return@produceState
            } catch (_: CancellationException) {
                currentCoroutineContext().ensureActive()
                delay(300)
            }
        }
    }
    Box(modifier.aspectRatio(0.7f).clip(shape).background(palette.fill).then(if (isCurrent) Modifier.border(2.dp, palette.text, shape) else Modifier)) {
        image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}
