package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.openSystemSettings
import party.cleo.vendetta.app.title
import party.cleo.vendetta.comments.CommentsSettings
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.ReaderScope
import party.cleo.vendetta.core.ReaderSettingsPage
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.SettingsScreen
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.group
import party.cleo.vendetta.downloads.DownloadsScreen
import party.cleo.vendetta.library.SendProgressBar
import party.cleo.vendetta.library.rememberSendProgress
import party.cleo.vendetta.sources.SourcesScreen

/** Everything that can be set, behind the tracker's icon. */
// parity: settings.order, settings.search
@Composable
fun SettingsMenu(close: () -> Unit) {
    val app = app
    val perform = LocalActionHandler.current
    var query by kept("query") { mutableStateOf("") }
    val open = { screen: SettingsScreen, part: ReaderSettingsPage?, row: String? -> perform.open(Place.Settings(screen, part, row)) }
    val sending = rememberSendProgress()
    Screen(T.settings.settings, leading = {}, actions = { BarTextButton(T.common.done, onClick = close) }, below = { SearchField(query, { query = it }, T.settings.searchSettings) }) { padding ->
        // The core can't say when a setting changes.
        val hits = remember(query, AppSettings.revision, ReaderSettings.revision) { app.core.logErrors { searchSettings(query, app.tracker.id, AppLock.authenticationName) }.orEmpty() }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (query.isNotBlank()) {
                if (hits.isEmpty()) return@LazyColumn item { NoResults(query) }
                return@LazyColumn group {
                    hits.forEach { hit ->
                        row(hasTile = true) { LinkRow(hit.title, hit.screen.tile, note = hit.path.takeIf { it != hit.title }) { open(hit.screen, hit.part, hit.row) } }
                    }
                }
            }
            sending?.let { progress ->
                group {
                    row {
                        FormRowLayout(onClick = { perform.open(Place.Own { ActivityScreen() }) }) {
                            Column(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
                                Text(T.library.changesWaiting((progress.total - progress.sent).toInt()))
                                SendProgressBar(progress)
                            }
                        }
                    }
                }
            }
            trackerRows(app, perform, close)
            group {
                row(hasTile = true) {
                    SwitchRow(
                        T.settings.privateReading, AppSettings.options.isPrivate, detail = T.settings.leavesNoHistoryAndNo,
                        tile = Tile(R.drawable.ic_visibility_off_fill, SettingsScreen.PRIVACY.tile.color),
                    ) { on -> AppSettings.update { it.copy(isPrivate = on) } }
                }
            }
            app.core.settingsMenu().forEach { group ->
                group(group.title) {
                    group.screens.forEach { screen ->
                        val badge = app.extensionUpdates.takeIf { screen == SettingsScreen.SOURCES && it > 0 }
                        row(hasTile = true) { LinkRow(Texts.observed(screen.label()), screen.tile, detail = badge?.toString()) { open(screen, null, null) } }
                    }
                }
            }
        }
    }
}

private val SettingsScreen.tile
    get() = Tile(
        when (this) {
            SettingsScreen.TRACKER -> R.drawable.ic_library_books_fill
            SettingsScreen.GENERAL -> R.drawable.ic_settings_fill
            SettingsScreen.APPEARANCE -> R.drawable.ic_palette_fill
            SettingsScreen.LIBRARY -> R.drawable.ic_library_books_fill
            SettingsScreen.READER -> R.drawable.ic_book_fill
            SettingsScreen.SOURCES -> R.drawable.ic_extension_fill
            SettingsScreen.COMMENTS -> R.drawable.ic_forum_fill
            SettingsScreen.DOWNLOADS -> R.drawable.ic_download_for_offline_fill
            SettingsScreen.NOTIFICATIONS -> R.drawable.ic_notifications_unread_fill
            SettingsScreen.PRIVACY -> R.drawable.ic_front_hand_fill
            SettingsScreen.BACKUP -> R.drawable.ic_settings_backup_restore
            SettingsScreen.STORAGE -> R.drawable.ic_hard_drive_fill
            SettingsScreen.DEBUG -> R.drawable.ic_bug_report_fill
            SettingsScreen.ABOUT -> R.drawable.ic_info_i
        },
        color(color()) ?: Color.Gray,
    )

@Composable
fun SettingsDestination(screen: SettingsScreen, part: ReaderSettingsPage?, row: String?, done: () -> Unit) = when (screen) {
    SettingsScreen.TRACKER -> TrackerScreen(app.tracker.id, row, done)
    SettingsScreen.GENERAL, SettingsScreen.APPEARANCE, SettingsScreen.LIBRARY, SettingsScreen.PRIVACY, SettingsScreen.DEBUG ->
        screen.page()?.let { FormScreen(Texts.observed(screen.label()), FormKind.Page(it), row) } ?: Unit
    SettingsScreen.NOTIFICATIONS -> NotificationSettings(Texts.observed(screen.label()), row)
    SettingsScreen.READER -> (part ?: ReaderSettingsPage.MAIN).let { FormScreen(Texts.observed(it.label()), FormKind.Reader(ReaderScope.All, ReaderMode.AUTOMATIC, it), row) }
    SettingsScreen.SOURCES -> SourcesScreen()
    SettingsScreen.COMMENTS -> CommentsSettings()
    SettingsScreen.DOWNLOADS -> DownloadsScreen(row)
    SettingsScreen.BACKUP -> BackupScreen(row)
    SettingsScreen.STORAGE -> StorageScreen()
    SettingsScreen.ABOUT -> AboutScreen()
}

/** The general settings at the switch for it. */
@Composable
fun MatureContentSettingScreen() = FormScreen(Texts.observed(SettingsScreen.GENERAL.label()), FormKind.Page(SettingsPage.GENERAL), "matureContent")

/** When Android holds them back, nothing arrives, and it looks as if the app had forgotten it. */
// parity: notifications.blocked
@Composable
private fun NotificationSettings(title: String, row: String?) {
    var isBlocked by remember { mutableStateOf(false) }
    val isOn = AppSettings.options.notifiesNewChapters
    LifecycleResumeEffect(isOn) {
        isBlocked = isOn && Notifications.isBlocked
        onPauseOrDispose {}
    }
    FormScreen(title, FormKind.Page(SettingsPage.NOTIFICATIONS), row, first = {
        if (isBlocked) group(footer = T.android.notificationsAreTurnedOff) { row { ButtonRow(T.failures.systemSettings) { openSystemSettings() } } }
    })
}
