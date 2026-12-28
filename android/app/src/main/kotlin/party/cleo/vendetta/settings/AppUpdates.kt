package party.cleo.vendetta.settings

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.components.linked
import party.cleo.vendetta.core.AppRelease
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.ReleaseNote
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.palette

/** Once the app is there: a word about the Discord the first time, and later about a newer version. */
// parity: app.updates
@Composable
fun StartupPrompts(app: AppModel) {
    app.availableUpdate?.let { ReleaseSheet(it, app) }
    // First of all, as it is about what everything looks like.
    if (AppSettings.options.asksAboutEink(Build.MANUFACTURER, Build.MODEL)) {
        var isWanted = false
        return ConfirmDialog(T.settings.einkQuestion, T.settings.einkQuestionText, T.settings.einkLook, destructive = false, cancel = T.community.notNow, onClosed = {
            // Whoever closes it another way doesn't want it either, but the button comes after this.
            app.scope.launch { AppSettings.update { it.copy(usesEink = isWanted) } }
        }) { isWanted = true }
    }
    if (app.showsDiscordPrompt) {
        val context = LocalContext.current
        // parity: app.discord
        ConfirmDialog(T.community.joinQuestion, T.community.joinText, T.community.join, destructive = false, cancel = T.community.notNow, onClosed = {
            app.core.logErrors { completeFirstStart() }
            app.showsDiscordPrompt = false
        }) { Browser.openDiscord(context) }
    }
}

/** What a newer version of the app brings, and the way to it. */
@Composable
private fun ReleaseSheet(release: AppRelease, app: AppModel) {
    val context = LocalContext.current
    val skip = { app.core.logErrors { skipRelease(release.version) } }
    // Also when it was swiped away.
    Sheet({
        if (app.availableUpdate != null) skip()
        app.availableUpdate = null
    }) { close ->
        LazyColumn(Modifier.weight(1f, fill = false), contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item { Text(T.releases.isAvailable(version = release.version), Modifier.padding(bottom = 4.dp).semantics { heading() }, style = Fonts.title2.bold) }
            items(release.notes) { ReleaseNoteRow(it) }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 12.dp), Arrangement.spacedBy(Sizes.gap)) {
            Pill(T.releases.dismiss, Modifier.weight(1f), height = 48.dp, onClick = close)
            Pill(T.releases.update, Modifier.weight(1f), prominent = true, height = 48.dp) {
                app.availableUpdate = null
                app.scope.launch {
                    // Also when that fails, it is the user's to update.
                    // parity: backup.before_update
                    failure { app.runInBackground { createLocalBackupBeforeUpdate() } }?.let { Logbook.add(LogLevel.PROBLEM, LogArea.BACKUPS, "No backup before the update: ${it.logText}") }
                    Browser.openExternally(context, release.url)
                }
            }
        }
    }
}

@Composable
private fun ReleaseNoteRow(note: ReleaseNote) = when (note) {
    is ReleaseNote.Heading -> Text(linked(note.text, palette.link), Modifier.padding(top = 10.dp).semantics { heading() }, style = Fonts.headline)
    is ReleaseNote.Item -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("•", Modifier.clearAndSetSemantics {}, style = Fonts.subheadline, color = palette.muted) // not translated
        Column(Modifier.weight(1f)) { Text(linked(note.text, palette.link), style = Fonts.subheadline) }
    }
    is ReleaseNote.Text -> Text(linked(note.text, palette.link), style = Fonts.subheadline)
}
