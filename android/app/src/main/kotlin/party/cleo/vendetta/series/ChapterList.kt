package party.cleo.vendetta.series

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.util.Locale
import kotlin.math.min
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.CommentsSheet
import party.cleo.vendetta.components.ListStyle
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.placeholderShape
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterLayout
import party.cleo.vendetta.core.ChapterListContent
import party.cleo.vendetta.core.ChapterListItem
import party.cleo.vendetta.core.ChapterSwipe
import party.cleo.vendetta.core.ChapterSwipeAction
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.chapterSwipeAction
import party.cleo.vendetta.core.idsByName
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.SwipeAction
import party.cleo.vendetta.design.SwipeRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.raised
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.settings.AppSettings

/** Lights up, and goes back to how it was. */
@Composable
fun Modifier.highlighted(isOn: Boolean): Modifier {
    val color = palette.link
    val light by animateFloatAsState(if (isOn) 0.25f else 0f, if (isOn) snap() else tween(600))
    return drawBehind { if (light > 0) drawRect(color.faded(light)) }
}

// parity: chapters.joined, chapters.gone, chapters.list, chapters.language, chapters.mark-read
fun LazyListScope.chapters(model: ChapterListModel, look: ListStyle, app: AppModel) {
    val chapters = model.chapters
    val error = model.error
    val listed = model.listed
    if (chapters == null || listed == null) {
        if (error == null) return placeholder(placeholderShape(SeriesLayout.COMPACT), "chapters placeholder", look.copy(showsCovers = false), app)
        // Another language may still load.
        item(CONTROLS_KEY) { ChapterListControls(model, null, null) }
        model.sourceWithoutSeries?.let { item("chapters lost") { LostSeriesNotice(model, it) } }
        return item("chapters error") { ErrorView(error, compact = true) { model.load() } }
    }
    val (view, known) = listed.content to listed.chaptersById
    val selection = model.selection
    item(CONTROLS_KEY) { ChapterListControls(model, view.readableIds.size, view.timeLeft) }
    val source = model.sourceWithoutSeries
    if (source != null) item("chapters lost") { LostSeriesNotice(model, source) }
    else model.missingInSources?.let { item("chapters lack") { MissingInSourcesNotice(model, it.toInt()) } }
    if (view.items.isEmpty()) {
        item("chapters empty") {
            if (chapters.isEmpty()) EmptyView(T.chapters.noChapters, R.drawable.ic_book, T.chapters.nothingIsOutInThis.takeIf { model.languages.size > 1 })
            else if (model.options.chapterFilter == null) EmptyView(view.emptyText, R.drawable.ic_visibility_off, T.chapters.allChaptersAreFromGroups)
            else EmptyView(view.emptyText, R.drawable.ic_filter_list) { Pill(T.chapters.showAll, Modifier.padding(top = 4.dp)) { model.change(model.options.copy(chapterFilter = null)) } }
        }
    }
    if (listed.options.layout == ChapterLayout.GRID) return chapterTiles(model, listed, look)
    itemsIndexed(view.items, { _, row -> ROW_KEY_PREFIX + row.id }, { _, _ -> "chapter" }) { index, row ->
        val chapter = known[row.id] ?: return@itemsIndexed
        Column {
            if (row.missingAboveCount > 0u) MissingChaptersRow(model, row.missingAboveCount.toInt(), listOf(view.items[index - 1].id, row.id))
            row.volumeHeading?.let { VolumeRow(model, it, listed) }
            val swipe = @Composable { swipe: ChapterSwipe -> if (selection == null) swipeAction(model, chapter, row, swipe) else null }
            // parity: chapters.swipe
            SwipeRow(swipe(AppSettings.options.swipeLeft), swipe(AppSettings.options.swipeRight)) {
                LongPressMenu(model.hasMenu(row), modifier = Modifier.highlighted(row.id == model.highlightedChapter), menu = { ChapterMenu(model, chapter, row, listed) }) { hold ->
                    ChapterRow(chapter, row, index, model.downloads[row.id], selection?.let { row.id in it.ids }, hold) { if (selection == null) model.open(chapter, view) else selection.toggle(row.id) }
                }
            }
        }
    }
}

/** What each row asks for as it scrolls in, by all that the answer depends on. There are few of them. */
private val acts = HashMap<List<Any>, ChapterSwipeAction?>()
fun swipeAct(swipe: ChapterSwipe, isRead: Boolean, isBookmarked: Boolean, isDownloadedOrQueued: Boolean, hasSource: Boolean): ChapterSwipeAction? {
    val key = listOf(swipe, isRead, isBookmarked, isDownloadedOrQueued, hasSource)
    if (key !in acts) acts[key] = chapterSwipeAction(swipe, isRead, isBookmarked, isDownloadedOrQueued, hasSource)
    return acts[key]
}

