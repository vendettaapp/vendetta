package party.cleo.vendetta.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.LocalNetwork
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.openSystemSettings
import party.cleo.vendetta.app.sentences
import party.cleo.vendetta.core.BackupServer
import party.cleo.vendetta.core.BackupServerInput
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.RecoveryTarget
import party.cleo.vendetta.core.ServerBackup
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.core.displayUrl
import party.cleo.vendetta.core.isInsecureUrl
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Field
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.GroupTitle
import party.cleo.vendetta.design.LabelAndValue
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** The user's own server that backups are copied to, and the backups on it. */
// parity: backup.server
@Composable
fun BackupServerScreen() {
    val app = app
    val perform = LocalActionHandler.current
    var server by remember { mutableStateOf<BackupServer?>(null) }
    /** Null while they load. */
    var backups by remember { mutableStateOf<List<ServerBackup>?>(null) }
    /** Why they couldn't be loaded. */
    var listError by remember { mutableStateOf<CoreException?>(null) }
    var isLoaded by remember { mutableStateOf(false) }
    var isEditing by remember { mutableStateOf(false) }
    var isWorking by remember { mutableStateOf(false) }
    var confirmsStop by remember { mutableStateOf(false) }
    /** A backup that needs a password first. */
    var sealedFile by kept("sealedFile") { mutableStateOf<ByteArray?>(null) }
    var report by kept("report") { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    suspend fun <T> request(work: suspend Vendetta.() -> T) = withContext(Dispatchers.IO) { app.core.work() }
    suspend fun reload() {
        server = app.runInBackground { backupServer() }
        isLoaded = true
        if (server == null) return
        backups = null
        listError = failure { backups = request { fetchServerBackups() } }
    }
    fun attempt(scope: CoroutineScope = app.scope, work: suspend () -> Unit) {
        isWorking = true
        scope.launch {
            error = failure(work)
            isWorking = false
        }
    }
    /** Shows what is in it, or asks for its password first. */
    suspend fun open(file: ByteArray, password: String?): Boolean {
        val backup = app.runInBackground { unsealBackup(file, password) } ?: return false
        val summary = app.runInBackground { describeBackup(backup) }
        perform.open(Place.Own {
            val back = LocalBack.current
            RestoreScreen(backup, summary, null) { text ->
                report = text
                back()
            }
        })
        return true
    }
    /** Ends with this page, because what it does afterwards opens another one. */
    val pageScope = rememberCoroutineScope()
    LaunchedEffect(Unit) { error = failure { reload() } }

    // From the form, it goes back to the server that is connected.
    val leave = LocalBack.current
    val back = { if (isEditing) isEditing = false else leave() }
    BackHandler(isEditing) { isEditing = false }
    CompositionLocalProvider(LocalBack provides back) {
        Screen(T.backup.backupServer, actions = { if (isWorking) CircularProgressIndicator(Modifier.padding(end = 16.dp).size(20.dp), strokeWidth = 2.dp) }) { padding ->
            LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
                val connected = server
                if (!isLoaded) return@LazyColumn
                if (connected == null || isEditing) {
                    item {
                        BackupServerForm(connected) {
                            isEditing = false
                            attempt {
                                server = app.runInBackground { backupServer() }
                                request { copyBackupToServer(Dates.clock) }
                                reload()
                            }
                        }
                    }
                    return@LazyColumn
                }
                group(footer = connected.failure?.let { T.backup.copyingFails(Dates.dateAndTime(it.since, isShort = true), it.reason) }) {
                    row { ValueRow(T.sources.address, displayUrl(connected.url)) }
                    if (connected.userName.isNotEmpty()) row { ValueRow(T.sources.user, connected.userName) }
                    row { ValueRow(T.backup.lastCopied, connected.lastCopied?.let { Dates.dateAndTime(it, isShort = true) } ?: T.backup.noneYet) }
                    row {
                        ButtonRow(T.backup.testConnection, enabled = !isWorking) {
                            attempt {
                                request { checkBackupServer() }
                                report = T.backup.connectionWorks
                            }
                        }
                    }
                    row { ButtonRow(T.backup.changeServer, enabled = !isWorking) { isEditing = true } }
                    row { ButtonRow(T.backup.stopCopying, destructive = true, enabled = !isWorking) { confirmsStop = true } }
                }
                group(T.backup.onTheServer, T.backup.onTheServerText) {
                    val found = backups
                    listError?.let {
                        row { FormRowLayout { Text(it.sentences, color = palette.muted) } }
                        row { ButtonRow(T.common.tryAgain, enabled = !isWorking) { attempt { reload() } } }
                        return@group
                    }
                    if (found.isNullOrEmpty()) row { FormRowLayout { Text(if (found == null) T.page.loading else T.backup.noneYet, color = palette.muted) } }
                    found.orEmpty().forEach { backup ->
                        row {
                            val load = {
                                attempt(pageScope) {
                                    val file = request { fetchServerBackup(backup.name) }
                                    if (!open(file, null)) sealedFile = file
                                }
                            }
                            FormRowLayout(onClick = load.takeIf { !isWorking }) {
                                LabelAndValue(Dates.dateAndTime(backup.createdAt, isShort = true), backup.size?.let { Texts.size(it.toLong()) }.orEmpty(), Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
        }
    }
    if (confirmsStop) ConfirmDialog(T.backup.stopCopyingQuestion, T.backup.stopCopyingText, T.backup.stopCopying, onClosed = { confirmsStop = false }) {
        attempt {
            app.runInBackground { disconnectBackupServer() }
            server = null
            backups = null
        }
    }
    sealedFile?.let { file -> BackupPasswordSheet(PasswordPurpose.Open, { sealedFile = null }) { password -> open(file, password) } }
    report?.let { NoticeDialog(it) { report = null } }
    ErrorDialog(error) { error = null }
}

@Composable
private fun BackupServerForm(server: BackupServer?, done: () -> Unit) {
    val app = app
    var address by remember { mutableStateOf(server?.url?.let(::displayUrl).orEmpty()) }
    var userName by remember { mutableStateOf(server?.userName.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    Column {
        GroupTitle(T.sources.server)
        Column(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
            Field(address, { address = it }, "cloud.example/remote.php/dav/files/me/Vendetta", keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri))
            Field(userName, { userName = it }, T.sources.user, keyboard = KeyboardOptions(autoCorrectEnabled = false))
            Field(password, { password = it }, if (server == null) T.sources.password else T.servers.unchanged, keyboard = KeyboardOptions(keyboardType = KeyboardType.Password), visual = PasswordVisualTransformation())
            Pill(if (isBusy) T.sources.connecting else T.sources.connect, Modifier.fillMaxWidth(), prominent = true, enabled = address.isNotEmpty() && !isBusy, height = 48.dp) {
                error = null
                isBusy = true
                app.scope.launch {
                    LocalNetwork.resetPrompt()
                    error = failure { withContext(Dispatchers.IO) { app.core.connectBackupServer(BackupServerInput(address, userName, password)) } }
                    isBusy = false
                    if (error == null) done()
                }
            }
        }
        Column(Modifier.padding(horizontal = 32.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
            error?.let {
                Text(it.sentences, style = Fonts.footnote, color = palette.destructive)
                describeError(it).suggestedAction?.takeIf { step -> step.target is RecoveryTarget.SystemSettings }?.let { step ->
                    Text(step.label, Modifier.pressable { openSystemSettings() }.padding(vertical = 4.dp), style = Fonts.footnote.semibold, color = palette.link)
                }
            }
            if (error == null && address.isNotBlank() && LocalNetwork.isDenied("//${address.substringAfter("://")}".toUri().host.orEmpty())) Text(T.android.asksForHome, style = Fonts.footnote, color = palette.muted)
            if (isInsecureUrl(address)) Text(T.servers.openAddress, style = Fonts.footnote, color = palette.muted)
            Text(T.backup.backupServerText, style = Fonts.footnote, color = palette.muted)
        }
    }
}
