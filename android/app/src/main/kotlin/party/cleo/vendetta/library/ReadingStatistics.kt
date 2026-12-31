package party.cleo.vendetta.library

import android.icu.text.DateIntervalFormat
import android.icu.util.DateInterval
import android.icu.util.TimeZone
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.rememberFromCore
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.height
import party.cleo.vendetta.components.series
import party.cleo.vendetta.components.text
import party.cleo.vendetta.core.BarSpan
import party.cleo.vendetta.core.CalendarDay
import party.cleo.vendetta.core.ReadingBar
import party.cleo.vendetta.core.ReadingMonth
import party.cleo.vendetta.core.ReadingShare
import party.cleo.vendetta.core.ReadingStatistics
import party.cleo.vendetta.core.SeriesReadingStatistics
import party.cleo.vendetta.core.SeriesReadingTime
import party.cleo.vendetta.core.StatisticsPeriod
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LinkRow
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Segments
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** How much was read on this device in a week, a month, a year, or ever. */
// parity: history.statistics
@Composable
fun ReadingStatisticsScreen(tracker: Tracker) {
    val app = app
    val perform = LocalActionHandler.current
    var period by remember { mutableStateOf(StatisticsPeriod.MONTH) }
    var periodsBack by remember { mutableIntStateOf(0) }
    val numbers = rememberFromCore(period, periodsBack, app.historyRevision) { readingStatistics(tracker.id, period, periodsBack.toUInt(), Dates.clock) }
    Screen(T.statistics.statistics) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            item { Segments(StatisticsPeriod.entries.map { it to Texts.observed(it.label()) }, period, Modifier.padding(horizontal = Sizes.margin).padding(top = 8.dp)) { period = it; periodsBack = 0 } }
            if (numbers == null) return@LazyColumn
            group {
                // parity: history.earlier-statistics
                if (period != StatisticsPeriod.ALL) row {
                    PeriodHeader(numbers.dates, numbers.change, numbers.hasEarlier, periodsBack, Modifier.padding(horizontal = 4.dp, vertical = 6.dp)) { periodsBack = it }
                }
                row { ReadingChart(numbers) }
            }
            group {
                row { ValueRow(T.statistics.series, Texts.number(numbers.seriesCount.toInt())) }
                row { ValueRow(T.statistics.daysWithReading, Texts.number(numbers.activeDayCount.toInt())) }
                // These two are about today and about all time, not about a period of the past.
                if (periodsBack == 0) {
                    row { ValueRow(T.statistics.daysInARow, Texts.number(numbers.streak.toInt())) }
                    row { ValueRow(T.statistics.mostDaysInARow, Texts.number(numbers.longestStreak.toInt())) }
                }
                row { LinkRow(T.statistics.calendar) { perform.open(Place.Own { ReadingCalendarScreen(tracker) }) } }
                if (numbers.hasYearInReview) row { LinkRow(T.statistics.yearInReview) { perform.open(Place.Own { YearInReviewScreen(tracker) }) } }
            }
            if (numbers.mostRead.isNotEmpty()) group(T.statistics.mostRead) { numbers.mostRead.forEach { read -> row { MostRead(read) } } }
            numbers.breakdowns.forEach { part ->
                group(part.title) {
                    part.shares.forEach { share -> row { BreakdownRow(share.name, Dates.durationText(share.seconds), share.share.toFloat()) { perform.open(Place.Own { ReadingShareScreen(share) }) } } }
                }
            }
        }
    }
}

private val ReadingStatistics.dates: String get() {
    val format = DateIntervalFormat.getInstance(if (span == BarSpan.DAY) "yMMMd" else "yMMM", Texts.locale)
    format.timeZone = TimeZone.GMT_ZONE
    return format.format(DateInterval(startsAt * 1000, endsAt * 1000))
}
/** Less than a minute isn't worth a line. */
private val ReadingStatistics.change: String? get() {
    val change = changeSeconds?.takeIf { abs(it) >= 60 } ?: return null
    return if (change > 0) T.statistics.moreThanBefore(Dates.durationText(change)) else T.statistics.lessThanBefore(Dates.durationText(-change))
}

/** The dates of a month or another period, between arrows to the one before and the one after. */
@Composable
private fun PeriodHeader(title: String, note: String?, hasEarlier: Boolean, back: Int, modifier: Modifier = Modifier, go: (Int) -> Unit) = Row(modifier, verticalAlignment = Alignment.CenterVertically) {
    BarIconButton(T.statistics.earlier, R.drawable.ic_chevron_right, hasEarlier, Modifier.rotate(180f)) { go(back + 1) }
    Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines), Alignment.CenterHorizontally) {
        Text(title, style = Fonts.headline, textAlign = TextAlign.Center)
        if (note != null) Text(note, style = Fonts.footnote.digits, color = palette.muted, textAlign = TextAlign.Center)
    }
    BarIconButton(T.statistics.later, R.drawable.ic_chevron_right, enabled = back > 0) { go(back - 1) }
}

