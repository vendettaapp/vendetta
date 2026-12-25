package party.cleo.vendetta.library

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.height
import party.cleo.vendetta.components.series
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.BarSpan
import party.cleo.vendetta.core.ReadSeries
import party.cleo.vendetta.core.ReadingBar
import party.cleo.vendetta.core.ReadingStatistics
import party.cleo.vendetta.core.StatisticsPeriod
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.reader.height

/** How much was read on this device in a week, a month, a year, or ever. */
// parity: history.statistics
@Composable
fun ReadingStatisticsScreen(tracker: Tracker) {
    val app = app
    var period by remember { mutableStateOf(StatisticsPeriod.MONTH) }
    val numbers = remember(period, app.readings) {
        val offset = ZoneId.systemDefault().rules.getOffset(Instant.now()).totalSeconds
        app.core.quietly { readingStatistics(tracker.id, period, offset) }
    }
    Screen(T.statistics.statistics) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            item { Segments(StatisticsPeriod.entries.map { it to Texts.said(it.label()) }, period, Modifier.padding(horizontal = Sizes.margin).padding(top = 8.dp)) { period = it } }
            if (numbers == null) return@LazyColumn
            group { row { ReadingChart(numbers, isWeek = period == StatisticsPeriod.WEEK) } }
            group {
                row { ValueRow(T.statistics.series, Texts.number(numbers.series.toInt())) }
                row { ValueRow(T.statistics.daysWithReading, Texts.number(numbers.days.toInt())) }
                row { ValueRow(T.statistics.daysInARow, Texts.number(numbers.streak.toInt())) }
            }
            if (numbers.mostRead.isNotEmpty()) group(T.statistics.mostRead) { numbers.mostRead.forEach { read -> row { MostRead(read) } } }
        }
    }
}

@Composable
private fun MostRead(read: ReadSeries) {
    val perform = LocalPerform.current
    HoldMenu(menu = { SeriesMenu(read.item) }) { hold -> FormLine(onHold = hold, onClick = { perform.series(read.item) }) {
        Cover(read.item.cover, Sizes.cover, isMature = read.item.mature)
        Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
            Text(read.item.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(chapters(read.chapters), style = Fonts.footnote.digits, color = palette.muted)
        }
        Text(Dates.length(read.seconds), style = Fonts.caption.digits, color = palette.muted)
    } }
}

private fun chapters(count: UInt) = if (count == 0u) T.statistics.noChapter else T.counts.chapters(count.toInt())

/** The core counts in the reader's days and gives them as if in UTC, so they are written that way. */
private fun ReadingBar.name(pattern: String): String = DateTimeFormatter.ofPattern(Dates.pattern(pattern), Texts.locale).format(Instant.ofEpochSecond(startsAt).atZone(ZoneOffset.UTC))

private fun ReadingBar.name(span: BarSpan) = name(when (span) {
    BarSpan.DAY -> "EEEEdMMMM"
    BarSpan.MONTH -> "yMMMM"
    BarSpan.YEAR -> "y"
})