/** For a row that stands for chapters. */
@Composable
fun ChapterSwipeAction.swipeAction(perform: () -> Unit) = when (this) {
    ChapterSwipeAction.READ -> SwipeAction(T.chapters.markAsRead, R.drawable.ic_check, palette.primary, perform)
    ChapterSwipeAction.UNREAD -> SwipeAction(T.chapters.markAsUnread, R.drawable.ic_undo, palette.muted, perform)
    ChapterSwipeAction.BOOKMARK -> SwipeAction(T.chapters.bookmark, R.drawable.ic_bookmark, palette.link, perform)
    ChapterSwipeAction.REMOVE_BOOKMARK -> SwipeAction(T.chapters.removeBookmark, R.drawable.ic_bookmark_remove, palette.muted, perform)
    ChapterSwipeAction.DOWNLOAD -> SwipeAction(T.chapters.downloadIt, R.drawable.ic_download_for_offline, palette.link, perform)
    ChapterSwipeAction.REMOVE_DOWNLOAD -> SwipeAction(T.chapters.removeDownload, R.drawable.ic_delete, palette.destructive, perform)
}

@Composable
private fun swipeAction(model: ChapterListModel, chapter: Chapter, row: ChapterListItem, swipe: ChapterSwipe): SwipeAction? {
    val act = swipeAct(swipe, row.isRead, row.isBookmarked, chapter.id in model.downloads, model.links.isNotEmpty()) ?: return null
    return act.swipeAction {
        when (act) {
            ChapterSwipeAction.READ -> model.markRead(listOf(chapter))
            ChapterSwipeAction.UNREAD -> model.markUnread(listOf(chapter))
            ChapterSwipeAction.BOOKMARK -> model.bookmark(listOf(chapter), true)
            ChapterSwipeAction.REMOVE_BOOKMARK -> model.bookmark(listOf(chapter), false)
            ChapterSwipeAction.DOWNLOAD -> model.download(listOf(chapter))
            ChapterSwipeAction.REMOVE_DOWNLOAD -> model.removeDownload(chapter)
        }
    }
}

/** Floats over a long list of chapters, once its beginning is above the screen. */
// parity: chapters.jump
@Composable
fun ContinuePointButton(model: ChapterListModel, view: ChapterListContent, list: LazyListState, modifier: Modifier) {
    if (view.jumps.isEmpty()) return
    val isDeep by remember { derivedStateOf { list.layoutInfo.visibleItemsInfo.firstOrNull()?.key.let { it is String && it.startsWith(ROW_KEY_PREFIX) } } }
    AnimatedVisibility(isDeep, modifier, fadeIn(), fadeOut()) {
        Menu({
            view.items.firstOrNull()?.let { first -> Item(T.chapters.top, R.drawable.ic_vertical_align_top) { model.scrollTo(first.id, highlights = false) } }
            view.resume?.let { next -> Item(T.chapterOptions.goToWhereYouAre, R.drawable.ic_book) { model.scrollTo(next.id) } }
            Gap()
            view.jumps.forEach { jump -> Item(jump.label) { model.scrollTo(jump.id) } }
        }) { open ->
            Pill(T.chapters.jumpTo, Modifier.raised(6.dp, palette.control).background(palette.background, palette.control), R.drawable.ic_swap_vert, height = 44.dp, onClick = open)
        }
    }
}

// parity: sources.lost-series
@Composable
private fun LostSeriesNotice(model: ChapterListModel, source: String) = Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(bottom = 10.dp)) {
    val perform = LocalActionHandler.current
    Text(T.chapters.sourceLostSeries(source), style = Fonts.footnote, color = palette.muted)
    Text(T.chapters.findAgain, Modifier.pressable { perform.open(Place.Own { LinkSourceScreen(model.tracker, model.item.id, model.titles, model.sources::link) }) }.padding(vertical = 6.dp), style = Fonts.footnote.semibold, color = palette.link)
}

@Composable
private fun MissingInSourcesNotice(model: ChapterListModel, count: Int) = Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(bottom = 10.dp), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
    val perform = LocalActionHandler.current
    Column(Modifier.weight(1f)) {
        Text(T.finding.newerElsewhere(count), style = Fonts.footnote, color = palette.muted)
        Text(T.finding.findAnother, Modifier.pressable { perform.open(Place.Own { LinkSourceScreen(model.tracker, model.item.id, model.titles, model.sources::link) }) }.padding(vertical = 6.dp), style = Fonts.footnote.semibold, color = palette.link)
    }
    BarIconButton(T.common.hide, R.drawable.ic_close) { model.dismissMissingInSources() }
}

// parity: chapters.ignore-gap
@Composable
private fun MissingChaptersRow(model: ChapterListModel, number: Int, between: List<String>) = Column(Modifier.fillMaxWidth().background(palette.fill.faded(0.35f))) {
    Menu({ Item(T.chapters.notMissing, R.drawable.ic_check) { model.ignoreGap(between) } }) { open ->
        Text(
            T.counts.missingChapters(number), Modifier.fillMaxWidth().pressable(enabled = model.selection == null, onClick = open).padding(vertical = 8.dp),
            style = Fonts.caption.semibold, color = palette.muted, textAlign = TextAlign.Center,
        )
    }
    HorizontalLine(Modifier.padding(start = Sizes.margin))
}

