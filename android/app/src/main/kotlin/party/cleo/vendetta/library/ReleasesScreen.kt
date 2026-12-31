package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.util.TimeZone
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.core.AgendaDay
import party.cleo.vendetta.core.AgendaRow
import party.cleo.vendetta.core.ChapterSwipe
import party.cleo.vendetta.core.ChapterSwipeAction
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.DayHeading
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.SwipeAction
import party.cleo.vendetta.design.SwipeRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.series.swipeAct
import party.cleo.vendetta.series.swipeAction
import party.cleo.vendetta.settings.AppSettings

private class ReleasesScreenState {
    var showsExpected by mutableStateOf(false)
    /** The days of what is shown. */
    var days by mutableStateOf<Pair<Boolean, List<AgendaDay>>?>(null)
    var categories by mutableStateOf(emptyList<String>())
    /** The only category that shows, or null for all. */
    var category by mutableStateOf<String?>(null)
}

/** What came out lately of the series that are being read, and what should come out soon, by day. */
// parity: library.releases, library.expected
@Composable
fun ReleasesScreen(tracker: Tracker) {
    val app = app
    val place = kept("releases") { ReleasesScreenState() }
    val expected = place.showsExpected
    val category = place.category
    LaunchedEffect(expected, category, app.library?.revision, app.historyRevision) {
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        app.runInBackground { logErrors { if (expected) expectedReleases(tracker.id, category, offset) else newReleases(tracker.id, category, offset) } }?.let { place.days = expected to it }
        app.runInBackground { logErrors { releaseCategories(tracker.id) } }?.let { place.categories = it }
    }
    // Nothing until it is known, instead of saying that there is nothing.
    val days = place.days?.takeIf { it.first == expected }?.second
    Screen(
        T.library.newChapters, isColored = true, refresh = { app.library?.refresh(force = true) },
        actions = {
            // parity: library.releases-category
            if (place.categories.isNotEmpty()) BarMenuButton(T.library.categories, R.drawable.ic_filter_list) {
                Choices(listOf(null to T.library.all) + place.categories.map { it to it }, category) { place.category = it }
            }
        },
        below = {
            Segments(listOf(false to T.agenda.out, true to T.agenda.expected), expected, Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp)) { place.showsExpected = it }
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (category != null) item("category") {
                Box(Modifier.padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = 4.dp)) {
                    ChipBox(on = true, onClick = { place.category = null }) {
                        Text(category)
                        Symbol(R.drawable.ic_close, T.common.removeNamed(category), size = 14.dp)
                    }
                }
            }
            days?.forEach { day ->
                item { DayHeading(day.title ?: Dates.full(Dates.day(day.timestamp)), Modifier.padding(top = 14.dp, bottom = 4.dp)) }
                itemsIndexed(day.rows) { index, row ->
                    SwipeRow(swipeAction(tracker.id, row, AppSettings.options.swipeLeft), swipeAction(tracker.id, row, AppSettings.options.swipeRight)) {
                        LongPressMenu(menu = { SeriesMenu(row.item) }) { hold ->
                            HistoryRow(index, row.item, row.text, null, hold, continues = !expected && !row.isRead, isMuted = row.isRead)
                        }
                    }
                }
            }
            if (days?.isEmpty() == true) item {
                val (title, text) = if (expected) T.agenda.nothingExpected to T.agenda.nothingExpectedText else T.agenda.nothingNew to T.agenda.nothingNewText
                EmptyView(title, R.drawable.ic_calendar_month, text, Modifier.padding(top = 60.dp))
            }
        }
    }
}

/** The same as in the list of chapters, with all chapters of the row. */
// parity: library.releases-swipe
@Composable
private fun swipeAction(tracker: String, row: AgendaRow, swipe: ChapterSwipe): SwipeAction? {
    if (row.chapters.isEmpty()) return null
    val app = app
    val ids = row.chapters.map { it.id }
    val downloads = remember(tracker, row.item.id, app.downloads.revision) { app.downloads.states(tracker, row.item.id) }
    val act = swipeAct(swipe, row.isRead, row.isBookmarked, ids.all { it in downloads }, row.hasSource) ?: return null
    return act.swipeAction {
        when (act) {
            ChapterSwipeAction.READ -> {
                app.offerUndo(app.core.showErrors { markChaptersRead(tracker, row.item, row.chapters) })
                app.readElsewhere()
            }
            ChapterSwipeAction.UNREAD -> {
                app.offerUndo(app.core.showErrors { markChaptersUnread(tracker, row.item.id, ids) })
                app.readElsewhere()
            }
            ChapterSwipeAction.BOOKMARK, ChapterSwipeAction.REMOVE_BOOKMARK -> {
                app.core.showErrors { setBookmarks(tracker, row.item, row.chapters, act == ChapterSwipeAction.BOOKMARK) }
                app.historyChanged()
            }
            ChapterSwipeAction.DOWNLOAD -> app.downloads.addReleased(ids, row.item, tracker)
            ChapterSwipeAction.REMOVE_DOWNLOAD -> app.downloads.remove(tracker, row.item.id, ids)
        }
    }
}
