package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.components.Rail
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.continueReading
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.ListHeading
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable

/** What the user is in the middle of, in one row above the library to go on with. Each has a line about where. */
// parity: library.continue, library.set-aside
@Composable
fun ContinueRow(items: List<SeriesItem>) {
    val app = app
    val perform = LocalActionHandler.current
    val width = (236.dp * LocalDensity.current.fontScale).coerceAtMost(320.dp)
    Column(Modifier.padding(top = 8.dp, bottom = 24.dp), Arrangement.spacedBy(10.dp)) {
        ListHeading(T.lists.continueReading)
        Rail {
            items(items, { it.id }) { item ->
                val page = { perform.series(item) }
                LongPressMenu(menu = { SeriesMenu(item, openPage = page, isInContinueRow = true) }) { hold ->
                    SeriesLine(item.cover, item.title, item.subtitle.orEmpty(), Modifier.pressable(onHold = hold) { app.continueReading(item, page) }.width(width).panel(palette).padding(palette.inset(8.dp)), item.mature)
                }
            }
        }
    }
}