@Composable
private fun ChapterListControls(model: ChapterListModel, number: Int?, timeLeft: String?) {
    val options = model.options
    val isSelecting = model.selection != null
    // Without any there is nothing to sort or filter, but another language can have some.
    val hasChapters = !model.chapters.isNullOrEmpty()
    fun unlessSelecting(work: () -> Unit) = work.takeUnless { isSelecting }
    val notes = listOfNotNull(timeLeft, model.expectedRelease.takeIf { number != null }).joinToString(" · ")
    Column(Modifier.fillMaxWidth().faded(if (isSelecting) 0.4f else 1f).padding(horizontal = Sizes.margin).padding(bottom = if (notes.isEmpty()) 6.dp else 10.dp)) { if (hasChapters || model.languages.size > 1) Row(Modifier.fillMaxWidth().heightIn(min = 44.dp), Arrangement.spacedBy(Sizes.chipGap), Alignment.CenterVertically) {
        Text(number?.takeIf { hasChapters }?.let { T.counts.chapters(it) }.orEmpty(), Modifier.weight(1f), style = Fonts.subheadline.semibold, maxLines = 1)
        if (model.languages.size > 1) {
            Menu({
                Choices(idsByName(model.languages.associateWith(::languageName)).map { it to languageName(it) }, model.language) { model.chooseLanguage(it, forAll = false) }
                if (AppSettings.options.chapterLanguage != model.language) {
                    Gap()
                    Item(T.chapters.useForAllSeries) { model.chooseLanguage(model.language, forAll = true) }
                }
            }) { open ->
                ChipBox(onClick = unlessSelecting(open)) {
                    Text(languageName(model.language))
                    Symbol(R.drawable.ic_unfold_more, size = 14.dp)
                }
            }
        }
        if (hasChapters) ChipBox(onClick = unlessSelecting { model.change(options.copy(isOldestFirst = !options.isOldestFirst)) }) {
            Text(if (options.isOldestFirst) T.chapters.oldest else T.chapters.newest)
            Symbol(if (options.isOldestFirst) R.drawable.ic_arrow_upward else R.drawable.ic_arrow_downward, size = 14.dp)
        }
        if (hasChapters) ChipBox(options.chapterFilter != null, onClick = unlessSelecting { model.showsOptions = true }) { Symbol(R.drawable.ic_filter_list, T.chapters.chapterOptions, size = 16.dp) }
    }
        // parity: chapters.expected, chapters.time-left
        if (notes.isNotEmpty()) Text(notes, style = Fonts.caption, color = palette.muted)
    }
}

const val ROW_KEY_PREFIX = "chapter "
private const val CONTROLS_KEY = "chapters controls"
fun languageName(code: String): String = Locale.forLanguageTag(code).getDisplayName(Texts.locale).ifEmpty { code }

/** Loads the chapters, and shows what opens on top of their list. */
@Composable
fun ChapterListEffects(model: ChapterListModel, list: LazyListState, look: ListStyle) {
    val app = app
    val view = model.listed?.content
    model.ObserveUpdates()
    // parity: chapters.go-to
    LaunchedEffect(model.scrollTarget) {
        val wanted = model.scrollTarget ?: return@LaunchedEffect
        // The filter may have left it out.
        val shown = snapshotFlow { model.listed?.takeIf { it.options == model.options }?.lines(look) }.first { it != null }.orEmpty()
        val at = shown.indexOfFirst { line -> line.any { it.id == wanted } }
        // Something of the list is on screen when it is asked for, which says where it starts.
        val places = shown.withIndex().associate { (place, line) -> ROW_KEY_PREFIX + line.first().id to place }
        val start = list.layoutInfo.visibleItemsInfo.firstNotNullOfOrNull { item -> if (item.key == CONTROLS_KEY) item.index else places[item.key]?.let { item.index - 1 - it } }
        if (at >= 0 && start != null) {
            list.animateScrollToItem(start + 1 + at, -(list.layoutInfo.viewportSize.height / 2 - list.layoutInfo.viewportSize.height / 12))
            if (model.highlightsTarget) {
                model.highlightedChapter = wanted
                delay(1600)
                model.highlightedChapter = null
            }
        }
        model.scrollFinished()
    }
    LaunchedEffect(model.language) { app.scope.launch { model.load() } }
    if (model.showsOptions) ChapterOptionsSheet(model, view) { model.showsOptions = false }
    model.renumberedChapter?.let { chapter ->
        TextPromptDialog(
            T.chapters.rightNumber, button = T.common.save, initial = chapter.number.orEmpty(), placeholder = T.chapters.number, keyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal),
            onClosed = { model.renumberedChapter = null },
        ) { model.setNumber(chapter, it) }
    }
    model.openedChapter?.let { ChapterSheet(it, model) { model.openedChapter = null } }
    model.openComments?.let { CommentsSheet(it) { model.openComments = null } }
}
