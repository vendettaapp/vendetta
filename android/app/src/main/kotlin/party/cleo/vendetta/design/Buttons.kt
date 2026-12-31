package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.node.CompositionLocalConsumerModifierNode
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.currentValueOf
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.ControlLook

/** Gives way a little while it is touched. A screen reader says that holding it opens a menu. */
// parity: app.screen-readers
fun Modifier.pressable(enabled: Boolean = true, label: String? = null, role: Role? = null, onHold: (() -> Unit)? = null, onClick: () -> Unit) =
    combinedClickable(null, PressIndication, enabled, label, role, onHold?.let { T.common.more }, onHold, onClick = onClick)

/** What things that are tapped show unless they give way: a shine under the finger. */
class RippleWithFocus(private val shine: IndicationNodeFactory) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = PressNode(shine.create(interactionSource), interactionSource)
    override fun equals(other: Any?) = other is RippleWithFocus && other.shine == shine
    override fun hashCode() = shine.hashCode()

    private class PressNode(shine: DelegatableNode, touches: InteractionSource) : DelegatingNode() {
        init {
            delegate(shine)
            delegate(FocusRing(touches))
        }
    }
}

/** Around what a keyboard is at. Nothing has that while the screen is touched. */
private class FocusRing(private val touches: InteractionSource) : Modifier.Node(), DrawModifierNode, CompositionLocalConsumerModifierNode {
    private var isOn by mutableStateOf(false)

    override fun onAttach() {
        coroutineScope.launch {
            var focused = 0
            touches.interactions.collect {
                if (it is FocusInteraction.Focus) focused += 1 else if (it is FocusInteraction.Unfocus) focused -= 1
                isOn = focused > 0
            }
        }
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        if (!isOn) return
        val palette = currentValueOf(LocalPalette)
        val width = 2.5.dp.toPx()
        // Small things are round, and buttons in styles where they are.
        val isRound = size.height <= 52.dp.toPx() && (palette.style.controls == ControlLook.CAPSULE || size.width < size.height * 1.2f)
        val corner = CornerRadius(if (isRound) (size.height - width) / 2 else 8.dp.toPx())
        drawRoundRect(palette.link, Offset(width / 2, width / 2), Size(size.width - width, size.height - width), corner, Stroke(width))
    }
}

/** Made at the first touch, so that things in lists cost nothing until then. */
private data object PressIndication : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = PressNode(interactionSource)

    private class PressNode(touches: InteractionSource) : DelegatingNode() {
        init {
            delegate(FocusRing(touches))
            if (!isEink) delegate(ScaleNode(touches))
        }
    }

    private class ScaleNode(private val touches: InteractionSource) : Modifier.Node(), DrawModifierNode {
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

/** What a screen reader says in place of the words inside. With only a description, it would say both. */
fun Modifier.named(name: String?) = if (name == null) this else clearAndSetSemantics { contentDescription = name }

/** What buttons with words stand on. */
private fun Modifier.pill(prominent: Boolean, palette: Palette) = clip(palette.control).background(if (prominent) palette.primary else palette.fill)
    .then(if (palette.style.isOutlined && !prominent) Modifier.border(1.dp, palette.border, palette.control) else Modifier)

/** A button with words. [name] is for screen readers, where the words alone don't say enough. */
@Composable
fun Pill(
    text: String, modifier: Modifier = Modifier, @DrawableRes icon: Int? = null, prominent: Boolean = false, enabled: Boolean = true,
    style: TextStyle = Fonts.subheadline.semibold, height: Dp = 40.dp, name: String? = null,
    start: @Composable () -> Unit = {}, end: @Composable () -> Unit = {}, onClick: () -> Unit,
) {
    val front = if (prominent) palette.onPrimary else palette.text
    Row(
        modifier.available(enabled, 0.5f).pill(prominent, palette)
            .clickable(enabled, role = Role.Button, onClick = onClick).named(name).heightIn(min = height).padding(horizontal = if (height > 40.dp) 12.dp else 18.dp),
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
    Symbol(icon, label, Modifier.available(enabled, 0.3f, isSymbol = true).pressable(enabled, role = Role.Button, onClick = onClick).padding(vertical = 10.dp), 24.dp, color.orBlack())

/** A chosen one, with a part of its neighbors that shows that there is more. */
@Composable
fun Modifier.scrollsIntoView(isOn: Boolean): Modifier {
    val place = remember { BringIntoViewRequester() }
    var width by remember { mutableIntStateOf(0) }
    val margin = with(LocalDensity.current) { 48.dp.toPx() }
    LaunchedEffect(isOn, width > 0) { if (isOn && width > 0) place.bringIntoView(Rect(-margin, 0f, width + margin, 1f)) }
    return bringIntoViewRequester(place).onSizeChanged { width = it.width }
}
