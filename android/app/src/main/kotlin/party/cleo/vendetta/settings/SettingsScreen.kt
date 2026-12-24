package party.cleo.vendetta.settings

import party.cleo.vendetta.app.Texts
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
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.app.title
import party.cleo.vendetta.comments.CommentsSettings
import party.cleo.vendetta.core.ReaderMode
import party.cleo.vendetta.core.SettingsScreen
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Tile
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.group
import party.cleo.vendetta.downloads.DownloadsScreen
import party.cleo.vendetta.library.place
import party.cleo.vendetta.sources.SourcesScreen

/** Everything that can be set, behind the tracker's icon. */
// parity: settings.order, settings.search
@Composable
fun SettingsMenu(close: () -> Unit) {
    val app = app
    val perform = LocalPerform.current
    var query by kept("query") { mutableStateOf("") }
    val open = { screen: SettingsScreen, row: String? -> perform.open(Place.Own { Destination(screen, row, close) }) }
    Screen(T.settings.settings, leading = {}, actions = { BarButton(T.common.done, onClick = close) }, below = { SearchField(query, { query = it }, T.settings.searchSettings) }) { padding ->
        // The core can't say when a setting changes.
        val hits = remember(query, AppSettings.changes) { app.core.quietly { searchSettings(query, app.tracker.id, AppLock.method) }.orEmpty() }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            if (query.isNotBlank()) {
                if (hits.isEmpty()) return@LazyColumn item { NoResults(query) }
                return@LazyColumn group {
                    hits.forEach { hit ->
                        row(hasTile = true) { LinkRow(hit.title, hit.screen.tile, note = hit.place.takeIf { it != hit.title }) { open(hit.screen, hit.row) } }
                    }
                }
            }
            trackerRows(app, perform, close)
            group {
                row(hasTile = true) {
                    SwitchRow(
                        T.settings.privateReading, AppSettings.options.isPrivate, detail = T.settings.leavesNoHistoryAndNo,
                        tile = Tile(R.drawable.ic_visibility_off_fill, SettingsScreen.PRIVACY.tile.color),
                    ) { on -> AppSettings.change { it.copy(isPrivate = on) } }
                }
            }
            app.core.settingsMenu().forEach { group ->
                group(group.title) {
                    group.screens.forEach { screen ->
                        val badge = app.extensionUpdates.takeIf { screen == SettingsScreen.SOURCES && it > 0 }
                        row(hasTile = true) { LinkRow(Texts.said(screen.label()), screen.tile, detail = badge?.toString()) { open(screen, null) } }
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
            SettingsScreen.ABOUT -> R.drawable.ic_info_i
        },
        color(color()) ?: Color.Gray,
    )

@Composable
private fun Destination(screen: SettingsScreen, row: String?, done: () -> Unit) = when (screen) {
    SettingsScreen.TRACKER -> TrackerScreen(app.tracker.id, row, done)
    SettingsScreen.GENERAL, SettingsScreen.APPEARANCE, SettingsScreen.LIBRARY, SettingsScreen.NOTIFICATIONS, SettingsScreen.PRIVACY ->
        screen.page()?.let { FormScreen(Texts.said(screen.label()), FormKind.Page(it), row) } ?: Unit
    SettingsScreen.READER -> FormScreen(Texts.said(screen.label()), FormKind.Reader(null, ReaderMode.AUTOMATIC), row)
    SettingsScreen.SOURCES -> SourcesScreen(app.defaultPlace)
    SettingsScreen.COMMENTS -> CommentsSettings()
    SettingsScreen.DOWNLOADS -> DownloadsScreen(row)
    SettingsScreen.BACKUP -> BackupScreen(row)
    SettingsScreen.STORAGE -> StorageScreen()
    SettingsScreen.ABOUT -> AboutScreen()
}
