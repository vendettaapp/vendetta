package party.cleo.vendetta.design

import android.content.res.Configuration
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.core.view.children
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.settings.AppSettings

// The screens of e-readers show grays as a pattern of dots, dark areas leave traces on them, and each movement is a flicker.
// The core makes the colors and shapes for them black and white. What is left are the rules below, which all screens draw with.

// parity: app.eink
val isEink get() = AppSettings.options.usesEink == true

/** A weaker shade. On e-readers, faint ones are left out and all others are as strong as they get. */
fun Color.faded(alpha: Float) = if (!isEink) copy(alpha = alpha) else if (alpha < 0.35f) Color.Transparent else copy(alpha = 1f)
/** For colors that aren't in the palette. The symbol or the words in them have to say enough by themselves. */
fun Color.orBlack() = if (isEink) Color.Black else this
/** Dots on white, which only small drawings may have. */
val EinkGray = Color(0xffc0c0c0)
/** For words and pictures that matter less than those around them. */
fun Modifier.faded(alpha: Float) = if (isEink) this else alpha(alpha)
/** Paler while it can't be tapped. On e-readers, a small symbol falls apart into dots, so it is gone there until it can. Words stay readable in darker dots. */
fun Modifier.available(isAvailable: Boolean, alpha: Float, isSymbol: Boolean = false) =
    if (isAvailable) this else alpha(if (!isEink) alpha else if (isSymbol) 0f else 0.6f)
/** Lies above the page: with a shadow, or a line where that would be dirt. */
fun Modifier.raised(height: Dp, shape: Shape) = if (isEink) edged(shape) else shadow(height, shape)
/** The same for a sheet, which cuts off whatever is outside of it. This is its top. */
fun Modifier.sheetEdge() = if (!isEink) this else drawBehind {
    val (round, bottom) = 28.dp.toPx() to 4000.dp.toPx()
    val edge = Path().apply {
        moveTo(0f, bottom)
        lineTo(0f, round)
        quadraticTo(0f, 0f, round, 0f)
        lineTo(size.width - round, 0f)
        quadraticTo(size.width, 0f, size.width, round)
        lineTo(size.width, bottom)
    }
    drawPath(edge, Color.Black, style = Stroke(3.dp.toPx()))
}
/** Boxes are as white as the page there, so they need an edge to be seen. */
fun Modifier.edged(shape: Shape) = if (isEink) border(1.5.dp, Color.Black, shape) else this

/** Words and symbols that stand on a picture. */
val OnPicture get() = if (isEink) Color.Black else Color.White
/** Around a picture that fills the screen. */
val BehindPicture get() = if (isEink) Color.White else Color.Black
/** Makes a picture dark where words stand on it. */
fun Modifier.shaded(brush: Brush) = if (isEink) this else background(brush)
/** Those words. They get a box below the picture there, as shades would be dots. */
fun Modifier.onPicture() = if (!isEink) this else fillMaxWidth().background(Color.White).drawBehind { drawRect(Color.Black, size = size.copy(height = 1.5.dp.toPx())) }

/** Everything arrives at once there, whatever would lead it. */
object EinkMotion : MotionDurationScale {
    /** What the device has for all apps. */
    var usual = 1f
    override val scaleFactor get() = if (isEink) 0f else usual
}

/** Lists stop where the finger leaves them. */
val EinkScrolling = object : NestedScrollConnection {
    override suspend fun onPreFling(available: Velocity) = if (isEink) available else Velocity.Zero
}

/** From a button until the next touch. */
var isTurnedByButtons = false
/** A list that is already at its top must not be pulled further by a button, because nothing lets go of it again. */
val EinkTop = object : NestedScrollConnection {
    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource) = if (isTurnedByButtons) available else Offset.Zero
}

/** Moves the longest list on the screen by nearly its height, for the buttons beside the screen. Whether there was one. */
fun View.turnListPage(isForward: Boolean): Boolean {
    isTurnedByButtons = true
    val owner = generateSequence(listOf(this)) { views -> views.filterIsInstance<ViewGroup>().flatMap { it.children }.ifEmpty { null } }.flatten().filterIsInstance<ViewRootForTest>().firstOrNull()?.semanticsOwner ?: return false
    val list = owner.getAllSemanticsNodes(mergingEnabled = false).filter { SemanticsProperties.VerticalScrollAxisRange in it.config && SemanticsActions.ScrollBy in it.config }.maxByOrNull { it.boundsInRoot.run { width * height } } ?: return false
    return list.config[SemanticsActions.ScrollBy].action?.invoke(0f, list.boundsInRoot.height * if (isForward) 0.85f else -0.85f) == true
}

/** Letters of another size than the device has, in all windows of the app. */
@Composable
fun EinkTextSize() {
    val activity = MainActivity.current ?: return
    val size = if (isEink) AppSettings.options.textSize.toFloat() else 1f
    LaunchedEffect(activity, size) {
        val config = Configuration(activity.resources.configuration)
        val new = Settings.System.getFloat(activity.contentResolver, Settings.System.FONT_SCALE, 1f) * size
        if (config.fontScale == new) return@LaunchedEffect
        config.fontScale = new
        @Suppress("DEPRECATION") activity.resources.updateConfiguration(config, activity.resources.displayMetrics)
        activity.window.decorView.dispatchConfigurationChanged(config)
    }
}
