package party.cleo.vendetta.library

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
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.core.AgendaDay
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.DayHeading
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes

private class ReleasesScreenState {
    var showsExpected by mutableStateOf(false)
    /** The days of what is shown. */
    var days by mutableStateOf<Pair<Boolean, List<AgendaDay>>?>(null)
}

/** What came out lately of the series that are being read, and what should come out soon, by day. */
// parity: library.releases, library.expected
@Composable
fun ReleasesScreen(tracker: Tracker) {
    val app = app
    val place = kept("releases") { ReleasesScreenState() }
    val expected = place.showsExpected
    LaunchedEffect(expected, app.library?.revision, app.historyRevision) {
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        app.runInBackground { logErrors { if (expected) expectedReleases(tracker.id, offset) else newReleases(tracker.id, offset) } }?.let { place.days = expected to it }
    }
    // Nothing until it is known, instead of saying that there is nothing.
    val days = place.days?.takeIf { it.first == expected }?.second
    Screen(
        T.library.newChapters, isColored = true, refresh = { app.library?.refresh(force = true) },
        below = {
            Segments(listOf(false to T.agenda.out, true to T.agenda.expected), expected, Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp)) { place.showsExpected = it }
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            days?.forEach { day ->
                item { DayHeading(day.title ?: Dates.full(Dates.day(day.timestamp)), Modifier.padding(top = 14.dp, bottom = 4.dp)) }
                itemsIndexed(day.rows) { index, row ->
                    LongPressMenu(menu = { SeriesMenu(row.item) }) { hold ->
                        HistoryRow(index, row.item, row.text, null, hold, continues = !expected && !row.isRead, isMuted = row.isRead)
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
