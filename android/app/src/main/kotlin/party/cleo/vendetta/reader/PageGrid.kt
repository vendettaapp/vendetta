package party.cleo.vendetta.reader

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.BottomBarButton
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.SelectionMark
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.page
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.rememberSharing
import party.cleo.vendetta.design.semibold

/** The row of thumbnails above the slider. Scrolling it moves through the chapter. */
// parity: reader.scrub
@Composable
fun ThumbnailStrip(model: ReaderModel, currentPage: Int) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val slotWidth = 56.dp
    val pages = model.current.pages
    val list = remember(model.current) { LazyListState(currentPage) }
    val scope = rememberCoroutineScope()
    /** Whether the user scrolls the row, and not the slider. */
    var isUserScrolling by remember(list) { mutableStateOf(false) }
    val centeredPage by remember(list) {
        derivedStateOf {
            val center = list.layoutInfo.run { (viewportStartOffset + viewportEndOffset) / 2 }
            list.layoutInfo.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - center) }?.index
        }
    }
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) isUserScrolling = true } }
    LaunchedEffect(list) { snapshotFlow { centeredPage.takeIf { isUserScrolling } }.collect { if (it != null) model.scrubTo(it) } }
    LaunchedEffect(list, currentPage) {
        // The page changes a moment after the row, so the row would jump back.
        if (isUserScrolling && list.isScrollInProgress || centeredPage == currentPage) return@LaunchedEffect
        isUserScrolling = false
        list.scrollToItem(currentPage)
    }
    LazyRow(
        Modifier.fillMaxWidth(), list, PaddingValues(horizontal = (maxWidth - slotWidth) / 2), horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.Bottom, flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Center),
    ) {
        items(pages, { it.index }) { page ->
            val isCurrent = page.index == (centeredPage.takeIf { isUserScrolling } ?: currentPage)
            val width by animateDpAsState(if (isCurrent) 68.dp else 48.dp)
            Column(
                Modifier.width(slotWidth).zIndex(if (isCurrent) 1f else 0f).pressable {
                    isUserScrolling = false
                    model.scrubTo(page.index)
                    scope.launch { list.animateScrollToItem(page.index) }
                }.semantics(mergeDescendants = true) {
                    contentDescription = T.reader.page(page.index + 1)
                    if (isCurrent) selected = true
                },
                Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
            ) {
                Thumbnail(model, page, isCurrent, Modifier.requiredWidth(width), isSmall = true)
                Text(
                    "${page.index + 1}", Modifier.wrapContentWidth(unbounded = true).clearAndSetSemantics {},
                    style = (if (isCurrent) Fonts.caption.semibold else Fonts.caption2).digits.copy(textDirection = TextDirection.Ltr), maxLines = 1,
                )
            }
        }
    }
}

