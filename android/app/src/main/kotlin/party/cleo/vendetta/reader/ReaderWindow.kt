package party.cleo.vendetta.reader

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.core.view.ViewCompat
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import kotlinx.coroutines.flow.emptyFlow
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.core.ReaderFrame
import party.cleo.vendetta.core.ScreenHinge
import party.cleo.vendetta.core.ScreenInsets
import party.cleo.vendetta.core.ScreenRect
import party.cleo.vendetta.core.cameraInsets

/** The window for the pages, and the parts of it that the cameras cover. The reader fills it. */
data class ReaderWindow(val frame: ReaderFrame, val cameras: List<ScreenRect>) {
    /** How far a picture at this place has to give way to the cameras. */
    // parity: reader.camera
    fun insets(picture: ScreenRect): ScreenInsets = if (cameras.isEmpty()) NoInsets else cameraInsets(picture, cameras, frame.width, frame.height)
}
private val NoInsets = ScreenInsets(0.0, 0.0, 0.0, 0.0)

/** What is left of the window, with the fold at the same place of the screen. */
fun ReaderFrame.without(insets: ScreenInsets) =
    ReaderFrame(width - insets.left - insets.right, height - insets.top - insets.bottom, pointSize, hinge?.let { ScreenHinge(it.left - insets.left, it.right - insets.left) })

@Composable
fun rememberReaderWindow(size: Size, showsBehindCamera: Boolean): ReaderWindow {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val view = LocalView.current
    // These change when the device is turned, even from one side to the other.
    val cutout = WindowInsets.displayCutout.run { listOf(getLeft(density, direction), getTop(density), getRight(density, direction), getBottom(density)) }
    val cameras = remember(cutout, size, LocalConfiguration.current, showsBehindCamera) {
        val rects = if (showsBehindCamera) null else ViewCompat.getRootWindowInsets(view)?.displayCutout?.boundingRects
        rects.orEmpty().map { ScreenRect(it.left.toDouble(), it.top.toDouble(), it.right.toDouble(), it.bottom.toDouble()) }
    }
    val hinge = currentHinge()
    return remember(size, density, hinge, cameras) { ReaderWindow(ReaderFrame(size.width.toDouble(), size.height.toDouble(), density.density.toDouble(), hinge), cameras) }
}

/** A fold from the top to the bottom of the window. Null while the device is folded, and on all others. */
// parity: reader.unfolded
@Composable
private fun currentHinge(): ScreenHinge? {
    val activity = MainActivity.current
    val layout by remember(activity) { activity?.let { WindowInfoTracker.getOrCreate(it).windowLayoutInfo(it) } ?: emptyFlow() }.collectAsState(null)
    val fold = layout?.displayFeatures?.firstNotNullOfOrNull { feature -> (feature as? FoldingFeature)?.takeIf { it.orientation == FoldingFeature.Orientation.VERTICAL } }
    return fold?.bounds?.let { ScreenHinge(it.left.toDouble(), it.right.toDouble()) }
}
