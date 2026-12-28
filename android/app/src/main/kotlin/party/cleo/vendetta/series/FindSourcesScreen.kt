package party.cleo.vendetta.series

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.SearchedSeries
import party.cleo.vendetta.core.SourceSearchStatus
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Looks for a source for everything that is being read without one. The queue does it, so it goes on when this is closed. */
// parity: sources.find-library
@Composable
fun FindSourcesScreen(tracker: Tracker) {
    val app = app
    val perform = LocalActionHandler.current
    val downloads = app.downloads
    var search by remember { mutableStateOf<SourceSearchStatus?>(null) }
    LaunchedEffect(downloads.revision, app.linkRevision) { failure { search = app.runInBackground { sourceSearchStatus(tracker.id) } } }
    Screen(T.finding.findSources) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val search = search ?: return@LazyColumn
            val pause = downloads.pauseReason
            if (search.pendingCount > 0u) group(footer = pause) {
                row {
                    FormRowLayout {
                        if (pause == null) CircularProgressIndicator(Modifier.size(22.dp), palette.muted, 2.dp)
                        Text(T.finding.left(search.pendingCount.toLong()), Modifier.padding(start = if (pause == null) 12.dp else 0.dp))
                    }
                }
                row { ButtonRow(T.common.cancel, destructive = true) { downloads.editQueue("the user changed the search for sources") { endSourceSearch(tracker.id) } } }
            } else if (search.unsearchedCount > 0u) group(footer = T.finding.whatHappens) {
                row { FormRowLayout { Text(T.finding.withoutSource(search.unsearchedCount.toLong())) } }
                row { ButtonRow(T.finding.findSources) { downloads.editQueue("the user changed the search for sources") { startSourceSearch(tracker.id) } } }
            } else if (search.ambiguous.isEmpty() && search.found.isEmpty()) item { EmptyView(T.finding.everythingHasOne, R.drawable.ic_check_circle) }
            else if (search.ambiguous.isNotEmpty()) group { row { ButtonRow(T.finding.searchAgain) { downloads.editQueue("the user changed the search for sources") { startSourceSearch(tracker.id) } } } }
            rows(T.matching.checkThese, search.ambiguous, T.finding.chooseTheSource) { row ->
                perform.open(Place.Own {
                    LinkSourceScreen(tracker.id, row.item.id, listOf(row.item.title) + row.item.otherTitles) { link ->
                        app.core.showErrors { linkSource(tracker.id, row.item.id, link) }
                        app.linksChanged()
                    }
                })
            }
            rows(T.matching.found, search.found) { app.show(it.item.id, tracker.id) }
        }
    }
}

private fun LazyListScope.rows(title: String, all: List<SearchedSeries>, footer: String? = null, open: (SearchedSeries) -> Unit) {
    if (all.isNotEmpty()) group("$title · ${all.size}", footer) {
        all.forEach { row { FormRowLayout(onClick = { open(it) }) { SeriesLine(it.item.cover, it.item.title, it.text, Modifier.weight(1f), it.item.mature) } } }
    }
}
