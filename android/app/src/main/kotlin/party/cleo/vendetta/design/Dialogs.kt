package party.cleo.vendetta.design

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.CoreException

@Composable
fun ErrorDialog(error: CoreException?, onClosed: () -> Unit) {
    // Whoever cancelled something knows that.
    if (error == null || error is CoreException.Cancelled) return
    Dialog(onClosed, { TextButton(onClosed) { Text(T.common.ok) } }, title = error.title, text = error.detail)
}

/** Says that something is done. */
@Composable
fun Notice(text: String, onClosed: () -> Unit) = Dialog(onClosed, { TextButton(onClosed) { Text(T.common.ok) } }, title = text.substringBefore('\n'), text = text.substringAfter('\n', "").trim().ifEmpty { null })

/** Asks before something that can't be undone. */
@Composable
fun Confirm(title: String, message: String? = null, button: String, destructive: Boolean = true, onClosed: () -> Unit, cancel: String = T.common.cancel, onConfirm: () -> Unit) {
    Dialog(onClosed, {
        TextButton({
            onClosed()
            onConfirm()
        }) { Text(button, color = if (destructive) palette.destructive else palette.link) }
    }, { TextButton(onClosed) { Text(cancel) } }, title, message)
}

/** Asks for a short text. */
@Composable
fun AskText(
    title: String, message: String? = null, button: String, initial: String = "", placeholder: String = "", allowsEmpty: Boolean = false,
    keyboard: KeyboardOptions = KeyboardOptions.Default, /** Something else than what is written. */ other: Pair<String, () -> Unit>? = null, onClosed: () -> Unit, onDone: (String) -> Unit,
) {
    var text by remember { mutableStateOf(initial) }
    AlertDialog(
        onClosed,
        confirmButton = {
            TextButton({
                onClosed()
                onDone(text)
            }, enabled = allowsEmpty || text.isNotBlank()) { Text(button) }
        },
        dismissButton = { TextButton(onClosed) { Text(T.common.cancel) } },
        title = { Text(title, style = Fonts.title3.semibold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (message != null) Text(message, style = Fonts.subheadline)
                Field(text, { text = it }, placeholder, keyboard = keyboard, isAsked = true)
                if (other != null) TextButton({
                    onClosed()
                    other.second()
                }) { Text(other.first) }
            }
        },
        containerColor = palette.sheet,
    )
}

@Composable
private fun Dialog(onClosed: () -> Unit, confirm: @Composable () -> Unit, dismiss: (@Composable () -> Unit)? = null, title: String, text: String?) = AlertDialog(
    onClosed, confirm, dismissButton = dismiss, title = { Text(title, style = Fonts.title3.semibold) },
    text = text?.let { { Text(it, style = Fonts.subheadline) } }, containerColor = palette.sheet, textContentColor = palette.muted,
)
