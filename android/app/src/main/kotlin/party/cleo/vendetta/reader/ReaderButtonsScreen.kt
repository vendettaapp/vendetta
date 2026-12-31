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
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ReaderButton
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RoundAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.AppSettings

private const val MAX_BUTTONS = 5

/** Lets the user pick and order the buttons at the bottom of the reader. */
// parity: reader.buttons
@Composable
fun ReaderButtonsScreen() {
    val app = app
    var error by remember { mutableStateOf<CoreException?>(null) }
    var isResetting by remember { mutableStateOf(false) }
    val shown = remember(AppSettings.revision) { app.core.logErrors { readerButtons() }.orEmpty() }
    val hidden = ReaderButton.entries - shown.toSet()
    val isFull = shown.size >= MAX_BUTTONS
    fun set(buttons: List<ReaderButton>?) {
        try { app.core.setReaderButtons(buttons) } catch (e: CoreException) { error = e }
        AppSettings.reload()
    }
    Screen(T.readerButton.readerButtons) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            val footer = if (isFull) T.readerButton.room(MAX_BUTTONS) else T.readerButton.whatIsntHereIsIn
            group(T.readerButton.atTheBottom, footer) {
                if (shown.isNotEmpty()) row {
                    Arranged(shown, { it.name }, ::set) { button, handle ->
                        FormRowLayout {
                            RoundAction(T.common.removeNamed(Texts.observed(button.label())), R.drawable.ic_do_not_disturb_on_fill, palette.destructive, true) { set(shown - button) }
                            ButtonName(button)
                            Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(Texts.observed(button.label())), handle.padding(10.dp), 24.dp, palette.muted)
                        }
                    }
                }
            }
            if (hidden.isNotEmpty()) group(T.readerButton.inTheMenu) {
                hidden.forEach { button ->
                    row(hasIcon = true) {
                        FormRowLayout {
                            RoundAction(T.common.addNamed(Texts.observed(button.label())), R.drawable.ic_add_circle_fill, Color(0xff34c759), !isFull) { set(shown + button) }
                            ButtonName(button)
                        }
                    }
                }
            }
            group { row { ButtonRow(T.readerButton.resetReaderButtons, destructive = true) { isResetting = true } } }
        }
    }
    if (isResetting) ConfirmDialog(T.readerButton.resetReaderButtons, button = T.common.reset, onClosed = { isResetting = false }) { set(null) }
    ErrorDialog(error) { error = null }
}

@Composable
private fun RowScope.ButtonName(button: ReaderButton) {
    Symbol(button.icon, size = 22.dp)
    Text(Texts.observed(button.label()), Modifier.weight(1f))
}