/** What was read at a time of day, of a genre or by an author. */
@Composable
private fun ReadingShareScreen(share: ReadingShare) = Screen(share.name) { padding ->
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) { group { share.series.forEach { row { MostRead(it) } } } }
}

@Composable
private fun MostRead(read: SeriesReadingTime) {
    val perform = LocalActionHandler.current
    LongPressMenu(menu = { SeriesMenu(read.item) }) { hold -> FormRowLayout(onHold = hold, onClick = { perform.series(read.item) }) {
        Cover(read.item.cover, Sizes.cover, isMature = read.item.mature)
        Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
            Text(read.item.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(chapters(read.chapterCount), style = Fonts.footnote.digits, color = palette.muted)
        }
        Text(Dates.durationText(read.seconds), style = Fonts.caption.digits, color = palette.muted)
    } }
}

private fun chapters(count: UInt) = if (count == 0u) T.statistics.noChapter else T.counts.chapters(count.toInt())

/** The core counts in the user's days and gives them as if in UTC, so they are written that way. */
private fun ReadingBar.name(pattern: String): String = DateTimeFormatter.ofPattern(Dates.pattern(pattern), Texts.locale).format(Instant.ofEpochSecond(startsAt).atZone(ZoneOffset.UTC))

private fun ReadingBar.name(span: BarSpan) = name(when (span) {
    BarSpan.DAY -> "EEEEdMMMM"
    BarSpan.MONTH -> "yMMMM"
    BarSpan.YEAR -> "y"
})

/** Of a day that the core gives as if in UTC. */
internal fun dayName(startsAt: Long, pattern: String): String = DateTimeFormatter.ofPattern(Dates.pattern(pattern), Texts.locale).format(LocalDate.ofEpochDay(startsAt / 86_400))

/** The days of a month, darker the more was read, and what it was. */
// parity: history.calendar
@Composable
private fun ReadingCalendarScreen(tracker: Tracker) {
    val app = app
    var monthsBack by remember { mutableIntStateOf(0) }
    // Weeks begin on another day in each country.
    val first = remember { WeekFields.of(Locale.getDefault()).firstDayOfWeek }
    val month = rememberFromCore(monthsBack, app.historyRevision) { readingMonth(tracker.id, monthsBack.toUInt(), (first.value - 1).toUByte(), Dates.clock) }
    // The day that was tapped.
    var day by remember(month) { mutableStateOf<Long?>(null) }
    val onDay by produceState(emptyList<SeriesReadingTime>(), day) { value = day?.let { app.runInBackground { logErrors { seriesReadOnDay(tracker.id, it, Dates.clock) } } }.orEmpty() }
    Screen(T.statistics.calendar) { padding ->
        if (month == null) return@Screen
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group { row { MonthView(month, first, monthsBack, { monthsBack = it }, day) { day = if (day == it) null else it } } }
            val read = if (day == null) month.readSeries else onDay
            if (read.isNotEmpty()) group(day?.let { dayName(it, "EEEEdMMMM") } ?: T.statistics.mostRead) { read.forEach { row { MostRead(it) } } }
        }
    }
}

@Composable
private fun MonthView(month: ReadingMonth, first: DayOfWeek, back: Int, go: (Int) -> Unit, picked: Long?, pick: (Long) -> Unit) =
    Column(Modifier.fillMaxWidth().padding(Sizes.margin, 10.dp), Arrangement.spacedBy(Sizes.gap)) {
        PeriodHeader(dayName(month.startsAt, "yMMMM"), "${Dates.durationText(month.seconds)} · ${chapters(month.chapterCount)}", month.hasEarlierMonths, back, go = go)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(Modifier.clearAndSetSemantics {}, Arrangement.spacedBy(6.dp)) {
                for (index in 0L..6L) Text(first.plus(index).getDisplayName(TextStyle.NARROW_STANDALONE, Texts.locale), Modifier.weight(1f), style = Fonts.caption2.semibold, color = palette.muted, textAlign = TextAlign.Center)
            }
            (List(month.leadingBlankCount.toInt()) { null } + month.days).chunked(7).forEach { week ->
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (place in 0..6) Box(Modifier.weight(1f)) { week.getOrNull(place)?.let { DayCell(it, it.startsAt == picked) { pick(it.startsAt) } } }
                }
            }
        }
    }