/** One bar for each day, month or year. Holding one shows its numbers. */
@Composable
private fun ReadingChart(numbers: ReadingStatistics, isWeek: Boolean) {
    val bars = numbers.bars
    var picked by remember(numbers) { mutableStateOf<Int?>(null) }
    val shown = picked?.let(bars::getOrNull)
    val measurer = rememberTextMeasurer()
    val label = Fonts.caption2.digits.copy(color = palette.muted)
    val primary = palette.primary
    val muted = palette.muted

    // Hours or minutes, whichever makes round lines.
    val most = bars.maxOfOrNull { it.seconds } ?: 0
    val unit = if (most >= 2 * 3600) 3600 else 60
    val step = step(most.toDouble() / unit)
    val lines = max(ceil(most.toDouble() / unit / step).toInt(), 1)
    val heights = remember(numbers, label, Texts.locale) { (0..lines).map { measurer.measure((it * step).let { number -> if (unit == 3600) T.statistics.hoursShort(number) else T.statistics.minutesShort(number) }, label, maxLines = 1) } }
    val gap = if (bars.size > 24) 7 else max((bars.size + 5) / 7, 1)
    val names = remember(numbers, label, Texts.locale) {
        val pattern = when (numbers.span) {
            BarSpan.DAY -> if (isWeek) "EEE" else "dMMM"
            BarSpan.MONTH -> "LLL"
            BarSpan.YEAR -> "y"
        }
        bars.indices.step(gap).map { it to measurer.measure(bars[it].name(pattern), label, maxLines = 1) }
    }
    val density = LocalDensity.current
    val side = with(density) { (heights.maxOf { it.size.width }).toDp() + 6.dp }
    val below = with(density) { (names.maxOfOrNull { it.second.size.height } ?: 0).toDp() + 4.dp }

    Column(Modifier.fillMaxWidth().padding(Sizes.margin, 14.dp), Arrangement.spacedBy(Sizes.gap)) {
        Column(verticalArrangement = Arrangement.spacedBy(Sizes.lines)) {
            Text(Dates.length(shown?.seconds ?: numbers.seconds), style = Fonts.title2.bold.digits)
            Text(shown?.let { "${it.name(numbers.span)} · ${chapters(it.chapters)}" } ?: chapters(numbers.chapters), style = Fonts.footnote.digits, color = palette.muted)
        }
        Box(Modifier.fillMaxWidth().height(170.dp)) {
            Canvas(Modifier.fillMaxSize()) {
                // Room for half of the upper number.
                val top = heights.last().size.height / 2f
                val width = size.width - side.toPx()
                val bottom = size.height - below.toPx()
                heights.forEachIndexed { index, text ->
                    val y = bottom - (bottom - top) * index / lines
                    drawLine(muted.copy(alpha = 0.25f), Offset(0f, y), Offset(width, y), 1.dp.toPx())
                    drawText(text, topLeft = Offset(size.width - text.size.width, y - text.size.height / 2f))
                }
                val slot = width / max(bars.size, 1)
                bars.forEachIndexed { index, bar ->
                    val height = (bar.seconds.toFloat() / unit / step / lines) * (bottom - top)
                    if (height <= 0) return@forEachIndexed
                    val corner = CornerRadius(minOf(3.dp.toPx(), height, slot * 0.35f))
                    val path = Path().apply { addRoundRect(RoundRect(Rect(Offset(slot * (index + 0.15f), bottom - height), Size(slot * 0.7f, height)), topLeft = corner, topRight = corner)) }
                    drawPath(path, primary.copy(alpha = if (picked == null || picked == index) 1f else 0.35f))
                }
                var end = Float.NEGATIVE_INFINITY
                names.forEach { (index, text) ->
                    val x = (slot * (index + 0.5f) - text.size.width / 2f).coerceIn(0f, max(size.width - text.size.width, 0f))
                    // Large text leaves some out.
                    if (x < end + 4.dp.toPx()) return@forEach
                    drawText(text, topLeft = Offset(x, size.height - text.size.height))
                    end = x + text.size.width
                }
            }
            val count by rememberUpdatedState(bars.size)
            Row(Modifier.fillMaxSize().padding(end = side, bottom = below).pointerInput(Unit) {
                fun bar(x: Float) = (x / size.width * count).toInt().coerceIn(0, max(count - 1, 0))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    picked = bar(down.position.x)
                    var isMine = false
                    try {
                        while (true) {
                            val finger = awaitPointerEvent().changes.first { it.id == down.id }
                            // The list scrolls, or the finger went up.
                            if (!finger.pressed || finger.isConsumed) break
                            val way = finger.position - down.position
                            if (!isMine && abs(way.x) > viewConfiguration.touchSlop / 2 && abs(way.x) > abs(way.y)) isMine = true
                            if (isMine && finger.positionChange() != Offset.Zero) finger.consume()
                            picked = bar(finger.position.x)
                        }
                    } finally { picked = null }
                }
            }) {
                bars.forEach { bar ->
                    Box(Modifier.weight(1f).fillMaxHeight().semantics {
                        contentDescription = bar.name(numbers.span)
                        stateDescription = "${Dates.length(bar.seconds)}, ${chapters(bar.chapters)}"
                    })
                }
            }
        }
    }
}

/** 1, 2 or 5, or ten times that, and so on, so that about three lines are enough. */
private fun step(most: Double): Int {
    var ten = 1
    while (true) {
        for (step in listOf(1, 2, 5)) if (most <= step * ten * 3) return step * ten
        ten *= 10
    }
}
