package party.cleo.vendetta.settings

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
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.components.linked
import party.cleo.vendetta.core.AppRelease
import party.cleo.vendetta.core.ReleaseNote
import party.cleo.vendetta.design.Confirm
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
fun Greetings(app: AppModel) {
    app.release?.let { ReleaseSheet(it, app) }
    if (app.offersDiscord) {
        val context = LocalContext.current
        // parity: app.discord
        Confirm(T.community.joinQuestion, T.community.joinText, T.community.join, destructive = false, cancel = T.community.notNow, onClosed = {
            app.core.quietly { endFirstStart() }
            app.offersDiscord = false
        }) { Browser.openDiscord(context) }
    }
}

/** What a newer version of the app brings, and the way to it. */
@Composable
private fun ReleaseSheet(release: AppRelease, app: AppModel) {
    val context = LocalContext.current
    val skip = { app.core.quietly { skipRelease(release.version) } }
    // Also when it was swiped away.
    Sheet({
        if (app.release != null) skip()
        app.release = null
    }) { close ->
        LazyColumn(Modifier.weight(1f, fill = false), contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item { Text(T.releases.isAvailable(version = release.version), Modifier.padding(bottom = 4.dp).semantics { heading() }, style = Fonts.title2.bold) }
            items(release.notes) { Line(it) }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 12.dp), Arrangement.spacedBy(Sizes.gap)) {
            Pill(T.releases.dismiss, Modifier.weight(1f), height = 48.dp, onClick = close)
            Pill(T.releases.update, Modifier.weight(1f), prominent = true, height = 48.dp) {
                app.release = null
                Browser.leave(context, release.url)
            }
        }
    }
}

@Composable
private fun Line(note: ReleaseNote) = when (note) {
    is ReleaseNote.Heading -> Text(linked(note.text, palette.link), Modifier.padding(top = 10.dp).semantics { heading() }, style = Fonts.headline)
    is ReleaseNote.Item -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("•", Modifier.clearAndSetSemantics {}, style = Fonts.subheadline, color = palette.muted) // not translated
        Column(Modifier.weight(1f)) { Text(linked(note.text, palette.link), style = Fonts.subheadline) }
    }
    is ReleaseNote.Text -> Text(linked(note.text, palette.link), style = Fonts.subheadline)
}
