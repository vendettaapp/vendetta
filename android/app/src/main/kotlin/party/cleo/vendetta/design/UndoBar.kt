package party.cleo.vendetta.design

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T

/** Says what was just done, and takes it back. Goes away by itself. */
// parity: app.undo
@Composable
fun UndoBar(app: AppModel) {
    val step = app.undoable
    val access = LocalAccessibilityManager.current
    LaunchedEffect(step) {
        if (step == null) return@LaunchedEffect
        // Some people set their device to leave more time for such things.
        delay(access?.calculateRecommendedTimeoutMillis(6_000, containsText = true, containsControls = true) ?: 6_000)
        app.undoable = null
    }
    // Above the tabs, which the settings don't have.
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(bottom = if (app.sheet == null) 92.dp else 12.dp), Alignment.BottomCenter) {
        AnimatedContent(step, transitionSpec = { slideInVertically { it / 2 } + fadeIn() togetherWith slideOutVertically { it / 2 } + fadeOut() }, contentAlignment = Alignment.Center) { shown ->
            if (shown == null) return@AnimatedContent
            Row(
                Modifier.padding(horizontal = Sizes.margin).shadow(6.dp, palette.control).background(palette.sheet, palette.control).border(0.5.dp, palette.border, palette.control)
                    .heightIn(min = 48.dp).padding(start = 20.dp, end = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(shown.label(), Modifier.weight(1f, fill = false), style = Fonts.subheadline, maxLines = 1, overflow = TextOverflow.Ellipsis)
                TextButton(app::takeBack) { Text(T.undo.undo, style = Fonts.subheadline.semibold, color = palette.link) }
            }
        }
    }
}
