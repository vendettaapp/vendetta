package party.cleo.vendetta.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import party.cleo.vendetta.R
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.ArrowDirection
import party.cleo.vendetta.core.FormOption
import party.cleo.vendetta.core.Illustration as Drawing
import party.cleo.vendetta.core.IllustrationColor
import party.cleo.vendetta.core.IllustrationShape
import party.cleo.vendetta.design.EinkGray
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.hex
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.library.color

/** A small drawing of what a choice does, inside the outline of a phone. The core says what is on it. */
// parity: app.pictures, reader.tap-zones
@Composable
fun IllustrationView(picture: Drawing, height: Dp = 108.dp, isChosen: Boolean = false) {
    // On its side it would be much wider than the others.
    val size = if (picture.isWide) (height * 0.82f).let { it to it * 0.6f } else height * 0.6f to height
    val shape = RoundedCornerShape(height * 0.09f)
    val outline = if (isChosen) Modifier.border(2.5.dp, palette.link, shape) else Modifier.border(1.5.dp, palette.text.faded(0.35f), shape)
    val background = picture.colors["background"]?.let(::color) ?: palette.background
    IllustrationShapes(picture, Modifier.size(size.first, size.second).clip(shape).background(background).then(outline))
}

/** What is on it, without a phone around it. */
@Composable
fun IllustrationShapes(picture: Drawing, modifier: Modifier) {
    val own = remember(picture) { picture.colors.mapNotNull { (name, hex) -> color(hex)?.let { name to it } }.toMap() }
    val palette = palette
    val measurer = rememberTextMeasurer()
    val arrows = ArrowDirection.entries.associateWith {
        painterResource(when (it) {
            ArrowDirection.LEFT -> R.drawable.ic_arrow_back
            ArrowDirection.RIGHT -> R.drawable.ic_arrow_forward
            ArrowDirection.UP -> R.drawable.ic_arrow_upward
            ArrowDirection.DOWN -> R.drawable.ic_arrow_downward
        })
    }
    val text = own["text"] ?: palette.text
    val accent = own["primary"] ?: palette.link
    fun color(tone: IllustrationColor) = when (tone) {
        IllustrationColor.PAGE -> own["card"] ?: if (isEink) Color.White else palette.muted.copy(alpha = 0.55f)
        IllustrationColor.MUTED -> own["mutedText"]?.copy(alpha = 0.6f) ?: if (isEink) EinkGray else palette.muted.copy(alpha = 0.25f)
        IllustrationColor.ACCENT -> accent
        IllustrationColor.TEXT -> text
        // Not green, which many users can't tell from orange.
        IllustrationColor.FORWARD -> if (isEink) Color(0xff909090) else Color(0xff007aff).copy(alpha = 0.55f)
        IllustrationColor.BACK -> if (isEink) Color(0xffd8d8d8) else Color(0xffff9500).copy(alpha = 0.55f)
    }
    Canvas(modifier) {
        val letter = minOf(this.size.width, this.size.height) * 0.21f
        for (mark in picture.shapes) when (mark) {
            is IllustrationShape.Block -> {
                val (place, extent) = Offset(mark.x.toFloat() * this.size.width, mark.y.toFloat() * this.size.height) to Size(mark.width.toFloat() * this.size.width, mark.height.toFloat() * this.size.height)
                val corner = CornerRadius(mark.radius.toFloat() * this.size.width)
                drawRoundRect(color(mark.color), place, extent, corner)
                if (isEink && mark.color != IllustrationColor.FORWARD && mark.color != IllustrationColor.BACK) drawRoundRect(Color.Black, place, extent, corner, Stroke(1.dp.toPx()))
            }
            is IllustrationShape.Arrow -> translate(mark.x.toFloat() * this.size.width - letter * 0.65f, mark.y.toFloat() * this.size.height - letter * 0.65f) {
                with(arrows.getValue(mark.direction)) { draw(Size(letter * 1.3f, letter * 1.3f), colorFilter = ColorFilter.tint(accent)) }
            }
            is IllustrationShape.Label -> {
                val words = measurer.measure(mark.text, TextStyle(text, letter.toSp(), FontWeight.Bold))
                val place = Offset(mark.x.toFloat() * this.size.width - words.size.width / 2f, mark.y.toFloat() * this.size.height - words.size.height / 2f)
                // Lines or dots would go through it.
                if (isEink) drawRect(Color.White, place, words.size.toSize())
                drawText(words, topLeft = place)
            }
        }
    }
}

/** Choices next to each other, each with its drawing. */
@Composable
fun IllustrationPicker(value: String, options: List<FormOption>, enabled: Boolean, pick: (String) -> Unit) {
    val list = rememberLazyListState((options.indexOfFirst { it.value == value } - 1).coerceAtLeast(0))
    // The same for all, or the marks would stand at different heights. "Automatic (Right to Left)" needs three in some languages.
    val lines = if (options.any { it.label.length > 25 }) 3 else 2
    LazyRow(Modifier.fillMaxWidth(), list, PaddingValues(start = 12.dp, end = 12.dp, bottom = 14.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(options, { it.value }) { option ->
            val isChosen = option.value == value
            Column(
                Modifier.width(92.dp.scaledWithText).pressable(enabled) { pick(option.value) }.semantics(mergeDescendants = true) {
                    role = Role.RadioButton
                    selected = isChosen
                },
                Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally,
            ) {
                Box(Modifier.height(108.dp), Alignment.BottomCenter) { option.illustration?.let { IllustrationView(it, isChosen = isChosen) } }
                Text(option.label, style = Fonts.caption, textAlign = TextAlign.Center, minLines = lines, maxLines = lines, overflow = TextOverflow.Ellipsis)
                Symbol(if (isChosen) R.drawable.ic_check_circle_fill else R.drawable.ic_circle, size = 22.dp, tint = if (isChosen) palette.link else palette.muted.faded(0.5f))
            }
        }
    }
    SelectionFeedback(value)
}