@Composable
private fun DayCell(day: CalendarDay, isPicked: Boolean, pick: () -> Unit) {
    val strength = day.intensity.toInt()
    val shape = RoundedCornerShape(8.dp)
    // Grays would be dots there. A bar rises with the time instead.
    val back = if (isEink) Color.Transparent else if (strength == 0) palette.fill.copy(alpha = 0.4f) else palette.mark.copy(alpha = 0.1f + 0.225f * strength)
    val bar = palette.text
    val label = dayName(day.startsAt, "dMMMM")
    Box(
        Modifier.fillMaxWidth().heightIn(min = 38.dp).clip(shape).background(back).drawBehind { if (isEink) drawRect(bar, Offset(0f, size.height - strength * 2.5.dp.toPx()), Size(size.width, strength * 2.5.dp.toPx())) }.then(if (isPicked) Modifier.border(2.dp, palette.text, shape) else Modifier)
            .clickable(strength > 0, onClick = pick).clearAndSetSemantics {
                contentDescription = label
                selected = isPicked
            },
        Alignment.Center,
    ) {
        val front = if (strength > 2 && !isEink) palette.onMark else if (strength > 0) palette.text else palette.muted
        Text(Texts.number(LocalDate.ofEpochDay(day.startsAt / 86_400).dayOfMonth), style = Fonts.footnote.semibold.digits, color = front)
    }
}

/** How long and how much one series was read. */
// parity: series.reading
@Composable
fun SeriesReadingScreen(reading: SeriesReadingStatistics) = Screen(T.statistics.yourReading) { padding ->
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
        group { row { ReadingChart(reading.statistics) } }
        group {
            reading.secondsPerChapter?.let { row { ValueRow(T.statistics.timePerChapter, Dates.durationText(it)) } }
            row { ValueRow(T.statistics.daysWithReading, Texts.number(reading.statistics.activeDayCount.toInt())) }
            row { ValueRow(T.statistics.firstRead, dayName(reading.firstReadDay, "yMMMd")) }
            row { ValueRow(T.statistics.lastRead, dayName(reading.lastReadDay, "yMMMd")) }
        }
    }
}

/** One bar for each day, month or year. Holding one shows its numbers. */
@Composable
private fun ReadingChart(numbers: ReadingStatistics) {
    val bars = numbers.bars
    var picked by remember(numbers) { mutableStateOf<Int?>(null) }
    val shown = picked?.let(bars::getOrNull)
    val measurer = rememberTextMeasurer()
    val label = Fonts.caption2.digits.copy(color = palette.muted)
    val primary = palette.mark
    val muted = palette.muted

    // Hours or minutes, whichever makes round lines.
    val most = bars.maxOfOrNull { it.seconds } ?: 0
    val unit = if (most >= 2 * 3600) 3600 else 60
    val axisStep = axisStep(most.toDouble() / unit)
    val lines = max(ceil(most.toDouble() / unit / axisStep).toInt(), 1)
    val heights = remember(numbers, label, Texts.locale) { (0..lines).map { measurer.measure((it * axisStep).let { number -> if (unit == 3600) T.statistics.hoursShort(number) else T.statistics.minutesShort(number) }, label, maxLines = 1) } }
    val gap = if (bars.size > 24) 7 else max((bars.size + 5) / 7, 1)
    val names = remember(numbers, label, Texts.locale) {
        val pattern = when (numbers.span) {
            BarSpan.DAY -> if (bars.size <= 7) "EEE" else "dMMM"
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
            Text(Dates.durationText(shown?.seconds ?: numbers.seconds), style = Fonts.title2.bold.digits)
            Text(shown?.let { "${it.name(numbers.span)} · ${chapters(it.chapterCount)}" } ?: chapters(numbers.chapterCount), style = Fonts.footnote.digits, color = palette.muted)
        }
        Box(Modifier.fillMaxWidth().height(170.dp)) {
            Canvas(Modifier.fillMaxSize()) {
                // Room for half of the upper number.
                val top = heights.last().size.height / 2f
                val width = size.width - side.toPx()
                val bottom = size.height - below.toPx()
                heights.forEachIndexed { index, text ->
                    val y = bottom - (bottom - top) * index / lines
                    drawLine(muted.faded(0.25f), Offset(0f, y), Offset(width, y), 1.dp.toPx())
                    drawText(text, topLeft = Offset(size.width - text.size.width, y - text.size.height / 2f))
                }
                val slot = width / max(bars.size, 1)
                bars.forEachIndexed { index, bar ->
                    val height = (bar.seconds.toFloat() / unit / axisStep / lines) * (bottom - top)
                    if (height <= 0) return@forEachIndexed
                    val corner = CornerRadius(minOf(3.dp.toPx(), height, slot * 0.35f))
                    val path = Path().apply { addRoundRect(RoundRect(Rect(Offset(slot * (index + 0.15f), bottom - height), Size(slot * 0.7f, height)), topLeft = corner, topRight = corner)) }
                    if (isEink && picked != null && picked != index) drawPath(path, primary, style = Stroke(1.dp.toPx()))
                    else drawPath(path, primary.faded(if (picked == null || picked == index) 1f else 0.35f))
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
                        stateDescription = "${Dates.durationText(bar.seconds)}, ${chapters(bar.chapterCount)}"
                    })
                }
            }
        }
    }
}

/** 1, 2 or 5, or ten times that, and so on, so that about three lines are enough. */
private fun axisStep(most: Double): Int {
    var ten = 1
    while (true) {
        for (step in listOf(1, 2, 5)) if (most <= step * ten * 3) return step * ten
        ten *= 10
    }
}
