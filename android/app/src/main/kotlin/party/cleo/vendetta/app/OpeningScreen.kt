package party.cleo.vendetta.app

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import party.cleo.vendetta.core.migrationProgress
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.palette

/** Shown while the library opens. It stays empty unless a migration runs for more than half a second. */
// parity: app.updating
@Composable
fun OpeningScreen() {
    var progress by remember { mutableStateOf<Float?>(null) }
    LaunchedEffect(Unit) {
        delay(500)
        // The texts were loaded before the core knew the language.
        if (migrationProgress() != null) Texts.reload()
        while (true) {
            migrationProgress()?.let { progress = it.toFloat() }
            delay(100)
        }
    }
    val shownProgress = progress ?: return
    Themed(Palette.plain(isDark = isSystemInDarkTheme())) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.safeDrawingPadding().wrapContentSize().widthIn(max = 240.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                Text(T.app.updatingYourLibrary, style = Fonts.headline)
                LinearProgressIndicator({ shownProgress }, Modifier.fillMaxWidth(), palette.primary, palette.fill, gapSize = 0.dp, drawStopIndicator = {})
            }
        }
    }
}
