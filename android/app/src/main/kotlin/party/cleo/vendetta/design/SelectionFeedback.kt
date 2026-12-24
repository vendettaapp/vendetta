package party.cleo.vendetta.design

import android.view.HapticFeedbackConstants
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import party.cleo.vendetta.settings.AppSettings

/** A light tap when `trigger` changes, unless vibrations are off. */
// parity: app.vibrations
@Composable
fun SelectionFeedback(trigger: Any?) {
    val view = LocalView.current
    var known by remember { mutableStateOf(trigger) }
    LaunchedEffect(trigger) {
        if (known != trigger && AppSettings.options.vibrates) view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        known = trigger
    }
}
