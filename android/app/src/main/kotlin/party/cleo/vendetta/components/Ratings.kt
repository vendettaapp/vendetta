package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.Scores
import party.cleo.vendetta.core.Stat
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

/** What several sites think, by their icons. */
// parity: series.ratings
@Composable
fun RatingsRow(items: List<Stat>) {
    var opened by remember { mutableStateOf<Scores?>(null) }
    val perform = LocalActionHandler.current
    FlowRow(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(11.dp), Arrangement.spacedBy(8.dp)) {
        items.forEach { rating ->
            val scores = rating.scores
            val action = rating.action
            val open = if (scores != null) ({ opened = scores }) else if (action != null) ({ perform(action) }) else null
            var isUnknown by remember(rating.image) { mutableStateOf(rating.image == null) }
            Row(
                (if (open == null) Modifier else Modifier.pressable(onClick = open)).heightIn(min = 30.dp).clearAndSetSemantics { contentDescription = listOfNotNull(rating.label, rating.text).joinToString() },
                Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
            ) {
                val icon = symbol(rating.icon)
                if (icon != null) Symbol(icon, size = 18.dp, tint = palette.star) else SiteIcon(rating.image, null, null, isUnknown) { isUnknown = true }
                Text(rating.text, style = Fonts.subheadline.semibold.digits, maxLines = 1)
            }
        }
    }
    opened?.let { ScoresSheet(it) { opened = null } }
}

/** How often each score was given. */
// parity: series.scores, series.hidden-ratings
@Composable
fun ScoresSheet(scores: Scores, onClosed: () -> Unit) = Sheet(onClosed) {
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 28.dp), Arrangement.spacedBy(20.dp)) {
        Row(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Symbol(R.drawable.ic_star_fill, size = 28.dp, tint = palette.star)
            Text(scores.main, Modifier.weight(1f), style = Fonts.largeTitle.bold.digits)
            Column(horizontalAlignment = Alignment.End) {
                // Some only know the average.
                if (scores.total() > 0u) Text(T.counts.ratings(scores.total().toLong()), style = Fonts.subheadline, color = palette.muted)
                scores.average?.let { Text(T.series.average(it), style = Fonts.subheadline, color = palette.muted) }
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val lines = scores.lines()
            // Some sites count to 10, others to 100%.
            val width = if (lines.any { it.label.length > 3 }) 40.dp else 24.dp
            lines.forEach { line ->
                Row(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Text(line.label, Modifier.width(width.scaledWithText), style = Fonts.footnote.semibold.digits, textAlign = TextAlign.End, maxLines = 1)
                    Box(Modifier.weight(1f)) { Box(Modifier.widthIn(min = 3.dp).fillMaxWidth(line.length.toFloat()).height(10.dp).background(palette.star, CircleShape)) }
                    Text("${(line.share * 100).roundToInt()}%", Modifier.width(40.dp.scaledWithText), style = Fonts.footnote.digits, textAlign = TextAlign.End)
                    Text(Texts.short(line.count.toLong()), Modifier.width(40.dp.scaledWithText), style = Fonts.footnote.digits, color = palette.muted, textAlign = TextAlign.End)
                }
            }
        }
        scores.note?.let { Text(it, style = Fonts.caption, color = palette.muted) }
    }
}

@Composable
fun ScoreMark(score: String) = Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
    Symbol(R.drawable.ic_star_fill, size = 15.dp, tint = palette.star)
    Text(score, style = Fonts.footnote.semibold, maxLines = 1)
}
