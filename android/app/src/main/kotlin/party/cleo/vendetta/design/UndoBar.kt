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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.traversalIndex
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.Undo

/** The undo bar of the pages. Each [Sheet] has its own. */
// parity: app.undo
@Composable
fun UndoBar(app: AppModel) {
    // Above the tabs, which the settings don't have.
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(bottom = if (app.sheet == null && !isWide) 92.dp else 12.dp), Alignment.BottomCenter) { UndoNotice(app, app.pendingUndo) }
}

/** Says what was just done, and takes it back. Goes away by itself. */
@Composable
private fun UndoNotice(app: AppModel, step: Undo?) {
    val access = LocalAccessibilityManager.current
    LaunchedEffect(step) {
        if (step == null) return@LaunchedEffect
        // Some users set their device to leave more time for such things.
        delay(access?.calculateRecommendedTimeoutMillis(6_000, containsText = true, containsControls = true) ?: 6_000)
        app.dismissUndo()
    }
    AnimatedContent(step, transitionSpec = { slideInVertically { it / 2 } + fadeIn() togetherWith slideOutVertically { it / 2 } + fadeOut() }, contentAlignment = Alignment.Center) { shown ->
        if (shown == null) return@AnimatedContent
        Row(
            Modifier.padding(horizontal = Sizes.margin).raised(6.dp, palette.control).background(palette.sheet, palette.control).border(0.5.dp, palette.border, palette.control)
                .heightIn(min = 48.dp).padding(start = 20.dp, end = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(shown.label(), Modifier.weight(1f, fill = false), style = Fonts.subheadline, maxLines = 3, overflow = TextOverflow.Ellipsis)
            TextButton(app::undoLastChange) { Text(T.undo.undo, style = Fonts.subheadline.semibold, color = palette.link) }
        }
    }
}

/**
 * The content of a sheet with the undo bar below it, which takes its room from the content instead of covering its last buttons.
 * While only half of the sheet is in view, the bar is at the bottom of that half.
 */
@Composable
fun UndoableSheet(isClosing: Boolean, opacity: () -> Float, content: @Composable ColumnScope.() -> Unit) {
    val app = app
    val sheet = remember { Any() }
    // What is behind a sheet that closes offers it again.
    DisposableEffect(isClosing) {
        if (!isClosing) app.openSheets += sheet
        onDispose { app.openSheets -= sheet }
    }
    val insets = WindowInsets.safeDrawing
    val contents = listOf<@Composable () -> Unit>(
        { Column(Modifier.fillMaxWidth(), content = content) },
        {
            // First for screen readers, which would only reach it after a long list otherwise.
            Box(Modifier.fillMaxWidth().graphicsLayer { alpha = opacity() }.semantics { isTraversalGroup = true; traversalIndex = -1f }, Alignment.Center) {
                UndoNotice(app, app.pendingUndo.takeIf { app.openSheets.lastOrNull() === sheet })
            }
        },
    )
    Layout(contents, Modifier.semantics { isTraversalGroup = true }) { (content, bar), constraints ->
        val loose = constraints.copy(minHeight = 0)
        val undo = bar.first().measure(loose)
        val height = if (undo.height == 0) 0 else undo.height + 12.dp.roundToPx()
        val shown = content.first().measure(loose.offset(vertical = -height))
        layout(shown.width, shown.height + height) {
            shown.place(0, 0)
            if (undo.height == 0) return@layout
            val inView = coordinates?.let { it.findRootCoordinates().size.height - insets.getBottom(this@Layout) - it.positionInRoot().y.roundToInt() } ?: Int.MAX_VALUE
            undo.place(0, minOf(shown.height + height, inView).minus(height).coerceAtLeast(0))
        }
    }
}
