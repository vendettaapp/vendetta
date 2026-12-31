package party.cleo.vendetta.reader

import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.OpenedChapter
import party.cleo.vendetta.core.ReadingPosition
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink
import party.cleo.vendetta.core.matchingPosition
import party.cleo.vendetta.design.BehindPicture
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.isShortScreen
import party.cleo.vendetta.design.rememberZoom
import party.cleo.vendetta.design.scrollsIntoView
import party.cleo.vendetta.design.semibold

/** One page of the open chapter at all linked sources, to see which of them has the better pages. */
// parity: reader.compare-sources
@Stable
class SourceComparison(private val model: ReaderModel, page: ReaderPage, link: SourceLink) {
    val links = model.links
    var selected by mutableStateOf(link)
        private set
    /** Counted in the pages of the source that was visible when the user last turned a page. So switching back and forth never moves it. */
    private var position by mutableStateOf(ReadingPosition(page.sourceIndex.toUInt(), model.current.sourcePageCount.toUInt(), model.visibleCenter(page)))
    /** Only of sources that were selected, as each costs requests. The reader keeps its own state in its pages. */
    private var pages by mutableStateOf(mapOf(link to model.current.allPages.map { it.copy() }))
    /** The current page of these sources, so that switching between them is instant. */
    var images by mutableStateOf(emptyMap<SourceLink, Bitmap>())
        private set
    var errors by mutableStateOf(emptyMap<SourceLink, CoreException>())
        private set
    /** The chapter at sources where it isn't clear which one it is, until the user picks it. */
    var unmatchedChapters by mutableStateOf(emptyMap<SourceLink, ReaderChapter>())
        private set

    val chapter = model.current.chapter
    private val group = model.current.sourceChapter?.group
    private val loader = PageLoader()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val tasks = mutableMapOf<SourceLink, Job>()

    init { load(link) }

    /** The position in the pages of the selected source. Null before they are known. */
    val selectedPosition get() = pages[selected]?.let { matchingPosition(position, it.size.toUInt()) }

    fun select(link: SourceLink) {
        selected = link
        load(link)
    }
    fun canTurn(step: Int) = selectedPosition?.let { it.page.toInt() + step in 0 until it.pageCount.toInt() } == true
    fun turn(step: Int) {
        val now = selectedPosition?.takeIf { canTurn(step) } ?: return
        position = ReadingPosition((now.page.toInt() + step).toUInt(), now.pageCount, 0.5)
        images = emptyMap()
        // They were about the last page, unless the chapter itself couldn't be opened.
        errors = errors.filterKeys { it !in pages }
        load(selected)
    }
    fun retry() {
        loader.retryAll()
        errors = errors - selected
        load(selected)
    }
    /** Saves which chapter of the source it is, and loads its page. The open chapter stays. */
    fun match(picked: SourceChapter, link: SourceLink) {
        unmatchedChapters = unmatchedChapters - link
        try { model.app.core.chooseSourceChapter(model.tracker, model.item.id, link, chapter, picked) } catch (e: CoreException) {
            errors = errors + (link to e)
            return
        }
        load(link)
    }
    fun close() {
        scope.cancel()
        loader.close(pages.values.flatten())
    }

    private fun load(link: SourceLink) {
        if (tasks[link]?.isActive == true || link in images || link in errors || link in unmatchedChapters) return
        tasks[link] = scope.launch { failure { loadImage(link) }?.let { errors = errors + (link to it) } }
    }
    private suspend fun loadImage(link: SourceLink) {
        if (link !in pages) {
            when (val result = model.app.runInBackground { openChapterToCompare(model.tracker, model.item.id, chapter, link, group) }) {
                is OpenedChapter.Found -> pages = pages + (link to result.pages.mapIndexed { index, page -> ReaderPage(chapter.id, index, page) })
                is OpenedChapter.Partial -> pages = pages + (link to result.files.mapIndexed { index, file -> ReaderPage(chapter.id, index, file) })
                is OpenedChapter.Unmatched -> {
                    val unmatched = ReaderChapter(chapter)
                    unmatched.link = link
                    unmatched.lookup = result.lookup
                    unmatched.state = ReaderChapter.State.Unmatched
                    unmatchedChapters = unmatchedChapters + (link to unmatched)
                }
            }
        }
        val pages = pages[link]?.ifEmpty { null } ?: return
        // The user may turn the page meanwhile.
        while (link !in images) {
            val shown = position
            val place = matchingPosition(shown, pages.size.toUInt())
            try {
                val image = loader.visibleCrop(pages[place.page.toInt()], place.pageOffset)
                if (shown == position) images = images + (link to image)
            } catch (e: Exception) {
                if (e is CancellationException || shown == position) throw e
            }
        }
    }
}

