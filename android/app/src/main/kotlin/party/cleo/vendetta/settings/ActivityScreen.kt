package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.RefusedChange
import party.cleo.vendetta.core.SilentSeries
import party.cleo.vendetta.core.SyncActivity
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** When trackers were reached, and which changes they refused. */
// parity: settings.activity
@Composable
fun ActivityScreen() {
    val app = app
    val perform = LocalActionHandler.current
    /** Null while it loads. */
    var activity by remember { mutableStateOf<SyncActivity?>(null) }
    var selected by remember { mutableStateOf<RefusedChange?>(null) }
    val load = suspend { failure { activity = app.runInBackground { syncActivity() } }?.tell() }
    LaunchedEffect(Unit) {
        load()
        // Many changes take a while to be sent, so the number counts down.
        while (activity?.trackers?.any { it.pendingCount > 0u } == true) {
            delay(3.seconds)
            load()
        }
    }
    Screen(T.activity.title) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val shown = activity ?: return@LazyColumn
            if (shown.trackers.isNotEmpty()) group {
                shown.trackers.forEach { tracker ->
                    val updated = tracker.reachedAt?.let { T.activity.updated(Dates.age(it * 1000)) } ?: T.activity.neverUpdated
                    val pending = tracker.pendingCount.toInt().takeIf { it > 0 }?.let { T.library.changesWaiting(it) }
                    row { Lines(tracker.name, null, listOfNotNull(tracker.problem, updated, pending)) }
                }
            }
            if (shown.refused.isNotEmpty()) group(T.activity.refused, T.activity.refusedText) {
                shown.refused.forEach { change ->
                    row { FormRowLayout(onClick = { selected = change }) { SeriesLine(change.cover, change.title, "${change.text}\n${change.trackerName}: ${change.reason}", Modifier.weight(1f), lines = 4) } }
                }
            }
            group { row { LinkRow(T.activity.lastChecks) { perform.open(Place.Own { LastChecksScreen() }) } } }
        }
    }
    selected?.let { change ->
        fun act(work: suspend () -> Unit) = app.scope.launch {
            failure { work() }?.tell()
            app.librariesChanged()
            load()
        }
        ConfirmDialog(
            change.title, change.text, T.activity.sendAgain, destructive = false, onClosed = { selected = null },
            other = T.activity.forget to { act { app.runInBackground { forgetRefusedChange(change.tracker, change.series) } } },
        ) {
            act {
                app.runInBackground {
                    redoRefusedChange(change.tracker, change.series)
                    sync(change.tracker, false)
                }
            }
        }
    }
}

/** What checks in the background found, and when the next one can come. */
// parity: settings.last-checks
@Composable
fun LastChecksScreen() {
    val app = app
    /** Null while it loads. */
    var activity by remember { mutableStateOf<SyncActivity?>(null) }
    var nextCheck by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(Unit) {
        nextCheck = Notifications.nextCheck()
        failure { activity = app.runInBackground { syncActivity() } }?.tell()
    }
    Screen(T.activity.lastChecks) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val shown = activity ?: return@LazyColumn
            val next = nextCheck?.let { T.activity.nextCheck(Dates.time(it)) }
            val note = if (shown.needsChecks) listOfNotNull(T.activity.noChecks.takeIf { shown.checks.isEmpty() }, next).joinToString("\n\n") else T.activity.checksOff
            group(footer = note) { shown.checks.forEach { check -> row { Lines(check.trackerName, Dates.age(check.checkedAt * 1000), check.lines) } } }
        }
    }
}

@Composable
private fun Lines(title: String, time: String?, lines: List<String>) = FormRowLayout {
    Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, Modifier.weight(1f, fill = false).alignByBaseline(), style = Fonts.subheadline.semibold)
            if (time != null) Text(time, Modifier.alignByBaseline(), style = Fonts.caption, color = palette.muted)
        }
        lines.forEach { Text(it, style = Fonts.footnote, color = palette.muted) }
    }
}

/** Those of which no notification comes, by the reason. */
// parity: settings.silent-series
@Composable
fun SilentSeriesScreen(tracker: Tracker) {
    val app = app
    val perform = LocalActionHandler.current
    var groups by remember { mutableStateOf<List<SilentSeries>?>(null) }
    LaunchedEffect(Unit) { failure { groups = app.runInBackground { silentSeries(tracker.id) } }?.tell() }
    Screen(T.activity.silent) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val shown = groups ?: return@LazyColumn
            shown.forEach { same ->
                group(same.reason) { same.items.forEach { item -> row { FormRowLayout(onClick = { perform.series(item) }) { SeriesLine(item.cover, item.title, "", Modifier.weight(1f), item.mature) } } } }
            }
            group(footer = if (shown.isEmpty()) T.activity.silentNone else T.activity.silentText) {}
        }
    }
}
