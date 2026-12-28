package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.FormQuestion
import party.cleo.vendetta.core.LogServerStatus
import party.cleo.vendetta.core.logServerStatus
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Sends the log to a computer while it is written, where `scripts/log-server.ts` shows it. A link can suggest an address, but only fills it in. */
// parity: settings.log-server
@Composable
fun LogServerScreen(suggestedAddress: String? = null) {
    val core = app.core
    val options = AppSettings.options
    var address by remember { mutableStateOf(if (options.sendsLog) options.logServer else suggestedAddress ?: options.logServer) }
    var question by remember { mutableStateOf<FormQuestion?>(null) }
    var status by remember { mutableStateOf<LogServerStatus?>(null) }
    val set = { isOn: Boolean ->
        core.showErrors { setLogServer(address, isOn) }
        AppSettings.reload()
        if (AppSettings.options.sendsLog) address = AppSettings.options.logServer
        status = logServerStatus()
    }
    LaunchedEffect(Unit) {
        while (true) {
            status = logServerStatus()
            // It turned itself off.
            if (status == null && AppSettings.options.sendsLog) AppSettings.reload()
            delay(1000)
        }
    }
    Screen(T.log.sendToComputer) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.log.logServerHelp(command = "bun scripts/log-server.ts")) {
                row {
                    if (options.sendsLog) ValueRow(T.log.address, options.logServer)
                    else Field(address, { address = it }, T.log.address, Modifier.padding(horizontal = 16.dp, vertical = 8.dp), keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done))
                }
                row { SwitchRow(T.log.sendToComputer, options.sendsLog, enabled = address.isNotBlank()) { isOn -> if (isOn) question = core.showErrors { logServerQuestion() } else set(false) } }
                status?.takeIf { options.sendsLog }?.let { status ->
                    row {
                        FormRowLayout {
                            Symbol(if (status.isConnected) R.drawable.ic_check_circle else R.drawable.ic_info, size = 20.dp, tint = palette.muted)
                            Text(status.text, color = palette.muted)
                        }
                    }
                }
            }
        }
    }
    question?.let { ConfirmDialog(it.title, it.message, it.button, destructive = false, onClosed = { question = null }) { set(true) } }
}
