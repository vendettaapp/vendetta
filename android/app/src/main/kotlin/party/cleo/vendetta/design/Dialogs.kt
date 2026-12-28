package party.cleo.vendetta.design

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AlertDialogDefaults
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Problems
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logAlert
import party.cleo.vendetta.app.take
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.describeError

@Composable
fun ErrorDialog(error: CoreException?, onClosed: () -> Unit) {
    // A user who canceled something knows that.
    if (error == null || error is CoreException.Cancelled) return
    val app = app
    val perform = LocalActionHandler.current
    val said = remember(error) { describeError(error) }
    LaunchedEffect(error) { if (Problems.open !== error) error.logAlert() }
    Dialog(onClosed, { TextButton(onClosed) { Text(T.common.ok) } }, said.suggestedAction?.let { step -> {
        TextButton({
            onClosed()
            step.target.take(app, perform)
        }) { Text(step.label) }
    } }, title = said.title, text = said.text.ifEmpty { null })
}

/** Says that something is done. */
@Composable
fun NoticeDialog(text: String, onClosed: () -> Unit) = Dialog(onClosed, { TextButton(onClosed) { Text(T.common.ok) } }, title = text.substringBefore('\n'), text = text.substringAfter('\n', "").trim().ifEmpty { null })

/** Asks before something that can't be undone. */
@Composable
fun ConfirmDialog(title: String, message: String? = null, button: String, destructive: Boolean = true, onClosed: () -> Unit, cancel: String = T.common.cancel, /** Another way to go on. */ other: Pair<String, () -> Unit>? = null, onConfirm: () -> Unit) {
    Dialog(onClosed, {
        TextButton({
            onClosed()
            onConfirm()
        }) { Text(button, color = if (destructive) palette.destructive else palette.link) }
    }, {
        TextButton(onClosed) { Text(cancel) }
        if (other != null) TextButton({
            onClosed()
            other.second()
        }) { Text(other.first, color = if (destructive) palette.destructive else palette.link) }
    }, title, message)
}

/** Asks for a short text. */
@Composable
fun TextPromptDialog(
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
        title = {
            TouchIndicators.ShowInDialog()
            Text(title, style = Fonts.title3.semibold)
        },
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
        modifier = Modifier.edged(AlertDialogDefaults.shape), containerColor = palette.sheet,
    )
}

@Composable
private fun Dialog(onClosed: () -> Unit, confirm: @Composable () -> Unit, dismiss: (@Composable () -> Unit)? = null, title: String, text: String?) = AlertDialog(
    onClosed, confirm, dismissButton = dismiss, title = {
        TouchIndicators.ShowInDialog()
        Text(title, style = Fonts.title3.semibold)
    },
    modifier = Modifier.edged(AlertDialogDefaults.shape), text = text?.let { { Text(it, style = Fonts.subheadline) } }, containerColor = palette.sheet, textContentColor = palette.muted,
)
