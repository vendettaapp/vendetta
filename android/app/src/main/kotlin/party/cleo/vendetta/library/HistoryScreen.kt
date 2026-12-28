package party.cleo.vendetta.library

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.time.LocalDate
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.rememberScrollToTopListState
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.rememberContinue
import party.cleo.vendetta.core.Bookmark
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.HistoryDay
import party.cleo.vendetta.core.HistoryEntry
import party.cleo.vendetta.core.HistoryFilter
import party.cleo.vendetta.core.HistoryGroup
import party.cleo.vendetta.core.HistoryPeriod
import party.cleo.vendetta.core.ReadingTotals
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.ViewedSeries
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.DayHeading
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LabelValueLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.RowLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.contentWidth
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton

private enum class HistoryTab { READ, BOOKMARKS, PAGES, VIEWED }

private class HistoryModel(private val tracker: String, private val app: AppModel) {
    var part by mutableStateOf(HistoryTab.READ)
    var query by mutableStateOf("")
    var entries by mutableStateOf(emptyList<HistoryEntry>())
        private set
    var days by mutableStateOf(emptyList<HistoryDay>())
        private set
    var filter by mutableStateOf(HistoryFilter.ALL)
    /** Lines that show each of their chapters. */
    var expandedGroups by mutableStateOf(emptySet<String>())
    var isComplete by mutableStateOf(false)
        private set
    var totals by mutableStateOf(ReadingTotals(0u, 0u, 0))
        private set
    /** Whether anything was ever read. Until then there is nothing to search, filter or clear. */
    val hasHistory get() = totals.seriesCount > 0u
    var bookmarks by mutableStateOf(emptyList<Bookmark>())
        private set
    var viewed by mutableStateOf(emptyList<ViewedSeries>())
        private set
    private var loadedRequest: Any? = null
    /** Goes up with every other list. */
    var listRevision by mutableIntStateOf(0)
        private set
    var problem by mutableStateOf<CoreException?>(null)
        private set

    /** Coming back to the screen keeps what was loaded, unless something was read. */
    suspend fun load() {
        val wanted = listOf(query, app.historyRevision, AppSettings.options.groupsHistory, filter)
        if (wanted == loadedRequest) return
        problem = failure {
            val (query, filter) = query to filter
            val found = app.runInBackground { history(tracker, query, filter, 0u, PAGE).let { LoadedHistory(readingTotals(tracker), bookmarks(tracker, null), it, groupByDay(it)) } }
            totals = found.totals
            bookmarks = found.bookmarks
            entries = found.entries
            days = found.days
            isComplete = found.entries.size < PAGE.toInt()
            loadedRequest = wanted
            listRevision += 1
        }?.also { it.log() }
    }
    suspend fun loadMore() {
        val (mine, before) = listRevision to entries
        val (query, filter) = query to filter
        val (found, lines) = app.runInBackground {
            val found = logErrors { history(tracker, query, filter, before.size.toUInt(), PAGE) }.orEmpty()
            found to logErrors { groupByDay(before + found) }
        }
        if (mine != listRevision) return
        entries = before + found
        lines?.let { days = it }
        isComplete = found.size < PAGE.toInt()
    }
    fun clearHistory(series: String, chapters: List<String> = emptyList()) {
        app.offerUndo(app.core.showErrors { clearHistory(tracker, series, chapters) })
        app.historyChanged()
    }
    fun clearPeriod(period: HistoryPeriod) {
        app.core.showErrors { clearRecentHistory(tracker, period) }
        app.historyChanged()
    }
    suspend fun loadViewed() { app.runInBackground { logErrors { viewedSeries(tracker) } }?.let { viewed = it } }
    fun forgetViewed(series: String?) {
        app.core.showErrors { removeViewedSeries(tracker, series) }
        app.scope.launch { loadViewed() }
    }
    fun remove(bookmark: Bookmark) {
        app.offerUndo(app.core.showErrors { removeBookmark(tracker, bookmark.item.id, bookmark.chapter) })
        app.historyChanged()
    }
}

private const val PAGE = 100u

/** The days they were read on, each by the clock of its time. */
private fun Vendetta.groupByDay(entries: List<HistoryEntry>) =
    historyDays(entries, Dates.clock)

