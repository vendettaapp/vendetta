package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

sealed interface PasswordPurpose {
    data object Open : PasswordPurpose
    /** `remove` is there if a password is set. */
    class Set(val remove: (suspend () -> Unit)?) : PasswordPurpose
}

/**
 * Asks for the password of a backup, or for a new one that is typed twice. `submit` returns whether the password is right. The sheet stays open until it is.
 */
// parity: backup.password
@Composable
fun BackupPasswordSheet(purpose: PasswordPurpose, onClosed: () -> Unit, submit: suspend (String) -> Boolean) {
    var isBusy by remember { mutableStateOf(false) }
    Sheet(onClosed, preventsDismissal = isBusy) { close ->
        val app = app
        var password by remember { mutableStateOf("") }
        var repeated by remember { mutableStateOf("") }
        var wrongAttempts by remember { mutableIntStateOf(0) }
        var error by remember { mutableStateOf<CoreException?>(null) }
        var confirmsRemoval by remember { mutableStateOf(false) }
        val isNew = purpose is PasswordPurpose.Set
        val isDifferent = isNew && repeated.isNotEmpty() && !password.startsWith(repeated)
        val isReady = password.isNotEmpty() && (!isNew || password == repeated) && !isBusy
        fun run(work: suspend () -> Boolean) {
            isBusy = true
            app.scope.launch {
                var isDone = false
                error = failure { isDone = work() }
                isBusy = false
                if (isDone) onClosed() else if (error == null) {
                    password = ""
                    wrongAttempts += 1
                }
            }
        }
        val send = { if (isReady) run { submit(password) } }
        SheetBar(T.backup.backupPassword, leading = { BarTextButton(T.common.cancel, !isBusy, close) }, trailing = {
            if (isBusy) CircularProgressIndicator(Modifier.padding(end = 16.dp).size(20.dp), strokeWidth = 2.dp)
            else BarTextButton(if (isNew) T.common.save else T.series.open, isReady, send)
        })
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Sizes.margin).padding(top = 8.dp, bottom = 24.dp), Arrangement.spacedBy(8.dp)) {
            @Composable
            fun PasswordField(value: String, hint: String, isFirst: Boolean, action: ImeAction, change: (String) -> Unit) = Field(
                value, change, hint, keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = action),
                visual = PasswordVisualTransformation(), isAsked = isFirst, onSubmit = send,
            )
            // Opens the keyboard again after a wrong password.
            key(wrongAttempts) { PasswordField(password, T.library.password, true, if (isNew) ImeAction.Next else ImeAction.Go) { password = it } }
            if (isNew) PasswordField(repeated, T.backup.repeatPassword, false, ImeAction.Done) { repeated = it }
            Box(Modifier.padding(horizontal = 16.dp)) {
                @Composable
                fun Note(text: String, modifier: Modifier = Modifier) = Text(text, modifier, style = Fonts.footnote, color = palette.muted)
                // The longer text keeps its place, so that the sheet doesn't jump while the user types.
                if (isNew) Note(T.backup.passwordExplained, if (isDifferent) Modifier.alpha(0f).clearAndSetSemantics {} else Modifier)
                if (isDifferent) Note(T.backup.passwordsDiffer) else if (!isNew) Note(if (wrongAttempts > 0) T.backup.wrongPassword else T.backup.passwordNeeded)
            }
            val remove = (purpose as? PasswordPurpose.Set)?.remove
            if (remove != null) Text(
                T.backup.removePassword, Modifier.padding(horizontal = 16.dp).pressable(!isBusy) { confirmsRemoval = true }.padding(vertical = 8.dp),
                style = Fonts.subheadline.semibold, color = palette.destructive,
            )
            if (confirmsRemoval && remove != null) ConfirmDialog(T.backup.removePasswordQuestion, T.backup.removePasswordText, T.backup.removePassword, onClosed = { confirmsRemoval = false }) {
                run {
                    remove()
                    true
                }
            }
        }
        ErrorDialog(error) { error = null }
    }
}
