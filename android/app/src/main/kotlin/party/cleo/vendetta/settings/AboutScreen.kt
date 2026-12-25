package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Licence
import party.cleo.vendetta.core.licences
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.Notice
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

// parity: settings.about, trackers.updates, app.updates, app.discord
@Composable
fun AboutScreen() {
    val app = app
    val perform = LocalPerform.current
    val context = LocalContext.current
    var isResetting by remember { mutableStateOf(false) }
    var isLooking by remember { mutableStateOf(false) }
    var isNewest by remember { mutableStateOf(false) }
    var isUpdating by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    Screen(T.settings.about) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                row { ValueRow("Vendetta", app.core.appVersion()) }
                if (app.core.findsReleases()) {
                    row {
                        ButtonRow(if (isLooking) T.settings.looking else T.releases.check, enabled = !isLooking, trailing = { if (isLooking) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }) {
                            isLooking = true
                            app.scope.launch {
                                error = failure {
                                    app.release = app.ask { findRelease() }
                                    isNewest = app.release == null
                                }
                                isLooking = false
                            }
                        }
                    }
                    row { SwitchRow(T.releases.checkAtStart, AppSettings.options.checksReleases) { on -> AppSettings.change { it.copy(checksReleases = on) } } }
                }
            }
            group {
                app.trackers.forEach { row { ValueRow(it.name, it.version) } }
                row {
                    ButtonRow(if (isUpdating) T.settings.looking else T.settings.updateTrackers, enabled = !isUpdating, trailing = { if (isUpdating) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }) {
                        isUpdating = true
                        app.scope.launch {
                            error = failure { app.updateTrackers(true) }
                            isUpdating = false
                        }
                    }
                }
            }
            group {
                row { ButtonRow(T.community.joinTheDiscord) { Browser.openDiscord(context) } }
                row { LinkRow(T.settings.licences) { perform.open(Place.Own { LicencesScreen() }) } }
            }
            group(footer = T.settings.whatTheAppDidSince) {
                row { LinkRow(T.settings.log) { perform.open(Place.Own { LogScreen() }) } }
            }
            group { row { ButtonRow(T.settings.resetAllSettings, destructive = true) { isResetting = true } } }
        }
    }
    if (isResetting) {
        Confirm(T.settings.resetAllSettings2, T.settings.yourLibraryCategoriesHistoryLinked, T.settings.reset, onClosed = { isResetting = false }) {
            app.scope.launch {
                // Whoever holds the phone may not be the one who locked it.
                if (AppSettings.options.locks && !AppLock.ask(T.settings.resetTheSettings)) return@launch
                error = failure { app.core.resetSettings() }
                AppSettings.reload()
            }
        }
    }
    if (isNewest) Notice(T.releases.upToDate) { isNewest = false }
    ErrorDialog(error) { error = null }
}

/** What the app is made with. */
// parity: settings.licences
@Composable
private fun LicencesScreen() {
    val perform = LocalPerform.current
    val all = remember { licences() }
    Screen(T.settings.licences) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.settings.vendettaIsBuiltWithThese) {
                all.forEach { licence ->
                    row {
                        FormLine(onClick = { perform.open(Place.Own { LicenceScreen(licence) }) }) {
                            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                                Text(licence.names.joinToString(), maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(licence.licence, style = Fonts.footnote, color = palette.muted)
                            }
                            Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LicenceScreen(licence: Licence) = Screen(licence.licence) { padding ->
    SelectionContainer {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(20.dp)) {
            if (licence.names.size > 1) item { Text(licence.names.joinToString(), Modifier.padding(bottom = 16.dp), style = Fonts.footnote, color = palette.muted) }
            item { Text(licence.text, style = Fonts.caption.copy(fontFamily = FontFamily.Monospace)) }
        }
    }
}