private class LoadedHistory(val totals: ReadingTotals, val bookmarks: List<Bookmark>, val entries: List<HistoryEntry>, val days: List<HistoryDay>)

/** What was read, and what was marked to come back to. */
@Composable
fun HistoryScreen(tracker: Tracker, isRoot: Boolean = false) {
    val app = app
    val model = kept("history") { HistoryModel(tracker.id, app) }
    /** How much of it is about to be cleared. */
    var periodToClear by remember { mutableStateOf<HistoryPeriod?>(null) }
    var clearsViewed by remember { mutableStateOf(false) }
    val pages = rememberFavoritePages(tracker, model.query)
    val groups = AppSettings.options.groupsHistory
    LaunchedEffect(app.historyRevision, model.query, groups, model.filter) { model.load() }
    // One that was added is in the library now.
    LaunchedEffect(app.library?.revision) { model.loadViewed() }
    Screen(
        T.history.history, isRoot, isColored = true,
        leading = { if (isRoot) TrackerButton(tracker) else BackButton() },
        // parity: history.by-series, history.clear-period, history.filter
        actions = {
            if (model.part == HistoryTab.PAGES && pages.all.isNotEmpty()) pages.SortOptions()
            if (model.part == HistoryTab.VIEWED && model.viewed.isNotEmpty()) BarMenuButton(T.common.options, R.drawable.ic_more_vert) {
                Item(T.common.clear, R.drawable.ic_delete, destructive = true) { clearsViewed = true }
            }
            if (model.part == HistoryTab.READ && model.hasHistory) BarMenuButton(T.common.options, R.drawable.ic_more_vert) {
                Submenu(T.history.show, R.drawable.ic_filter_list, Texts.observed(model.filter.label())) {
                    Choices(HistoryFilter.entries.map { it to Texts.observed(it.label()) }, model.filter) { model.filter = it }
                }
                Item(T.history.oneRowPerSeries, R.drawable.ic_stacks, checked = groups) { AppSettings.update { it.copy(groupsHistory = !groups) } }
                Submenu(T.common.clear, R.drawable.ic_delete) {
                    HistoryPeriod.entries.forEach { period -> Item(Texts.observed(period.label()), destructive = true) { periodToClear = period } }
                }
            }
        },
        below = {
            val parts = listOf(HistoryTab.READ to T.history.history, HistoryTab.BOOKMARKS to T.history.bookmarks, HistoryTab.PAGES to T.reader.pages, HistoryTab.VIEWED to T.history.viewed)
            Segments(parts, model.part, Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp)) { model.part = it }
            val isSearchable = when (model.part) {
                HistoryTab.READ -> model.hasHistory
                HistoryTab.PAGES -> pages.all.isNotEmpty()
                HistoryTab.BOOKMARKS, HistoryTab.VIEWED -> return@Screen
            }
            if (isSearchable || model.query.isNotEmpty()) SearchField(model.query, { model.query = it }, T.search.search)
        },
        bottom = { if (model.part == HistoryTab.PAGES) pages.SelectionActions() },
    ) { padding ->
        if (model.part == HistoryTab.PAGES) FavoritePagesList(pages, padding) else LazyColumn(Modifier.fillMaxSize(), rememberScrollToTopListState(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            when (model.part) {
                HistoryTab.READ -> readings(model, tracker, groups)
                HistoryTab.BOOKMARKS -> bookmarks(model)
                HistoryTab.VIEWED -> viewed(model)
                HistoryTab.PAGES -> {}
            }
        }
    }
    periodToClear?.let { period ->
        ConfirmDialog(
            if (period == HistoryPeriod.ALL) T.history.clearAllHistory else T.history.clearPeriod(Texts.observed(period.label())), T.settings.clearHistoryText(tracker.site), T.history.clearHistory,
            onClosed = { periodToClear = null },
        ) { model.clearPeriod(period) }
    }
    if (clearsViewed) ConfirmDialog(T.history.clearViewed, button = T.common.clear, onClosed = { clearsViewed = false }) { model.forgetViewed(null) }
}

