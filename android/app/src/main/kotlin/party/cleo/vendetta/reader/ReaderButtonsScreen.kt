package party.cleo.vendetta.reader

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReaderButton
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.RoundAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings

private const val MOST = 5

/** Which buttons stand at the bottom of the reader, and in what order. */
// parity: reader.buttons
@Composable
fun ReaderButtonsScreen() {
    val app = app
    var error by remember { mutableStateOf<CoreException?>(null) }
    val shown = remember(AppSettings.changes) { app.core.quietly { readerButtons() }.orEmpty() }
    val hidden = ReaderButton.entries - shown.toSet()
    val isFull = shown.size >= MOST
    fun set(buttons: List<ReaderButton>?) {
        try { app.core.setReaderButtons(buttons) } catch (e: CoreException) { error = e }
        AppSettings.reload()
    }
    Screen(T.readerButton.readerButtons) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val footer = if (isFull) T.readerButton.room(MOST) else T.readerButton.whatIsntHereIsIn
            group(T.readerButton.atTheBottom, footer) {
                if (shown.isNotEmpty()) row {
                    Arranged(shown, { it.name }, ::set) { button, handle ->
                        FormLine {
                            RoundAction(T.common.removeNamed(Texts.said(button.label())), R.drawable.ic_do_not_disturb_on_fill, palette.destructive, true) { set(shown - button) }
                            Name(button)
                            Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(Texts.said(button.label())), handle.padding(10.dp), 24.dp, palette.muted)
                        }
                    }
                }
            }
            if (hidden.isNotEmpty()) group(T.readerButton.inTheMenu) {
                hidden.forEach { button ->
                    row(hasIcon = true) {
                        FormLine {
                            RoundAction(T.common.addNamed(Texts.said(button.label())), R.drawable.ic_add_circle_fill, Color(0xff34c759), !isFull) { set(shown + button) }
                            Name(button)
                        }
                    }
                }
            }
            group { row { ButtonRow(T.readerButton.resetReaderButtons, destructive = true) { set(null) } } }
        }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun RowScope.Name(button: ReaderButton) {
    Symbol(button.icon, size = 22.dp)
    Text(Texts.said(button.label()), Modifier.weight(1f))
}
