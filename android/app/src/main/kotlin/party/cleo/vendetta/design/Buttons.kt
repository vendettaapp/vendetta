package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/** Gives way a little while it is touched. */
fun Modifier.pressable(enabled: Boolean = true, label: String? = null, onHold: (() -> Unit)? = null, onClick: () -> Unit) =
    combinedClickable(null, GivingWay, enabled, label, onLongClick = onHold, onClick = onClick)

/** Made at the first touch, so that things in lists cost nothing until then. */
private data object GivingWay : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = Look(interactionSource)

    private class Look(private val touches: InteractionSource) : Modifier.Node(), DrawModifierNode {
        private val press = Animatable(0f)
        private var layer: GraphicsLayer? = null

        override fun onAttach() {
            coroutineScope.launch {
                val pressed = mutableSetOf<PressInteraction.Press>()
                touches.interactions.collect {
                    when (it) {
                        is PressInteraction.Press -> pressed += it
                        is PressInteraction.Release -> pressed -= it.press
                        is PressInteraction.Cancel -> pressed -= it.press
                        else -> return@collect
                    }
                    val goal = if (pressed.isEmpty()) 0f else 1f
                    launch { press.animateTo(goal) }
                }
            }
        }

        override fun onDetach() {
            layer?.let(requireGraphicsContext()::releaseGraphicsLayer)
            layer = null
        }

        override fun ContentDrawScope.draw() {
            val amount = press.value
            if (amount == 0f) return drawContent()
            val layer = layer ?: requireGraphicsContext().createGraphicsLayer().also { layer = it }
            layer.record { this@draw.drawContent() }
            layer.alpha = 1 - 0.3f * amount
            layer.scaleX = 1 - 0.02f * amount
            layer.scaleY = layer.scaleX
            drawLayer(layer)
        }
    }
}

/** What buttons with words stand on. */
private fun Modifier.pill(prominent: Boolean, palette: Palette) = clip(palette.control).background(if (prominent) palette.primary else palette.fill)
    .then(if (palette.style.isOutlined && !prominent) Modifier.border(1.dp, palette.border, palette.control) else Modifier)

/** A button with words. */
@Composable
fun Pill(
    text: String, modifier: Modifier = Modifier, @DrawableRes icon: Int? = null, prominent: Boolean = false, enabled: Boolean = true,
    style: TextStyle = Fonts.subheadline.semibold, height: Dp = 40.dp, start: @Composable () -> Unit = {}, end: @Composable () -> Unit = {}, onClick: () -> Unit,
) {
    val front = if (prominent) palette.onPrimary else palette.text
    Row(
        modifier.graphicsLayer { alpha = if (enabled) 1f else 0.5f }.pill(prominent, palette)
            .clickable(enabled, onClick = onClick).heightIn(min = height).padding(horizontal = if (height > 40.dp) 12.dp else 18.dp),
        Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        if (icon != null) Symbol(icon, size = 18.dp, tint = front)
        start()
        Text(text, style = style, color = front, textAlign = TextAlign.Center, maxLines = if (height > 40.dp) 2 else 1, overflow = TextOverflow.Ellipsis)
        end()
    }
}

@Composable
fun RoundAction(label: String, icon: Int, color: Color, enabled: Boolean, onClick: () -> Unit) =
    Symbol(icon, label, Modifier.graphicsLayer { alpha = if (enabled) 1f else 0.3f }.pressable(enabled, onClick = onClick).padding(vertical = 10.dp), 24.dp, color)

