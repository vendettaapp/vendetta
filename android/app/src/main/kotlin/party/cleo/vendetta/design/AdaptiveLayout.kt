package party.cleo.vendetta.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The first of these that has room, and the last when none has. */
@Composable
fun FirstFittingWidth(vararg choices: @Composable () -> Unit, modifier: Modifier = Modifier) = Layout(choices.toList(), modifier) { all, room ->
    val fitting = all.firstOrNull { it.isNotEmpty() && it.first().maxIntrinsicWidth(room.maxHeight) <= room.maxWidth } ?: all.last()
    val placed = fitting.firstOrNull()?.measure(room.copy(minHeight = 0))
    layout(placed?.width ?: 0, placed?.height ?: 0) { placed?.place(0, 0) }
}

/**
 * What something is, and at the end of the row its value or button. That one gets what it needs, but no more than half when both are long.
 * It goes below where a word would have to be cut in two otherwise, which happens with large text and in languages with long words.
 */
// parity: app.large-text
@Composable
fun LabelValueLayout(modifier: Modifier, /** Also stands at the end below. */ isAtEnd: Boolean = false, label: @Composable () -> Unit, value: @Composable () -> Unit) = Layout(listOf(label, value), modifier) { (first, second), room ->
    val name = first.first()
    val shown = second.firstOrNull() ?: return@Layout name.measure(room.copy(minHeight = 0)).let { layout(room.maxWidth, maxOf(it.height, room.minHeight)) { it.placeRelative(0, (maxOf(it.height, room.minHeight) - it.height) / 2) } }
    val width = room.maxWidth
    val gap = 12.dp.roundToPx()
    val most = maxOf((width - gap) / 2, width - gap - name.maxIntrinsicWidth(Constraints.Infinity)).coerceAtLeast(0)
    val wanted = shown.maxIntrinsicWidth(Constraints.Infinity)
    val rest = width - gap - minOf(wanted, most)
    val isBelow = name.minIntrinsicWidth(Constraints.Infinity) > rest || shown.minIntrinsicWidth(Constraints.Infinity) > most
    val right = shown.measure(Constraints(maxWidth = if (isBelow) width else most))
    val left = name.measure(Constraints(maxWidth = if (isBelow) width else (width - gap - right.width).coerceAtLeast(0)))
    val between = 4.dp.roundToPx()
    val height = maxOf(if (isBelow) left.height + between + right.height else maxOf(left.height, right.height), room.minHeight)
    layout(width, height) {
        left.placeRelative(0, if (isBelow) 0 else (height - left.height) / 2)
        right.placeRelative(if (isBelow && !isAtEnd) 0 else width - right.width, if (isBelow) left.height + between else (height - right.height) / 2)
    }
}

/** Numbers side by side with lines between them, in equal columns where they all fit. Two in a row where one would be cut off otherwise. */
@Composable
fun StatCells(count: Int, line: Dp, modifier: Modifier = Modifier, content: @Composable () -> Unit) = Layout(listOf(content, { repeat(count) { Box(Modifier.size(1.dp, line).background(palette.border)) } }), modifier) { (cells, lines), room ->
    if (cells.isEmpty()) return@Layout layout(room.maxWidth, 0) {}
    val wanted = cells.map { it.maxIntrinsicWidth(Constraints.Infinity) }
    val left = room.maxWidth - wanted.sum()
    val columns = if (left >= 0) cells.size else minOf(2, cells.size)
    val isEven = columns < cells.size || wanted.all { it <= room.maxWidth / cells.size }
    val rows = cells.chunked(columns).map { row -> row.mapIndexed { index, cell -> cell.measure(Constraints.fixedWidth(if (isEven) room.maxWidth / row.size else wanted[index] + left / cells.size)) } }
    val between = 8.dp.roundToPx()
    val heights = rows.map { row -> row.maxOf { it.height } }
    val dividers = lines.map { it.measure(Constraints()) }
    layout(room.maxWidth, heights.sum() + between * (rows.size - 1)) {
        var top = 0
        rows.forEachIndexed { index, row ->
            var from = 0
            row.forEachIndexed { place, cell ->
                cell.placeRelative(from, top + (heights[index] - cell.height) / 2)
                if (place > 0) dividers[index * columns + place].let { it.placeRelative(from, top + (heights[index] - it.height) / 2) }
                from += cell.width
            }
            top += heights[index] + between
        }
    }
}

/** For places with a fixed width that hold words, which the user may have made larger. */
val Dp.scaledWithText @Composable get() = this * LocalDensity.current.fontScale

/** Text so large that a few words fill a line. */
val hasLargeText @Composable get() = LocalDensity.current.fontScale >= 1.6f

/** How many lines something may have: twice as many with large text. */
@Composable
fun lines(count: Int) = if (hasLargeText) count * 2 else count

/** For bars, which stay as tall as they are. As in the system's own, their words only grow a little, or few of them would be left. */
@Composable
fun LimitTextScale(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.3f)), content = content)
}

/** A tablet, an unfolded phone, or a phone on its side: the tabs stand at the side there. */
val isWide @Composable get() = LocalConfiguration.current.screenWidthDp >= 600

/** Whether the tabs stand beside this, which then also keeps away from a notch there. */
val LocalIsBesideTabs = staticCompositionLocalOf { false }

/** What there is for a screen beside the tabs. */
val contentWidth @Composable get() = LocalConfiguration.current.screenWidthDp.dp - if (LocalIsBesideTabs.current) 80.dp else 0.dp

/** Lines across a whole tablet are hard to read. */
fun Modifier.readable() = widthIn(max = Sizes.readable)

/** The same for messages and buttons in the middle of a screen. */
fun Modifier.readableInCenter() = fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).readable().fillMaxWidth()
