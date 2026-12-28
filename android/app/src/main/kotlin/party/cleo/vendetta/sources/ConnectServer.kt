package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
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
import androidx.core.net.toUri
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalNetwork
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.openSystemSettings
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.Action
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.core.ServerInput
import party.cleo.vendetta.core.ServerKind
import party.cleo.vendetta.core.SourceServer
import party.cleo.vendetta.core.canReuseLogin
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.core.displayUrl
import party.cleo.vendetta.core.isInsecureUrl
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.GroupTitle
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

val ServerKind.tile get() = when (this) {
    ServerKind.KOMGA -> Tile.komga
    ServerKind.KAVITA -> Tile.kavita
    ServerKind.SUWAYOMI -> Tile.server
}

fun LazyListScope.connected(server: SourceServer, failed: (CoreException) -> Unit) = group(T.sources.server) {
    row { ValueRow(T.sources.address, displayUrl(server.url)) }
    server.remoteUrl?.let { row { ValueRow(T.servers.awayAddress, displayUrl(it)) } }
    server.userName?.let { row { ValueRow(T.sources.user, it) } }
    row {
        val perform = LocalActionHandler.current
        ButtonRow(T.servers.editServer) { perform.open(Place.Own { ServerScreen(server) }) }
    }
    row {
        val app = app
        var asks by remember { mutableStateOf(false) }
        ButtonRow(T.sources.disconnect, destructive = true) { asks = true }
        if (asks) ConfirmDialog(T.sources.disconnectTheServer, T.sources.linkedSeriesStayLinkedFor, T.sources.disconnect, onClosed = { asks = false }) {
            app.scope.launch { failure { app.disconnect(server.id) }?.let(failed) }
        }
    }
}

/** Adds a server of the user's own, or changes one. */
// parity: sources.servers
@Composable
fun ServerScreen(/** Nothing for a new one. */ server: SourceServer? = null) {
    val back = LocalBack.current
    Screen(if (server == null) T.servers.addServer else T.servers.editServer) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) { item { ConnectServer(server, back) } }
    }
}

/** Where it is and how to get in. */
// parity: sources.server, sources.komga, sources.kavita
@Composable
fun ConnectServer(server: SourceServer?, done: () -> Unit = {}) {
    val app = app
    val perform = LocalActionHandler.current
    var kind by remember { mutableStateOf(server?.kind ?: ServerKind.KOMGA) }
    var address by remember { mutableStateOf(server?.url?.let(::displayUrl).orEmpty()) }
    var remoteAddress by remember { mutableStateOf(server?.remoteUrl?.let(::displayUrl).orEmpty()) }
    var userName by remember { mutableStateOf(server?.userName.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val form = remember(kind) { kind.form() }
    val kinds = remember { app.core.logErrors { availableServerKinds() }.orEmpty() }
    // Its login belongs to the addresses that it was given for.
    val isKnown = server != null && canReuseLogin(server, address, remoteAddress)
    val needsPassword = server?.isDisconnected == false && !isKnown && address.isNotBlank() && (form.userLabel == null || userName.isNotEmpty())
    val forAddress = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri)
    Column {
        if (server == null) Segments(kinds.map { it to it.label() }, kind, Modifier.padding(horizontal = Sizes.margin).padding(top = 12.dp)) {
            kind = it
            error = null
        }
        GroupTitle(T.sources.server)
        Column(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
            Field(address, { address = it }, form.urlExample, keyboard = forAddress)
            form.userLabel?.let { name -> Field(userName, { userName = it }, name, keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = if (form.isUserEmail) KeyboardType.Email else KeyboardType.Text)) }
            if (form.userLabel == null || form.requiresLogin || userName.isNotEmpty()) {
                Field(password, { password = it }, if (isKnown) T.servers.unchanged else form.passwordLabel, keyboard = KeyboardOptions(keyboardType = KeyboardType.Password), visual = PasswordVisualTransformation())
            }
            Field(remoteAddress, { remoteAddress = it }, T.servers.away, keyboard = forAddress)
            val lacks = form.requiresLogin && (form.userLabel != null && userName.isEmpty() || password.isEmpty() && !isKnown)
            Pill(if (isBusy) T.sources.connecting else T.sources.connect, Modifier.fillMaxWidth(), prominent = true, enabled = address.isNotEmpty() && !isBusy && !lacks, height = 48.dp) {
                error = null
                isBusy = true
                app.scope.launch {
                    LocalNetwork.resetPrompt()
                    error = failure { app.connect(ServerInput(kind, address, remoteAddress, userName, password), server?.id) }
                    isBusy = false
                    if (error == null) done()
                }
            }
        }
        Column(Modifier.padding(horizontal = 32.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
            error?.let {
                Text(Texts.joinSentences(it.title, it.detail), style = Fonts.footnote, color = palette.destructive)
                // Everything else is on this screen.
                describeError(it).suggestedAction?.takeIf { step -> step.target is RecoveryTarget.SystemSettings }?.let { step ->
                    Text(step.label, Modifier.pressable { openSystemSettings() }.padding(vertical = 4.dp), style = Fonts.footnote.semibold, color = palette.link)
                }
            }
            if (error == null && address.isNotBlank() && LocalNetwork.isDenied("//${address.substringAfter("://")}".toUri().host.orEmpty())) Text(T.android.asksForHome, style = Fonts.footnote, color = palette.muted)
            if (needsPassword) Text(T.servers.loginAgain, style = Fonts.footnote, color = palette.muted)
            if (isInsecureUrl(address) || isInsecureUrl(remoteAddress)) Text(T.servers.openAddress, style = Fonts.footnote, color = palette.muted)
            if (remoteAddress.isNotEmpty()) Text(T.servers.awayText, style = Fonts.footnote, color = palette.muted)
            Text(form.description, style = Fonts.footnote, color = palette.muted)
            Text(form.websiteLabel, Modifier.pressable { perform(Action.OpenUrl(form.websiteUrl)) }.padding(vertical = 4.dp), style = Fonts.footnote.semibold, color = palette.link)
        }
    }
}