/** Shows thumbnails of all pages. Hidden pages are faint and can be shown again. */
// parity: reader.slider, reader.hide-here, reader.share-pages
@Composable
fun PageGridSheet(model: ReaderModel, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    val chapter = model.current
    val shown = chapter.pages.toSet()
    val sharing = rememberSharing()
    /** The source indices of the selected pages. Null if nothing is being selected. */
    var selectedPages by remember(chapter) { mutableStateOf<Set<Int>?>(null) }
    /** Loads the pages before they are shared. */
    var loadTask by remember { mutableStateOf<Job?>(null) }
    var loadedCount by remember { mutableIntStateOf(0) }
    DisposableEffect(Unit) { onDispose { loadTask?.cancel() } }
    val endSelection = {
        loadTask?.cancel()
        selectedPages = null
    }
    val loadPicture: suspend (ReaderPage) -> SharedImage = { page -> SharedImage(model.loader.originalData(page), model.fileName(page), model.item.title).also { loadedCount += 1 } }
    // Loads the pages first, so that they are ready when the system asks where to save them.
    fun loadThen(action: suspend () -> Unit) {
        loadedCount = 0
        loadTask = model.app.scope.launch { sharing.error = failure(action) }.also { job -> job.invokeOnCompletion { if (loadTask === job) loadTask = null } }
    }

    SheetBar(T.reader.pages, leading = { if (selectedPages == null) BarTextButton(T.library.select) { selectedPages = emptySet() } }, trailing = { BarTextButton(T.common.done) { if (selectedPages == null) close() else endSelection() } })
    LazyVerticalGrid(
        GridCells.Adaptive(100.dp), Modifier.weight(1f, fill = false), rememberLazyGridState(model.sourceIndex(model.page)), PaddingValues(16.dp, 8.dp, 16.dp, 24.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        items(chapter.allPages, { it.sourceIndex }) { page ->
            val isShown = page in shown
            val isCurrent = isShown && page.index == model.page
            LongPressMenu(enabled = selectedPages == null, menu = {
                if (isShown) Item(T.reader.hideOnlyHere, R.drawable.ic_scan_delete) { model.skipPages(listOf(page)) }
                else Item(T.reader.showAgain, R.drawable.ic_visibility) { model.restorePages(listOf(page)) }
            }) { hold ->
                Column(
                    Modifier.combinedClickable(enabled = loadTask == null, onLongClick = hold) {
                        val selection = selectedPages
                        if (selection != null) selectedPages = if (page.sourceIndex in selection) selection - page.sourceIndex else selection + page.sourceIndex else if (isShown) {
                            close()
                            model.scrubTo(page.index)
                        } else hold?.invoke()
                    }.semantics(mergeDescendants = true) {
                        contentDescription = if (isShown) T.reader.page(page.index + 1) else T.reader.hiddenPage
                        if (isCurrent && selectedPages == null) selected = true
                    },
                    Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
                ) {
                    Box {
                        Thumbnail(model, page, isCurrent, Modifier.fillMaxWidth().faded(if (isShown) 1f else 0.35f))
                        if (!isShown) Symbol(R.drawable.ic_visibility_off, null, Modifier.align(Alignment.Center))
                        selectedPages?.let { SelectionMark(page.sourceIndex in it) }
                    }
                    Text(if (isShown) "${page.index + 1}" else "", Modifier.clearAndSetSemantics {}, style = Fonts.caption.digits, fontWeight = if (isCurrent) FontWeight.Bold else null)
                }
            }
        }
    }
    val pages = selectedPages?.let { selection -> chapter.allPages.filter { it.sourceIndex in selection } } ?: return@Sheet
    BottomBar {
        val cell = Modifier.weight(1f)
        if (loadTask != null) {
            Row(Modifier.weight(2f).heightIn(min = 52.dp), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                CircularProgressIndicator(Modifier.size(20.dp), palette.text, 2.dp)
                Text("$loadedCount / ${pages.size}", style = Fonts.subheadline.digits.copy(textDirection = TextDirection.Ltr))
            }
            BottomBarButton(T.common.cancel, R.drawable.ic_close, true, cell) { loadTask?.cancel() }
            return@BottomBar
        }
        BottomBarButton(T.readerButton.share, R.drawable.ic_share, pages.isNotEmpty(), cell) { loadThen { sharing.share(pages, loadPicture) } }
        BottomBarButton(T.common.save, R.drawable.ic_download, pages.isNotEmpty(), cell) { loadThen { sharing.save(pages, loadPicture) } }
        if (pages.isNotEmpty() && pages.none { it in shown }) BottomBarButton(T.reader.showAgain, R.drawable.ic_visibility, true, cell) {
            model.restorePages(pages)
            endSelection()
        } else BottomBarButton(T.reader.hideOnlyHere, R.drawable.ic_scan_delete, pages.isNotEmpty(), cell) {
            model.skipPages(pages.filter { it in shown })
            endSelection()
        }
    }
}

@Composable
private fun Thumbnail(model: ReaderModel, page: ReaderPage, isCurrent: Boolean, modifier: Modifier = Modifier.fillMaxWidth(), isSmall: Boolean = false) {
    val shape = RoundedCornerShape(6.dp)
    // A tall page would shrink to a line otherwise.
    val pixels = if (isSmall && (page.heightRatio ?: 0f) < 3) 300 else 900
    val image by produceState(model.loader.cachedThumbnail(page, pixels), page) {
        // Skips thumbnails that only scroll past.
        if (value == null && isSmall) delay(250)
        while (value == null) {
            try {
                if (failure { value = model.loader.thumbnail(page, pixels) } != null) return@produceState
            } catch (_: CancellationException) {
                currentCoroutineContext().ensureActive()
                delay(300)
            }
        }
    }
    val frameColor = palette.text
    // Around the page and not on it, as a white frame would be invisible on a white page.
    val frame = if (isCurrent) Modifier.drawBehind {
        val gap = 3.dp.toPx()
        drawRoundRect(frameColor, Offset(-gap, -gap), Size(size.width + 2 * gap, size.height + 2 * gap), CornerRadius(9.dp.toPx()), Stroke((if (isEink) 4.dp else 2.dp).toPx()))
    } else Modifier.edged(shape)
    Box(modifier.aspectRatio(0.7f).then(frame).clip(shape).background(palette.fill)) {
        image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}
