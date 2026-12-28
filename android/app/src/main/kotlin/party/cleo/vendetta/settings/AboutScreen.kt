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
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.License
import party.cleo.vendetta.core.licenses
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.ErrorDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.NoticeDialog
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
    val perform = LocalActionHandler.current
    val context = LocalContext.current
    var isResetting by remember { mutableStateOf(false) }
    var isLooking by remember { mutableStateOf(false) }
    var isNewest by remember { mutableStateOf(false) }
    var isReporting by remember { mutableStateOf(false) }
    var isUpdating by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    Screen(T.settings.about) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            group {
                row { ValueRow("Vendetta", app.core.appVersion()) }
                if (app.core.canCheckForUpdates()) {
                    row {
                        ButtonRow(if (isLooking) T.settings.looking else T.releases.check, enabled = !isLooking, trailing = { if (isLooking) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) }) {
                            isLooking = true
                            app.scope.launch {
                                error = failure {
                                    app.availableUpdate = app.runInBackground { checkForUpdate() }
                                    isNewest = app.availableUpdate == null
                                }
                                isLooking = false
                            }
                        }
                    }
                    row { SwitchRow(T.releases.checkAtStart, AppSettings.options.checksForUpdates) { on -> AppSettings.update { it.copy(checksForUpdates = on) } } }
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
            group(footer = T.settings.reportNeedsAccount) {
                row { ButtonRow(T.community.joinTheDiscord) { Browser.openDiscord(context) } }
                row { ButtonRow(T.settings.reportAProblem) { isReporting = true } }
                row { LinkRow(T.settings.licenses) { perform.open(Place.Own { LicensesScreen() }) } }
            }
            group { row { ButtonRow(T.settings.resetAllSettings, destructive = true) { isResetting = true } } }
        }
    }
    if (isResetting) {
        ConfirmDialog(T.settings.resetAllSettings2, T.settings.yourLibraryCategoriesHistoryLinked, T.settings.reset, onClosed = { isResetting = false }) {
            app.scope.launch {
                // The app may be locked while the phone isn't.
                if (AppSettings.options.usesAppLock && !AppLock.authenticate(T.settings.resetTheSettings)) return@launch
                error = failure { app.core.resetSettings() }
                AppSettings.reload()
            }
        }
    }
    // parity: app.report
    if (isReporting) {
        ConfirmDialog(
            T.settings.reportAProblem, T.log.reportText, T.log.copyAndContinue, destructive = false, onClosed = { isReporting = false },
            other = T.log.continueWithout to { Browser.openReport(context, hasLog = false) },
        ) {
            app.scope.launch {
                Browser.copy(context, Logbook.shortText())
                Browser.openReport(context, hasLog = true)
            }
        }
    }
    if (isNewest) NoticeDialog(T.releases.upToDate) { isNewest = false }
    ErrorDialog(error) { error = null }
}

/** What the app is made with. */
// parity: settings.licences
@Composable
private fun LicensesScreen() {
    val perform = LocalActionHandler.current
    val all = remember { licenses() }
    Screen(T.settings.licenses) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(footer = T.settings.vendettaIsBuiltWithThese) {
                all.forEach { entry ->
                    row {
                        FormRowLayout(onClick = { perform.open(Place.Own { LicenseScreen(entry) }) }) {
                            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                                Text(entry.names.joinToString(), maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(entry.license, style = Fonts.footnote, color = palette.muted)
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
private fun LicenseScreen(entry: License) = Screen(entry.license) { padding ->
    SelectionContainer {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(20.dp)) {
            if (entry.names.size > 1) item { Text(entry.names.joinToString(), Modifier.padding(bottom = 16.dp), style = Fonts.footnote, color = palette.muted) }
            item { Text(entry.text, style = Fonts.caption.copy(fontFamily = FontFamily.Monospace)) }
        }
    }
}
