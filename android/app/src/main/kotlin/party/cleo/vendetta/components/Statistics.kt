package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Scores
import party.cleo.vendetta.core.Stat
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.ValueCell
import party.cleo.vendetta.library.symbol

@Composable
fun StatStrip(stats: List<Stat>) {
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette).padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        stats.forEachIndexed { index, stat ->
            if (index > 0) Box(Modifier.size(1.dp, 34.dp).background(palette.border))
            Column(Modifier.weight(1f).padding(horizontal = 4.dp).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally) {
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (stat.icon == "star") Symbol(R.drawable.ic_star_fill, size = 15.dp, tint = palette.star)
                    Text(stat.text, autoSize = TextAutoSize.StepBased(12.sp, Fonts.headline.fontSize), style = Fonts.headline.digits, maxLines = 1)
                }
                ChangeMark(stat.change)
                stat.label?.let { Text(it, style = Fonts.caption2, color = palette.muted, maxLines = 1) }
            }
        }
    }
}

/** The same numbers without a card, in the same columns as the user's own progress below. */
@Composable
fun StatRow(stats: List<Stat>) {
    var opened by remember { mutableStateOf<Scores?>(null) }
    Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp)) {
        stats.chunked(4).forEach { row ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                row.forEachIndexed { index, stat ->
                    if (index > 0) Box(Modifier.size(1.dp, 28.dp).background(palette.border))
                    val scores = stat.scores
                    ValueCell(stat.label.orEmpty(), Modifier.weight(1f).then(if (scores == null) Modifier else Modifier.pressable(label = T.android.showRatings) { opened = scores }), opens = scores != null, height = 36.dp) {
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                            if (stat.icon == "star") Symbol(R.drawable.ic_star_fill, size = 15.dp, tint = palette.star)
                            Text(stat.text, style = Fonts.subheadline.semibold.digits, maxLines = 1)
                            ChangeMark(stat.change)
                        }
                    }
                }
            }
        }
    }
    opened?.let { ScoresSheet(it) { opened = null } }
}

@Composable
fun StatLine(stats: List<Stat>) {
    if (stats.isEmpty()) return
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        stats.forEach { stat ->
            Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
                symbol(stat.icon)?.let { Symbol(it, size = 14.dp, tint = if (stat.icon == "star") palette.star else palette.muted) }
                Text(stat.text, style = Fonts.caption.digits, color = palette.muted, maxLines = 1)
            }
        }
    }
}
