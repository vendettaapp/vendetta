package party.cleo.vendetta.library

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.app.title
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.group
import party.cleo.vendetta.settings.AppSettings

/** What the reader isn't interested in. */
@Composable
fun HiddenSeriesScreen(tracker: Tracker) {
    val app = app
    val perform = LocalPerform.current
    val items = remember(AppSettings.changes) { app.core.quietly { unwantedSeries(tracker.id) }.orEmpty() }
    Screen(T.categories.hiddenSeries) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (items.isEmpty()) return@LazyColumn item { EmptyView(T.categories.noHiddenSeries, R.drawable.ic_block, modifier = Modifier.padding(top = 60.dp)) }
            group(footer = T.categories.theyDontComeUpIn) {
                items.forEach { item ->
                    row {
                        FormLine(onClick = { perform.series(item) }) {
                            SeriesLine(item.cover, item.title, "", Modifier.weight(1f), item.mature)
                            BarButton(T.categories.showAgain) { app.showAgain(item) }
                        }
                    }
                }
            }
        }
    }
}
