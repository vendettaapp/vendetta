package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.core.PanelLook

/** Filters, menus and tags, all of one size. */
@Composable
fun ChipBox(on: Boolean = false, color: Color? = null, onHold: (() -> Unit)? = null, onClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) {
    val isOutlined = palette.style.isOutlined && !on && color == null
    val back = color ?: if (on) palette.chosen else if (isOutlined) palette.card else palette.fill.copy(alpha = 0.6f)
    CompositionLocalProvider(
        LocalContentColor provides if (on) palette.onChosen else palette.text,
        LocalTextStyle provides Fonts.footnote.semibold,
    ) {
        Row(
            Modifier.clip(palette.control).background(back)
                .then(if (isOutlined) Modifier.border(1.dp, palette.border, palette.control) else if (on && palette.style.isTinted) Modifier.border(1.dp, palette.primary.copy(alpha = 0.4f), palette.control) else Modifier)
                .then(if (onClick == null && onHold == null) Modifier else Modifier.combinedClickable(onLongClick = onHold, onClick = onClick ?: {}))
                .heightIn(min = Sizes.chip).padding(horizontal = 12.dp),
            Arrangement.spacedBy(6.dp), Alignment.CenterVertically, content = content,
        )
    }
}

@Composable
fun Line(modifier: Modifier = Modifier) = HorizontalDivider(modifier, 0.5.dp, palette.border)

/** Behind a whole screen. In some styles the accent shines softly at its top. */
fun Modifier.page(palette: Palette): Modifier {
    val base = background(palette.background)
    if (!palette.style.hasGlow) return base
    val light = palette.primary.copy(alpha = if (palette.isDark) 0.22f else 0.12f)
    return base.drawBehind { drawRect(Brush.verticalGradient(listOf(light, light.copy(alpha = 0f)), 0f, 300.dp.toPx())) }
}

/** Every other row, in styles that have no lines between them. */
fun Modifier.striped(index: Int, palette: Palette) = if (palette.style.isStriped && index % 2 == 1) background(palette.card) else this

/** A box around things that belong together. */
fun Modifier.panel(palette: Palette, tint: Color? = null): Modifier {
    val shape = palette.panel
    return when (palette.style.panel) {
        PanelLook.FILLED -> clip(shape).background(tint?.copy(alpha = 0.14f) ?: palette.card)
        PanelLook.OUTLINED -> clip(shape).background(palette.card).background(tint?.copy(alpha = 0.2f) ?: Color.Transparent).border(1.dp, tint?.copy(alpha = 0.7f) ?: palette.border, shape)
        PanelLook.PLAIN -> if (tint == null) this else clip(shape).background(tint.copy(alpha = 0.14f))
    }
}

/** A box whose sides lean to the right. */
class Slanted(private val slant: Dp) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = with(density) {
        Outline.Generic(Path().apply {
            moveTo(slant.toPx(), 0f)
            lineTo(size.width, 0f)
            lineTo(size.width - slant.toPx(), size.height)
            lineTo(0f, size.height)
            close()
        })
    }
}

/** Pictures need a box around them also in styles that have none. */
@Composable
fun Modifier.solid() = if (palette.style.panel == PanelLook.PLAIN) background(palette.card) else this
