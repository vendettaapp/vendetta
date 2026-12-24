package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.Action
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SourcePlace
import party.cleo.vendetta.core.SourceServer
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.GroupTitle
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

fun LazyListScope.connected(place: SourcePlace, server: SourceServer, failed: (CoreException) -> Unit) = group(T.sources.server) {
    row { ValueRow(T.sources.address, server.url.replace(Regex("^https?://"), "")) }
    server.user?.let { row { ValueRow(T.sources.user, it) } }
    row {
        val app = app
        var asks by remember { mutableStateOf(false) }
        ButtonRow(T.sources.disconnect, destructive = true) { asks = true }
        if (asks) Confirm(T.sources.disconnectTheServer, T.sources.linkedSeriesStayLinkedFor, T.sources.disconnect, onClosed = { asks = false }) {
            app.scope.launch { failure { app.disconnect(place) }?.let(failed) }
        }
    }
}

// parity: sources.server, sources.komga
fun LazyListScope.connectServer(place: SourcePlace) {
    item { ConnectServer(place) }
}

@Composable
private fun ConnectServer(place: SourcePlace) {
    val isKomga = place == SourcePlace.KOMGA
    val app = app
    val perform = LocalPerform.current
    var address by remember { mutableStateOf("") }
    var user by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    Column {
        GroupTitle(T.sources.server)
        Column(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
            Field(address, { address = it }, if (isKomga) "192.168.1.10:25600" else "192.168.1.10:4567", keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri))
            Field(user, { user = it }, if (isKomga) T.servers.email else T.sources.userNameIfItHas, keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = if (isKomga) KeyboardType.Email else KeyboardType.Text))
            if (isKomga || user.isNotEmpty()) Field(password, { password = it }, T.sources.password, keyboard = KeyboardOptions(keyboardType = KeyboardType.Password), visual = PasswordVisualTransformation())
            Pill(if (isBusy) T.sources.connecting else T.sources.connect, Modifier.fillMaxWidth(), prominent = true, enabled = address.isNotEmpty() && !isBusy && !(isKomga && user.isEmpty()), height = 48.dp) {
                error = null
                isBusy = true
                app.scope.launch {
                    error = failure { app.connect(place, address, user, password) }
                    isBusy = false
                }
            }
        }
        Column(Modifier.padding(horizontal = 32.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
            error?.let { Text("${it.title}. ${it.detail}", style = Fonts.footnote, color = palette.destructive) }
            Text(if (isKomga) T.servers.komgaText else T.sources.suwayomiIsAFreeProgram, style = Fonts.footnote, color = palette.muted)
            val site = if (isKomga) "https://komga.org" else "https://github.com/Suwayomi/Suwayomi-Server"
            Text(if (isKomga) T.servers.getKomga else T.sources.getSuwayomi, Modifier.pressable { perform(Action.OpenUrl(site)) }.padding(vertical = 4.dp), style = Fonts.footnote.semibold, color = palette.link)
        }
    }
}
