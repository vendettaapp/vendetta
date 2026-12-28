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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.RecentChange
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** What the user changed in the last days, to look at and to take back. */
// parity: settings.recent-changes
@Composable
fun RecentChangesScreen() {
    val app = app
    /** Null while they load. */
    var changes by remember { mutableStateOf<List<RecentChange>?>(null) }
    val load = suspend { failure { changes = app.runInBackground { recentChanges() } }?.tell() }
    LaunchedEffect(Unit) { load() }
    val days = changes.orEmpty().groupBy { Dates.day(it.changedAt) }.toList()
    Screen(T.settings.recentChanges) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (changes?.isEmpty() == true) item { EmptyView(T.settings.noChanges, R.drawable.ic_history, T.settings.recentChangesText, Modifier.padding(top = 60.dp)) }
            days.forEachIndexed { index, (day, done) ->
                group(Dates.name(day), T.settings.recentChangesText.takeIf { index == days.lastIndex }) {
                    done.forEach { change ->
                        row {
                            FormRowLayout {
                                Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Text(change.label, Modifier.weight(1f, fill = false).alignByBaseline(), style = Fonts.subheadline.semibold)
                                        Text(Dates.time(change.changedAt), Modifier.alignByBaseline(), style = Fonts.caption, color = palette.muted)
                                    }
                                    if (change.detail.isNotEmpty()) Text(change.detail, style = Fonts.footnote, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
                                }
                                if (change.canUndo) BarTextButton(T.undo.undo) {
                                    app.scope.launch {
                                        app.undo(change)
                                        load()
                                    }
                                } else Text(T.settings.changedSince, style = Fonts.caption, color = palette.muted)
                            }
                        }
                    }
                }
            }
        }
    }
}
