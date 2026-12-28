package party.cleo.vendetta.browse

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.ActionHandler
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.components.component
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.library.HiddenSeriesScreen

/** Says how many series the settings hide of a list, and shows them. */
// parity: page.hidden-count
@Composable
fun HiddenButton(items: List<SeriesItem>) {
    val perform = LocalActionHandler.current
    Box(Modifier.fillMaxWidth(), Alignment.Center) { BarTextButton(T.hiding.count(items.size)) { perform.showHidden(items) } }
}

/** The same in the menu of the list. */
@Composable
fun MenuScope.HiddenItem(items: List<SeriesItem>) {
    val perform = LocalActionHandler.current
    if (items.isNotEmpty()) Item(T.hiding.count(items.size), R.drawable.ic_visibility_off) { perform.showHidden(items) }
}

private fun ActionHandler.showHidden(items: List<SeriesItem>) = open(Place.Own { HiddenInListScreen(items) })

/** The series that the settings hide of a list, each with the reason. */
@Composable
private fun HiddenInListScreen(items: List<SeriesItem>) {
    val app = app
    val perform = LocalActionHandler.current
    val look = rememberListStyle()
    Screen(T.categories.hiddenSeries, actions = { BarIconButton(T.hiding.change, R.drawable.ic_tune) { perform.open(Place.Own { HiddenSeriesScreen(app.tracker) }) } }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(vertical = 8.dp)) { component(results(items), "hidden", look, app) }
    }
}
