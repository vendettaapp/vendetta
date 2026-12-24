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
import party.cleo.vendetta.R
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.FormOption
import party.cleo.vendetta.core.Heading
import party.cleo.vendetta.core.Mark
import party.cleo.vendetta.core.Picture as Drawing
import party.cleo.vendetta.core.Tone
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.hex
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.library.color
import party.cleo.vendetta.reader.color
import party.cleo.vendetta.reader.name

/** A small drawing of what a choice does, inside the outline of a phone. The core says what is on it. */
// parity: app.pictures, reader.tap-zones
@Composable
fun PictureView(picture: Drawing, height: Dp = 108.dp, isChosen: Boolean = false) {
    // On its side it would be much wider than the others.
    val size = if (picture.isWide) (height * 0.82f).let { it to it * 0.6f } else height * 0.6f to height
    val shape = RoundedCornerShape(height * 0.09f)
    val own = remember(picture) { picture.colors.mapNotNull { (name, hex) -> color(hex)?.let { name to it } }.toMap() }
    val palette = palette
    val measurer = rememberTextMeasurer()
    val arrows = Heading.entries.associateWith {
        painterResource(when (it) {
            Heading.LEFT -> R.drawable.ic_arrow_back
            Heading.RIGHT -> R.drawable.ic_arrow_forward
            Heading.UP -> R.drawable.ic_arrow_upward
            Heading.DOWN -> R.drawable.ic_arrow_downward
        })
    }
    val text = own["text"] ?: palette.text
    val accent = own["primary"] ?: palette.link
    fun color(tone: Tone) = when (tone) {
        Tone.PAGE -> own["card"] ?: palette.muted.copy(alpha = 0.55f)
        Tone.QUIET -> own["mutedText"]?.copy(alpha = 0.6f) ?: palette.muted.copy(alpha = 0.25f)
        Tone.ACCENT -> accent
        Tone.TEXT -> text
        Tone.FORWARD -> Color(0xff34c759).copy(alpha = 0.55f)
        Tone.BACK -> Color(0xffff9500).copy(alpha = 0.55f)
    }
    val outline = if (isChosen) Modifier.border(2.5.dp, palette.link, shape) else Modifier.border(1.5.dp, palette.text.copy(alpha = 0.35f), shape)
    Canvas(Modifier.size(size.first, size.second).clip(shape).background(own["background"] ?: palette.background).then(outline)) {
        val letter = minOf(this.size.width, this.size.height) * 0.21f
        for (mark in picture.marks) when (mark) {
            is Mark.Block -> drawRoundRect(
                color(mark.tone), Offset(mark.x.toFloat() * this.size.width, mark.y.toFloat() * this.size.height),
                Size(mark.width.toFloat() * this.size.width, mark.height.toFloat() * this.size.height), CornerRadius(mark.radius.toFloat() * this.size.width),
            )
            is Mark.Arrow -> translate(mark.x.toFloat() * this.size.width - letter * 0.65f, mark.y.toFloat() * this.size.height - letter * 0.65f) {
                with(arrows.getValue(mark.heading)) { draw(Size(letter * 1.3f, letter * 1.3f), colorFilter = ColorFilter.tint(accent)) }
            }
            is Mark.Label -> {
                val words = measurer.measure(mark.text, TextStyle(text, letter.toSp(), FontWeight.Bold))
                drawText(words, topLeft = Offset(mark.x.toFloat() * this.size.width - words.size.width / 2f, mark.y.toFloat() * this.size.height - words.size.height / 2f))
            }
        }
    }
}

/** Choices next to each other, each with its drawing. */
@Composable
fun PictureChoice(value: String, options: List<FormOption>, enabled: Boolean, pick: (String) -> Unit) {
    val list = rememberLazyListState((options.indexOfFirst { it.value == value } - 1).coerceAtLeast(0))
    LazyRow(Modifier.fillMaxWidth(), list, PaddingValues(start = 12.dp, end = 12.dp, bottom = 14.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(options, { it.value }) { option ->
            val isChosen = option.value == value
            Column(
                Modifier.width(92.dp).pressable(enabled) { pick(option.value) }.semantics(mergeDescendants = true) {
                    role = Role.RadioButton
                    selected = isChosen
                },
                Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally,
            ) {
                Box(Modifier.height(108.dp), Alignment.BottomCenter) { option.picture?.let { PictureView(it, isChosen = isChosen) } }
                Text(option.label, style = Fonts.caption, textAlign = TextAlign.Center, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Symbol(if (isChosen) R.drawable.ic_check_circle_fill else R.drawable.ic_circle, size = 22.dp, tint = if (isChosen) palette.link else palette.muted.copy(alpha = 0.5f))
            }
        }
    }
    SelectionFeedback(value)
}
