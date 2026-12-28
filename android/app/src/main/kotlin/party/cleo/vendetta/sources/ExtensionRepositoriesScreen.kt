package party.cleo.vendetta.sources

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.ExtensionRepository
import party.cleo.vendetta.core.SourceBackend
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

// parity: sources.repositories
@Composable
fun ExtensionRepositoriesScreen(place: SourceBackend, /** Asks for one at once, and goes back when it is there. */ opensAddPrompt: Boolean = false) {
    val app = app
    val back = LocalBack.current
    var repositories by kept("repositories") { mutableStateOf<List<ExtensionRepository>?>(null) }
    var isAsking by rememberSaveable { mutableStateOf(opensAddPrompt) }
    var removing by remember { mutableStateOf<ExtensionRepository?>(null) }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    val load: suspend () -> Unit = { failure { repositories = app.runInBackground { extensionRepositories(place) } }?.let { error = it } }
    val work = { action: suspend () -> Unit ->
        isBusy = true
        app.scope.launch {
            error = failure(action)
            load()
            isBusy = false
        }
        Unit
    }
    LaunchedEffect(Unit) { load() }
    Screen(T.sources.sourceRepositories) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group(
                footer = if (place == SourceBackend.DEVICE) T.sources.runInside else T.sources.runOnServer,
            ) {
                repositories.orEmpty().forEach { repository ->
                    row {
                        var isHeld by remember { mutableStateOf(false) }
                        Box {
                            FormRowLayout(onHold = { isHeld = true }, onClick = { isHeld = true }) {
                                Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                                    Text(repository.name, style = Fonts.headline)
                                    Text(repository.url, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                                }
                            }
                            MenuList(isHeld, { isHeld = false }) {
                                Item(T.common.remove, R.drawable.ic_delete, destructive = true) { removing = repository }
                            }
                        }
                    }
                }
                row {
                    ButtonRow(T.sources.addRepository, R.drawable.ic_add, enabled = !isBusy, trailing = { if (isBusy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }) { isAsking = true }
                }
            }
        }
    }
    removing?.let { repository ->
        ConfirmDialog(T.common.removeQuestion(repository.name), button = T.common.remove, onClosed = { removing = null }) { work { app.runInBackground { removeExtensionRepository(place, repository.url) } } }
    }
    if (isAsking) TextPromptDialog(
        T.sources.addRepository2, T.sources.enterTheAddressOfThe, T.common.add, placeholder = "https://",
        keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri), onClosed = { isAsking = false },
    ) { address ->
        work {
            app.runInBackground {
                addExtensionRepository(place, address)
                // Here, adding it already fetched its list.
                if (place == SourceBackend.SERVER) extensions(place, true)
            }
            if (opensAddPrompt) back()
        }
    }
    ErrorDialog(error) { error = null }
}
