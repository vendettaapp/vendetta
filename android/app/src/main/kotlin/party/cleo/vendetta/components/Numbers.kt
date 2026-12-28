package party.cleo.vendetta.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.max
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.NumberLayout
import party.cleo.vendetta.core.NumberSet
import party.cleo.vendetta.core.Stat
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

fun LazyListScope.numbers(set: NumberSet, id: String, look: ListStyle) {
    fun single(content: @Composable () -> Unit) = item(id, set.layout) { ComponentContent(look) { content() } }
    when (set.layout) {
        NumberLayout.STRIP -> single { StatStrip(set.items) }
        NumberLayout.SITES -> single { RatingsRow(set.items) }
        NumberLayout.BOXES -> each(set.items.chunked(2), id, set.layout, look, 10.dp) { _, pair -> NumberBoxes(pair) }
        NumberLayout.BARS -> single { BarRows(set.items) }
        // More than that find no room next to each other.
        NumberLayout.COLUMNS -> single { if (set.items.size <= 12) BarColumns(set.items) else BarRows(set.items) }
        NumberLayout.STACK -> single { BarStack(set.items.filter { it.height > 0 }) }
    }
}

/** As its site writes it, or else its amount in short. */
val Stat.text get() = value.ifEmpty { Texts.short(height) }

val Stat.height get() = amount ?: 0.0

@Composable
private fun Stat.color() = palette.colorNamed(accent) ?: palette.primary

/** Two numbers next to each other. */
@Composable
private fun NumberBoxes(pair: List<Stat>) = Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).height(IntrinsicSize.Max), Arrangement.spacedBy(10.dp)) {
    pair.forEach { NumberBox(it, Modifier.weight(1f).fillMaxHeight()) }
    if (pair.size == 1) Box(Modifier.weight(1f))
}

