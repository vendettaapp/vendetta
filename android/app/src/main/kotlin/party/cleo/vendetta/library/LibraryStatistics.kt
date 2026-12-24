package party.cleo.vendetta.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.text.NumberFormat
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.LibraryStatistics
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ValueRow
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Numbers about the series currently shown. */
// parity: library.statistics
@Composable
fun StatisticsSheet(numbers: LibraryStatistics, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val format = NumberFormat.getIntegerInstance(Texts.locale)
    SheetBar(T.library.statistics, trailing = { BarButton(T.common.done, onClick = close) })
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        group(footer = Texts.sentences(T.library.statisticsText, if (numbers.isPartial) T.library.statisticsPartial else null)) {
            row { ValueRow(T.library.series, format.format(numbers.series.toLong())) }
            row { ValueRow(T.library.chaptersRead, format.format(numbers.chaptersRead.toLong())) }
            row { ValueRow(T.library.unreadInReading, format.format(numbers.unread.toLong())) }
            row { ValueRow(T.library.averageScore, numbers.averageScore?.let(::score) ?: "–") }
            row { ValueRow(T.library.scored, format.format(numbers.scored.toLong())) }
        }
        numbers.breakdowns.forEach { part ->
            group(part.title) {
                part.counts.forEach { item ->
                    row {
                        Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), Arrangement.spacedBy(8.dp)) {
                            Row {
                                Text(item.name, Modifier.weight(1f))
                                Text(format.format(item.count.toLong()), style = Fonts.body.digits, color = palette.muted)
                            }
                            LinearProgressIndicator(
                                { item.count.toFloat() / part.total.toFloat() }, Modifier.fillMaxWidth(), palette.link, palette.fill, gapSize = 0.dp, drawStopIndicator = {},
                            )
                        }
                    }
                }
            }
        }
    }
}
