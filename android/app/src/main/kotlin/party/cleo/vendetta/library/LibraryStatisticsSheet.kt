package party.cleo.vendetta.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.text.NumberFormat
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.BreakdownCount
import party.cleo.vendetta.core.LibraryStatistics
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Numbers about the series currently shown. `open` shows just those that one is about. */
// parity: library.statistics
@Composable
fun LibraryStatisticsSheet(numbers: LibraryStatistics, open: (BreakdownCount) -> Unit, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val format = NumberFormat.getIntegerInstance(Texts.locale)
    SheetBar(T.library.statistics, trailing = { BarTextButton(T.common.done, onClick = close) })
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        group(footer = Texts.joinSentences(T.library.statisticsText, if (numbers.isFiltered) T.library.statisticsPartial else null)) {
            row { ValueRow(T.library.series, format.format(numbers.seriesCount.toLong())) }
            row { ValueRow(T.library.chaptersRead, format.format(numbers.readChapterCount.toLong())) }
            row { ValueRow(T.library.unreadInReading, format.format(numbers.unreadCount.toLong())) }
            row { ValueRow(T.library.averageScore, numbers.averageScore?.let(::score) ?: "–") }
            numbers.scoreComparison?.let { others -> row { ValueRow(T.library.againstOthers, others.text) } }
            row { ValueRow(T.library.scored, format.format(numbers.scoredCount.toLong())) }
        }
        val apart = numbers.scoreComparison?.series.orEmpty()
        if (apart.isNotEmpty()) group(T.library.furthestFromOthers) { apart.forEach { row { ValueRow(it.title, it.text) } } }
        numbers.breakdowns.forEach { part ->
            group(part.title) {
                part.counts.forEach { item ->
                    row {
                        BreakdownRow(item.name, format.format(item.count.toLong()), item.count.toFloat() / part.total.toFloat()) {
                            open(item)
                            close()
                        }
                    }
                }
            }
        }
    }
}

/** One part of the whole, from 0 to 1. It opens its series. */
@Composable
fun BreakdownRow(name: String, value: String, share: Float, open: () -> Unit) = Column(Modifier.clickable(onClick = open).padding(horizontal = 16.dp, vertical = 12.dp), Arrangement.spacedBy(8.dp)) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.weight(1f))
        Text(value, style = Fonts.body.digits, color = palette.muted)
        Symbol(R.drawable.ic_chevron_right, modifier = Modifier.padding(start = 4.dp), size = 20.dp, tint = palette.muted)
    }
    LinearProgressIndicator({ share }, Modifier.fillMaxWidth(), palette.link, palette.fill, gapSize = 0.dp, drawStopIndicator = {})
}