@Composable
private fun NumberBox(item: Stat, modifier: Modifier) = Column(modifier.panel(palette).padding(palette.inset(12.dp)).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(3.dp)) {
    Text(item.label.orEmpty(), style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(item.text, Modifier.weight(1f, fill = false).alignByBaseline(), autoSize = TextAutoSize.StepBased(15.sp, Fonts.title2.fontSize), style = Fonts.title2.bold.digits, maxLines = 1, overflow = TextOverflow.Ellipsis)
        item.growth?.let {
            // The sign says which way it went.
            val color = if (it.startsWith("+")) palette.colorNamed("positive") else if (it.startsWith("-") || it.startsWith("−")) palette.colorNamed("destructive") else null
            Text(it, Modifier.alignByBaseline(), style = Fonts.caption.semibold.digits, color = color ?: palette.muted, maxLines = 1)
        }
        ChangeMark(item.change, Modifier.align(Alignment.CenterVertically))
    }
    item.note?.let { Text(it, style = Fonts.caption2, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
}

/** The highest says how many it is, or the one that was tapped. */
@Composable
private fun BarColumns(items: List<Stat>) {
    val most = max(items.maxOfOrNull { it.height } ?: 1.0, Double.MIN_VALUE)
    var picked by remember(items) { mutableStateOf<Int?>(null) }
    val named = picked ?: items.indexOfFirst { it.height == most }
    val bar = RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp)
    Row(Modifier.fillMaxWidth().heightIn(min = 136.dp).padding(horizontal = Sizes.margin), Arrangement.spacedBy(4.dp), Alignment.Bottom) {
        items.forEachIndexed { index, item ->
            val isNamed = index == named
            Column(
                Modifier.weight(1f).clickable(null, null) { picked = if (picked == index) null else index }.clearAndSetSemantics { contentDescription = listOfNotNull(item.label, item.text).joinToString(": ") },
                Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
            ) {
                // Wider than its bar, over those next to it.
                Text(if (isNamed) item.text else " ", Modifier.wrapContentWidth(unbounded = true), style = Fonts.caption2.semibold.digits, maxLines = 1, softWrap = false)
                Box(Modifier.fillMaxWidth().height((96.dp * (item.height / most).toFloat()).coerceAtLeast(2.dp)).background(if (isEink && !isNamed) Color.Transparent else item.color().faded(if (isNamed) 1f else 0.7f), bar).edged(bar))
                Text(item.label.orEmpty(), autoSize = TextAutoSize.StepBased(7.sp, Fonts.caption2.fontSize), style = Fonts.caption2.digits, color = palette.muted, maxLines = 1, softWrap = false)
            }
        }
    }
}

/** One bar in parts, for what adds up to a whole. */
@Composable
private fun BarStack(items: List<Stat>) = BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) {
    val colors = items.map { it.color() }
    val columns = ((maxWidth + 20.dp) / (140.dp.scaledWithText + 20.dp)).toInt().coerceAtLeast(1)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Canvas(Modifier.fillMaxWidth().height(12.dp).clip(CircleShape)) {
            val gap = 2.dp.toPx()
            val room = size.width - gap * (items.size - 1).coerceAtLeast(0)
            val sum = items.sumOf { it.height }
            val widths = items.map { max((room * it.height / sum).toFloat(), 3.dp.toPx()) }.toFloatArray()
            // What the smallest take more than their part comes off the largest.
            widths.indices.maxByOrNull { widths[it] }?.let { widths[it] -= widths.sum() - room }
            var left = 0f
            items.forEachIndexed { index, item ->
                drawRect(colors[index], Offset(left, 0f), Size(widths[index], size.height))
                left += widths[index] + gap
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items.chunked(columns).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    row.forEach { item ->
                        ActionLink(item.action, Modifier.weight(1f).semantics(mergeDescendants = true) {}) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                Box(Modifier.size(8.dp).background(item.color(), CircleShape))
                                Text(item.label.orEmpty(), Modifier.weight(1f), style = Fonts.footnote, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(item.text, style = Fonts.footnote.digits, color = palette.muted, maxLines = 1)
                            }
                        }
                    }
                    repeat(columns - row.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** The names take what the longest one needs, and so do the numbers. */
@Composable
private fun BarRows(items: List<Stat>) {
    if (items.isEmpty()) return
    val most = max(items.maxOf { it.height }, Double.MIN_VALUE)
    val palette = palette
    Layout({
        items.forEach { item ->
            ActionLink(item.action) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    symbol(item.icon)?.let { Symbol(it, size = 16.dp, tint = palette.muted) }
                    Text(item.label.orEmpty(), style = Fonts.footnote.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Box(Modifier.background(item.color(), palette.control))
            Text(item.text, style = Fonts.footnote.digits, color = palette.muted, maxLines = 1)
        }
    }, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) { parts, room ->
        val gap = 12.dp.roundToPx()
        val free = Constraints(maxWidth = room.maxWidth * 2 / 5)
        val rows = parts.chunked(3)
        val names = rows.map { it[0].measure(free) }
        val notes = rows.map { it[2].measure(free) }
        val left = names.maxOf { it.width }
        val right = notes.maxOf { it.width }
        val space = (room.maxWidth - left - right - 2 * gap).coerceAtLeast(0)
        val bars = rows.mapIndexed { index, row -> row[1].measure(Constraints.fixed((space * items[index].height / most).toInt().coerceAtLeast(3.dp.roundToPx()), 10.dp.roundToPx())) }
        val heights = rows.indices.map { max(names[it].height, notes[it].height) }
        val between = 10.dp.roundToPx()
        layout(room.maxWidth, heights.sum() + between * (rows.size - 1)) {
            var top = 0
            rows.indices.forEach { index ->
                names[index].place(0, top)
                bars[index].place(left + gap, top + (heights[index] - bars[index].height) / 2)
                notes[index].place(room.maxWidth - notes[index].width, top)
                top += heights[index] + between
            }
        }
    }
}
