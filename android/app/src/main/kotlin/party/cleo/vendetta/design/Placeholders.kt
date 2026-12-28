package party.cleo.vendetta.design

import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Dp
import kotlin.math.PI
import kotlin.math.cos
import kotlinx.coroutines.currentCoroutineContext
import party.cleo.vendetta.app.T

// While something loads, its components draw themselves with made-up content, and with bars instead of its words.

/** Whether what is drawn only stands for something that is on its way. */
val LocalIsLoading = staticCompositionLocalOf { false }

/** What stands where words or symbols will be. */
val Palette.placeholderColor get() = if (isEink) text else text.copy(alpha = 0.13f)

/** What would only be a dark box while there is nothing in it. */
@Composable
fun Modifier.hiddenWhileLoading() = if (LocalIsLoading.current) alpha(0f) else this

/** From full to pale and back. The same everywhere at the same time, however late something came on the screen. */
@Composable
private fun pulsingAlpha(): State<Float> = produceState(1f) {
    // Where movement is switched off, they just stand there.
    if (currentCoroutineContext()[MotionDurationScale]?.scaleFactor == 0f) return@produceState
    while (true) withInfiniteAnimationFrameMillis { value = ((1 + cos(it % PULSE_MILLIS / PULSE_MILLIS.toDouble() * 2 * PI)) / 2).toFloat() }
}

private const val PULSE_MILLIS = 1800L

/** Something that only stands for what is on its way: it pulses, nothing in it can be tapped, and it says one thing to screen readers. */
@Composable
fun PlaceholderGroup(modifier: Modifier = Modifier, /** There is another part of it that says so. */ isSilent: Boolean = false, content: @Composable BoxScope.() -> Unit) {
    val strength by pulsingAlpha()
    Box(modifier.graphicsLayer { alpha = if (isEink) 1f else 0.4f + 0.5f * strength }.clearAndSetSemantics { if (!isSilent) contentDescription = T.page.loading2 }) {
        CompositionLocalProvider(LocalIsLoading provides true) { content() }
        // Takes the touches from what is under it. Scrolling still works.
        Box(Modifier.matchParentSize().pointerInput(Unit) {})
    }
}

@Composable
fun Block(height: Dp, modifier: Modifier = Modifier.fillMaxWidth()) = Box(modifier.height(height).background(palette.fill, RoundedCornerShape(minOf(palette.cornerRadius, height / 3))).edged(RoundedCornerShape(minOf(palette.cornerRadius, height / 3))))
