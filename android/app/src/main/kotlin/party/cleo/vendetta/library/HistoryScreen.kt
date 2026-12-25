package party.cleo.vendetta.library

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.app.rememberTopList
import party.cleo.vendetta.app.site
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.rememberContinue
import party.cleo.vendetta.core.Bookmark
import party.cleo.vendetta.core.HistoryEntry
import party.cleo.vendetta.core.HistoryPeriod
import party.cleo.vendetta.core.ReadingTotals
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.DayHeading
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.MenuAction
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.RowLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.reader.size
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton

private class HistoryModel(private val tracker: String, private val app: AppModel) {
    var showsBookmarks by mutableStateOf(false)
    var query by mutableStateOf("")
    var entries by mutableStateOf(emptyList<HistoryEntry>())
        private set
    var isComplete by mutableStateOf(false)
        private set
    var totals by mutableStateOf(ReadingTotals(0u, 0u, 0))
        private set
    var bookmarks by mutableStateOf(emptyList<Bookmark>())
        private set
    private var shown: Any? = null

    /** Coming back to the screen keeps what was loaded, unless something was read. */
    fun start() {
        val wanted = Triple(query, app.readings, AppSettings.options.groupsHistory)
        if (wanted == shown) return
        shown = wanted
        entries = emptyList()
        app.core.quietly { readingTotals(tracker) }?.let { totals = it }
        bookmarks = app.core.quietly { bookmarks(tracker, null) }.orEmpty()
        more()
    }
    fun more() {
        val found = app.core.quietly { history(tracker, query, entries.size.toUInt(), 100u) }.orEmpty()
        entries += found
        isComplete = found.size < 100
    }
    fun forget(series: String?, chapter: String? = null) {
        app.offer(app.core.attempt { forgetHistory(tracker, series, chapter) })
        app.historyChanged()
    }
    fun clear(period: HistoryPeriod) {
        app.core.attempt { forgetRecentHistory(tracker, period) }
        app.historyChanged()
    }
    fun remove(bookmark: Bookmark) {
        app.offer(app.core.attempt { removeBookmark(tracker, bookmark.item.id, bookmark.chapter) })
        app.historyChanged()
    }
}

/** What was read, and what was marked to come back to. */
@Composable
fun HistoryScreen(tracker: Tracker, isRoot: Boolean = false) {
    val app = app
    val model = kept("history") { HistoryModel(tracker.id, app) }
    /** How much of it is about to be cleared. */
    var clearing by remember { mutableStateOf<HistoryPeriod?>(null) }
    val groups = AppSettings.options.groupsHistory
    LaunchedEffect(app.readings, model.query, groups) { model.start() }
    Screen(
        T.history.history, isRoot, isColored = true,
        leading = { if (isRoot) TrackerButton(tracker) else BackButton() },
        // parity: history.by-series, history.clear-period
        actions = {
            if (!model.showsBookmarks) MenuAction(T.common.options, R.drawable.ic_more_vert) {
                Item(T.history.oneRowPerSeries, R.drawable.ic_stacks, checked = groups) { AppSettings.change { it.copy(groupsHistory = !groups) } }
                if (model.totals.series > 0u) Submenu(T.common.clear, R.drawable.ic_delete) {
                    HistoryPeriod.entries.forEach { period -> Item(Texts.said(period.label()), destructive = true) { clearing = period } }
                } else Item(T.common.clear, R.drawable.ic_delete, enabled = false) {}
            }
        },
        below = {
            Segments(listOf(false to T.history.history, true to T.history.bookmarks), model.showsBookmarks, Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp)) { model.showsBookmarks = it }
            if (!model.showsBookmarks) SearchField(model.query, { model.query = it }, T.search.search)
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), rememberTopList(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (model.showsBookmarks) bookmarks(model) else readings(model, tracker, groups)
        }
    }
    clearing?.let { period ->
        Confirm(
            if (period == HistoryPeriod.ALL) T.history.clearAllHistory else T.history.clearPeriod(Texts.said(period.label())), T.settings.clearHistoryText(tracker.site), T.history.clearHistory,
            onClosed = { clearing = null },
        ) { model.clear(period) }
    }
}