// parity: history.bookmarks
private fun LazyListScope.bookmarks(model: HistoryModel) {
    if (model.listRevision == 0) return unread(model)
    if (model.bookmarks.isEmpty()) return item { EmptyView(T.history.noBookmarks, R.drawable.ic_bookmark, T.history.holdAChapterInA, Modifier.padding(top = 60.dp)) }
    itemsIndexed(model.bookmarks, { _, bookmark -> "${bookmark.item.id} ${bookmark.chapter}" }) { index, bookmark ->
        LongPressMenu(menu = {
            SeriesMenu(bookmark.item)
            Gap()
            Item(T.history.removeBookmark, R.drawable.ic_bookmark_remove, destructive = true) { model.remove(bookmark) }
        }) { hold ->
            HistoryRow(index, bookmark.item, bookmark.name, Dates.dayAndMonth(bookmark.addedAt), hold)
        }
    }
}

/** Until the first answer is there. It must not look as if nothing was ever read. */
private fun LazyListScope.unread(model: HistoryModel) { model.problem?.let { item("problem") { ErrorView(it) { model.load() } } } }
/** Series that were only looked at. */
// parity: history.viewed
private fun LazyListScope.viewed(model: HistoryModel) {
    if (model.viewed.isEmpty()) return item { EmptyView(T.history.nothingViewed, R.drawable.ic_visibility, T.history.viewedText, Modifier.padding(top = 60.dp)) }
    itemsIndexed(model.viewed) { index, one ->
        LongPressMenu(menu = {
            SeriesMenu(one.item)
            Gap()
            Item(T.history.forget, R.drawable.ic_delete, destructive = true) { model.forgetViewed(one.item.id) }
        }) { hold -> HistoryRow(index, one.item, null, Dates.dayAndMonth(one.viewedAt), hold) }
    }
}

/** What was read on this device, by day. */
// parity: history.days, history.remove
private fun LazyListScope.readings(model: HistoryModel, tracker: Tracker, groups: Boolean) {
    if (model.listRevision == 0) return unread(model)
    if (model.hasHistory && model.query.isEmpty()) {
        item("statistics") {
            val perform = LocalActionHandler.current
            Row(
                Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 8.dp).panel(palette).clickable { perform.open(Place.Own { ReadingStatisticsScreen(tracker) }) }
                    .heightIn(min = 48.dp).padding(palette.inset(14.dp)),
                Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
            ) {
                LabelValueLayout(Modifier.weight(1f), label = { Text(T.history.statistics, style = Fonts.subheadline.semibold) }) { Text(Dates.durationText(model.totals.seconds), style = Fonts.subheadline, color = palette.muted, maxLines = 1) }
                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
            }
        }
    }
    if (model.filter != HistoryFilter.ALL) item("filter") {
        val name = Texts.observed(model.filter.label())
        Box(Modifier.padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = 4.dp)) {
            ChipBox(on = true, onClick = { model.filter = HistoryFilter.ALL }) {
                Text(name)
                Symbol(R.drawable.ic_close, T.common.removeNamed(name), size = 14.dp)
            }
        }
    }
    model.days.forEach { day ->
        item("${day.startsAt}") { DayHeading(day.name ?: Dates.full(LocalDate.ofEpochDay(day.startsAt / 86_400)), Modifier.padding(top = 14.dp, bottom = 4.dp)) }
        day.groups.forEachIndexed { index, line ->
            val key = "${day.startsAt} ${line.latest.item.id}"
            val isOpen = key in model.expandedGroups && line.earlier.isNotEmpty()
            item(key, "line") { HistoryGroupRow(model, index, line, groups, isOpen) { model.expandedGroups = if (isOpen) model.expandedGroups - key else model.expandedGroups + key } }
            if (isOpen) items(listOf(line.latest) + line.earlier, { "$key ${it.id}" }, { "chapter" }) { SingleChapter(model, index, it) }
        }
    }
    if (!model.isComplete) {
        item("more") {
            LaunchedEffect(model.entries.size, model.listRevision) { model.loadMore() }
            Spinner()
        }
    } else if (model.entries.isEmpty()) {
        item("empty") {
            if (model.query.isEmpty() && model.filter != HistoryFilter.ALL) EmptyView(T.library.noMatches, R.drawable.ic_schedule, modifier = Modifier.padding(top = 60.dp))
            else if (model.query.isEmpty()) EmptyView(T.history.nothingReadYet, R.drawable.ic_schedule, T.history.chaptersYouReadHereAre, Modifier.padding(top = 60.dp))
            else NoResults(model.query)
        }
    }
}

