package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.ActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Repository
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

fun LazyListScope.repositoriesLink(perform: ActionHandler) = group {
    row { LinkRow(T.trackers.repositories, Tile.repositories) { perform.open(Place.Own { RepositoriesScreen() }) } }
}

/** Where trackers can come from, besides the app itself. */
// parity: trackers.repositories
@Composable
private fun RepositoriesScreen() {
    val app = app
    var repositories by remember { mutableStateOf(app.core.logErrors { repositories() }.orEmpty()) }
    var isAsking by remember { mutableStateOf(false) }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    var trusting by remember { mutableStateOf<Repository?>(null) }
    var removing by remember { mutableStateOf<Repository?>(null) }

    val work: suspend (suspend () -> Unit) -> Unit = { action ->
        isBusy = true
        error = failure(action)
        isBusy = false
        repositories = app.core.logErrors { repositories() }.orEmpty()
    }
    Screen(T.trackers.repositories, refresh = { work { app.updateTrackers(true) } }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group(footer = T.trackers.trackersFromARepositoryCan) {
                repositories.forEach { repository -> row { RepositoryRow(repository, { trusting = repository }) { removing = repository } } }
                row {
                    ButtonRow(T.trackers.addRepository, R.drawable.ic_add, enabled = !isBusy, trailing = { if (isBusy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }) {
                        isAsking = true
                    }
                }
            }
        }
    }
    if (isAsking) {
        TextPromptDialog(
            T.trackers.addRepository2, T.trackers.enterTheRepositorysWebAddress, T.common.add, placeholder = "https://",
            keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri), onClosed = { isAsking = false },
        ) { address -> app.scope.launch { work { app.runInBackground { addRepository(address) } } } }
    }
    trusting?.let { repository ->
        ConfirmDialog(
            T.trackers.trustTheNewKey, T.trackers.newSigner(repository.name),
            T.trackers.trustNewKey, destructive = false, onClosed = { trusting = null },
        ) {
            app.scope.launch {
                work {
                    app.runInBackground { trustRepositoryKey(repository.url) }
                    app.updateTrackers(true)
                }
            }
        }
    }
    removing?.let { repository ->
        ConfirmDialog(T.common.removeQuestion(repository.name), button = T.common.remove, onClosed = { removing = null }) { app.scope.launch { work { app.runInBackground { removeRepository(repository.url) } } } }
    }
    ErrorDialog(error) { error = null }
}

@Composable
private fun RepositoryRow(repository: Repository, confirmKey: () -> Unit, remove: () -> Unit) {
    var isHeld by remember { mutableStateOf(false) }
    Box {
        FormRowLayout(onHold = { isHeld = true }, onClick = { isHeld = true }) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Text(repository.name, style = Fonts.headline)
                Text(repository.url, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(T.counts.trackers(repository.trackerCount.toInt()), style = Fonts.caption, color = palette.muted)
                    val color = if (repository.hasChangedKey) palette.star else palette.muted
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Symbol(if (repository.hasChangedKey) R.drawable.ic_warning_fill else if (repository.isSigned) R.drawable.ic_verified_fill else R.drawable.ic_verified, size = 14.dp, tint = color)
                        Text(if (repository.hasChangedKey) T.trackers.signingKeyChanged else if (repository.isSigned) T.trackers.signed else T.trackers.notSigned, style = Fonts.caption, color = color)
                    }
                }
            }
        }
        MenuList(isHeld, { isHeld = false }) {
            if (repository.hasChangedKey) Item(T.android.trustNewKey, R.drawable.ic_verified) { confirmKey() }
            Item(T.common.remove, R.drawable.ic_delete, destructive = true) { remove() }
        }
    }
}