// parity: history.bookmarks
private fun LazyListScope.bookmarks(model: HistoryModel) {
    if (model.bookmarks.isEmpty()) return item { EmptyView(T.history.noBookmarks, R.drawable.ic_bookmark, T.history.holdAChapterInA, Modifier.padding(top = 60.dp)) }
    itemsIndexed(model.bookmarks) { index, bookmark ->
        HoldMenu(menu = {
            SeriesMenu(bookmark.item)
            Gap()
            Item(T.history.removeBookmark, R.drawable.ic_bookmark_remove, destructive = true) { model.remove(bookmark) }
        }) { hold ->
            ChapterLine(index, bookmark.item, bookmark.name, Dates.dayAndMonth(bookmark.addedAt), hold)
        }
    }
}

/** What was read on this device, by day. */
// parity: history.days, history.remove
private fun LazyListScope.readings(model: HistoryModel, tracker: Tracker, groups: Boolean) {
    if (model.totals.series > 0u && model.query.isEmpty()) {
        item("statistics") {
            val perform = LocalPerform.current
            Row(
                Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 8.dp).panel(palette).clickable { perform.open(Place.Own { ReadingStatisticsScreen(tracker) }) }
                    .heightIn(min = 48.dp).padding(palette.inset(14.dp)),
                Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
            ) {
                Text(T.history.statistics, Modifier.weight(1f), style = Fonts.subheadline.semibold)
                Text(Dates.length(model.totals.seconds), style = Fonts.subheadline, color = palette.muted, maxLines = 1)
                Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
            }
        }
    }
    // Reading goes on from the last chapter of a series, not from each of them.
    val latest = model.entries.distinctBy { it.item.id }.toSet()
    model.entries.groupBy { Dates.day(it.reading.readAt) }.forEach { (day, entries) ->
        item("$day") { DayHeading(Dates.name(day), Modifier.padding(top = 14.dp, bottom = 4.dp)) }
        itemsIndexed(entries, { _, entry -> "${entry.item.id} ${entry.reading.chapter}" }) { index, entry ->
            val reading = entry.reading
            val page = reading.page + 1u
            val pages = reading.pages
            val place = if (reading.finished) reading.name else if (pages > 0u) T.history.atPageOf(chapter = reading.name, page = page, pages = pages) else T.history.atPage(chapter = reading.name, page = page)
            HoldMenu(menu = {
                SeriesMenu(entry.item)
                Gap()
                if (!groups) Item(T.history.forgetThisChapter, R.drawable.ic_delete, destructive = true) { model.forget(entry.item.id, reading.chapter) }
                Item(T.history.forgetTheWholeSeries, R.drawable.ic_delete, destructive = true) { model.forget(entry.item.id) }
            }) { hold ->
                ChapterLine(index, entry.item, place, Dates.time(reading.readAt), hold, continues = entry in latest)
            }
        }
    }
    if (!model.isComplete) {
        item("more") {
            LaunchedEffect(model.entries.size) { model.more() }
            Spinner()
        }
    } else if (model.entries.isEmpty()) {
        item("empty") {
            if (model.query.isEmpty()) EmptyView(T.history.nothingReadYet, R.drawable.ic_schedule, T.history.chaptersYouReadHereAre, Modifier.padding(top = 60.dp))
            else NoResults(model.query)
        }
    }
}

/** A chapter with its series, which it opens. */
@Composable
private fun ChapterLine(index: Int, item: SeriesItem, text: String, time: String, onHold: (() -> Unit)?, /** Whether it can go on from here. */ continues: Boolean = false) {
    val perform = LocalPerform.current
    Column(Modifier.striped(index, palette).pressable(onHold = onHold) { perform.series(item) }) {
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = Sizes.row), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
            Cover(item.cover, Sizes.cover, isMature = item.mature)
            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                Text(item.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(text, style = Fonts.footnote, color = palette.muted)
            }
            Text(time, style = Fonts.caption, color = palette.muted)
            // parity: history.continue
            if (continues && app.isLinked(item.id)) IconAction(T.lists.continueReading, R.drawable.ic_play_arrow_fill, onClick = rememberContinue(item))
        }
        RowLine(Sizes.text())
    }
}