private val HistoryEntry.text: String get() {
    val page = progress.page + 1u
    return if (progress.isFinished) progress.name else if (progress.pageCount > 0u) T.history.atPageOf(chapter = progress.name, page = page, pages = progress.pageCount) else T.history.atPage(chapter = progress.name, page = page)
}

/** Stands first in a row, so that the times are below each other. */
private val HistoryEntry.time get() = Dates.time(progress.readAt)

/** All that was read of a series on a day. */
@Composable
private fun HistoryGroupRow(model: HistoryModel, index: Int, line: HistoryGroup, groups: Boolean, isOpen: Boolean, fold: () -> Unit) {
    val (entry, more) = line
    LongPressMenu(menu = {
        SeriesMenu(entry.item)
        Gap()
        if (!groups) Item(if (more.isEmpty()) T.history.forgetThisChapter else T.history.forgetTheseChapters, R.drawable.ic_delete, destructive = true) {
            model.clearHistory(entry.item.id, (listOf(entry) + more).map { it.progress.chapter })
        }
        Item(T.history.forgetTheWholeSeries, R.drawable.ic_delete, destructive = true) { model.clearHistory(entry.item.id) }
    }) { hold ->
        val text = if (more.isEmpty()) entry.text else T.history.andMore(more.size, entry.text)
        HistoryRow(index, entry.item, "${entry.time} · $text", null, hold, continues = line.isLatest) {
            if (more.isEmpty()) return@HistoryRow
            val turn by animateFloatAsState(if (isOpen) 180f else 0f)
            BarIconButton(if (isOpen) T.library.fold else T.library.unfold, R.drawable.ic_expand_more, modifier = Modifier.rotate(turn), onClick = fold)
        }
    }
}

/** One of those chapters. */
@Composable
private fun SingleChapter(model: HistoryModel, index: Int, entry: HistoryEntry) = LongPressMenu(menu = {
    Item(T.history.forgetThisChapter, R.drawable.ic_delete, destructive = true) { model.clearHistory(entry.item.id, listOf(entry.progress.chapter)) }
}) { hold ->
    Row(
        Modifier.fillMaxWidth().striped(index, palette).pressable(onHold = hold) { hold?.invoke() }.heightIn(min = 44.dp).padding(start = Sizes.text(), end = Sizes.margin),
        Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically,
    ) {
        Text("${entry.time} · ${entry.text}", style = Fonts.footnote, color = palette.muted)
    }
}

/** A chapter with its series, which it opens. */
@Composable
internal fun HistoryRow(
    index: Int, item: SeriesItem, text: String?, time: String?, onHold: (() -> Unit)?,
    /** Whether it can go on from here. */
    continues: Boolean = false, isMuted: Boolean = false, end: @Composable () -> Unit = {},
) {
    val perform = LocalActionHandler.current
    // Large text leaves no room for them at the end of the row.
    val isLarge = contentWidth / LocalDensity.current.fontScale < 320.dp
    val continueButton = @Composable {
        // parity: history.continue
        if (continues && app.isLinked(item.id)) BarIconButton(T.lists.continueReading, R.drawable.ic_play_arrow_fill, onClick = rememberContinue(item))
        end()
    }
    Column(Modifier.striped(index, palette).pressable(onHold = onHold) { perform.series(item) }) {
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = Sizes.row), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
            Cover(item.cover, Sizes.cover, isMature = item.mature)
            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                Text(item.title, style = Fonts.subheadline.semibold, color = if (isMuted) palette.muted else palette.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                // At the end of the row, buttons that only some rows have would push the time to another place in each.
                val line = listOfNotNull(text, time).joinToString(" · ")
                if (line.isNotEmpty()) Text(line, style = Fonts.footnote, color = palette.muted)
                if (isLarge) Row { continueButton() }
            }
            if (!isLarge) continueButton()
        }
        RowLine(Sizes.text())
    }
}
