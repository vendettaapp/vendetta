package party.cleo.vendetta.app

import android.os.SystemClock
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import party.cleo.vendetta.core.migrationProgress
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.palette

/**
 * Shown while the library opens. It stays empty at first, so that a normal start doesn't flash: a migration shows after half a second, and
 * anything else that takes long after two, such as a library that something else is using.
 */
// parity: app.updating
@Composable
fun OpeningScreen() {
    var progress by remember { mutableStateOf<Float?>(null) }
    var takesLong by remember { mutableStateOf(false) }
    // Ends with this screen, as soon as the library is open or can't be opened.
    LaunchedEffect(Unit) {
        val start = SystemClock.elapsedRealtime()
        delay(500)
        while (true) {
            val current = migrationProgress()
            val isLate = SystemClock.elapsedRealtime() - start >= 2000
            // The texts were loaded before the core knew the language.
            if (current != null || isLate) Texts.reload()
            if (current != null) progress = current.toFloat()
            if (isLate) takesLong = true
            delay(100)
        }
    }
    val shownProgress = progress
    if (shownProgress == null && !takesLong) return
    Themed(Palette.plain(isDark = isSystemInDarkTheme())) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.safeDrawingPadding().wrapContentSize().widthIn(max = 240.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                val title = if (shownProgress != null) T.app.updatingYourLibrary else T.app.openingLibrary
                Text(title, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = Fonts.headline, textAlign = TextAlign.Center)
                if (shownProgress == null) CircularProgressIndicator(Modifier.size(24.dp), palette.mark, 3.dp)
                else LinearProgressIndicator({ shownProgress }, Modifier.fillMaxWidth(), palette.mark, palette.fill, gapSize = 0.dp, drawStopIndicator = {})
            }
        }
    }
}