/** Whether there is another source to compare the open page with. */
val ReaderModel.canCompareSources get() = links.size > 1 && current.isReady && page in current.pages.indices && current.link in links
fun ReaderModel.compareSources() {
    val link = current.link
    if (!canCompareSources || link == null) return
    isAutomatic = false
    scheduleAutomaticStop()
    comparison = SourceComparison(this, current.pages[page], link)
}

/** Shows the same page of one source after the other. The zoom and the visible part stay. */
@Composable
fun SourceComparisonScreen(model: ReaderModel, comparison: SourceComparison) {
    fun close() { model.comparison = null }
    BackHandler(onBack = ::close)
    DisposableEffect(comparison) { onDispose(comparison::close) }
    val selected = comparison.selected
    val position = comparison.selectedPosition
    val pageText = position?.let { T.library.pageOf(it.page + 1u, it.pageCount) }
    val image = comparison.images[selected]
    val isShort = isShortScreen
    val sources = @Composable { modifier: Modifier, margin: Dp ->
        Row(modifier.horizontalScroll(rememberScrollState()).padding(horizontal = margin), Arrangement.spacedBy(8.dp)) {
            comparison.links.forEach { link ->
                Pill(link.sourceName, Modifier.scrollsIntoView(link == selected).semantics { this.selected = link == comparison.selected }, prominent = link == selected) { comparison.select(link) }
            }
        }
    }
    val buttons = @Composable { modifier: Modifier ->
        Row(modifier, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            RoundButton(T.inputAction.back, R.drawable.ic_chevron_right, comparison.canTurn(-1), isMirrored = true) { comparison.turn(-1) }
            Pill(T.reader.readWithThisSource, Modifier.weight(1f), enabled = position != null && selected != model.current.link, height = 48.dp) {
                close()
                model.switchSource(selected, position)
            }
            RoundButton(T.inputAction.forward, R.drawable.ic_chevron_right, comparison.canTurn(1)) { comparison.turn(1) }
        }
    }
    // Nothing stands on the page, or its lower part could not be compared. Where there is little height, all buttons are in one row.
    Column(Modifier.fillMaxSize().background(BehindPicture).safeDrawingPadding().padding(vertical = 8.dp), Arrangement.spacedBy(12.dp)) {
        // In the same place as in the reader.
        Row(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            RoundButton(T.common.cancel, R.drawable.ic_close, onClick = ::close)
            if (isShort) sources(Modifier.weight(1f), 0.dp)
            Box(if (isShort) Modifier else Modifier.weight(1f), Alignment.Center) {
                if (pageText != null) Box(Modifier.background(ControlBackground, CircleShape).edged(CircleShape).heightIn(min = 44.dp).padding(horizontal = Sizes.margin), Alignment.Center) {
                    Text(pageText, style = Fonts.subheadline.semibold, color = OnPicture)
                }
            }
            if (isShort) buttons(Modifier.weight(1f)) else Spacer(Modifier.width(44.dp))
        }
        BoxWithConstraints(Modifier.fillMaxWidth().weight(1f), Alignment.Center) {
            val zoom = rememberZoom()
            val frame = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
            remember(frame) { zoom.layOut(frame, frame) }
            ZoomFrame(zoom, Modifier.fillMaxSize().pointerInput(zoom) { detectTapGestures(onDoubleTap = zoom::toggle) }) {
                if (image != null) Image(remember(image) { image.asImageBitmap() }, pageText, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
            }
            val error = comparison.errors[selected]
            val unmatched = comparison.unmatchedChapters[selected]
            if (error != null) ErrorView(error) { comparison.retry() }
            else if (unmatched != null) UnmatchedChapterView(model, unmatched)
            else if (image == null) Spinner()
        }
        if (!isShort) {
            sources(Modifier.fillMaxWidth(), Sizes.margin)
            buttons(Modifier.padding(horizontal = Sizes.margin))
        }
    }
}
