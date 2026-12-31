package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.InputAction
import party.cleo.vendetta.core.TapZoneGrid
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.IllustrationView

private val HEIGHT = 440.dp

/** Lets the user set the action of each tap zone. */
// parity: reader.own-zones
@Composable
fun TapZonesScreen(isStrip: Boolean) {
    val app = app
    var error by remember { mutableStateOf<CoreException?>(null) }
    var isResetting by remember { mutableStateOf(false) }
    val grid = remember(AppSettings.revision) { app.core.logErrors { tapZoneGrid(isStrip) } }
    fun set(zones: List<InputAction>?) {
        try { app.core.setTapZoneGrid(isStrip, zones) } catch (e: CoreException) { error = e }
        AppSettings.reload()
    }
    Screen(T.settings.ownZones) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (grid != null) group(footer = T.settings.eachPartOfTheScreen) {
                row { Box(Modifier.fillMaxWidth().padding(vertical = 18.dp), Alignment.Center) { ScreenWithZones(grid, ::set) } }
            }
            group { row { ButtonRow(T.settings.resetZones, destructive = true) { isResetting = true } } }
        }
    }
    if (isResetting) ConfirmDialog(T.settings.resetZones, button = T.common.reset, onClosed = { isResetting = false }) { set(null) }
    ErrorDialog(error) { error = null }
}

@Composable
private fun ScreenWithZones(grid: TapZoneGrid, set: (List<InputAction>) -> Unit) = Box {
    val sizes = grid.edgeSize.toFloat().let { listOf(it, 1 - 2 * it, it) }
    IllustrationView(grid.illustration, HEIGHT)
    Column {
        for (row in 0..2) Row {
            for (column in 0..2) Zone(row * 3 + column, grid, Modifier.size(HEIGHT * 0.6f * sizes[column], HEIGHT * sizes[row]), set)
        }
    }
}

@Composable
private fun Zone(index: Int, grid: TapZoneGrid, modifier: Modifier, set: (List<InputAction>) -> Unit) {
    val current = grid.zones[index]
    Menu({
        grid.choices.forEach { choice -> Item(choice.label(), if (choice == current) R.drawable.ic_check else null) { set(grid.zones.mapIndexed { i, action -> if (i == index) choice else action }) } }
    }, modifier) { open ->
        Box(Modifier.fillMaxSize().border(0.5.dp, palette.text.faded(0.12f)).pressable(onClick = open).padding(4.dp), Alignment.Center) {
            Text(current.label(), if (isEink) Modifier.background(Color.White) else Modifier, style = Fonts.caption, textAlign = TextAlign.Center, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
    }
}
