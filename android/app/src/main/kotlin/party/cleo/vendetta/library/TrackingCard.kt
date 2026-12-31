package party.cleo.vendetta.library

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.core.chapterNumberText
import party.cleo.vendetta.core.chapterTotal
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.StatCells
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** Status, progress and score of one series. */
// parity: series.tracking
@Composable
fun TrackingCard(tracker: String, options: TrackingOptions, item: SeriesItem, entry: LibraryEntry, save: (Tracking?) -> Unit) {
    val tracking = entry.tracking
    var isEditing by remember { mutableStateOf(false) }
    val shape = palette.panel
    val value = Fonts.subheadline.semibold
    val scale = options.score
    StatCells(if (scale == null) 2 else 3, 32.dp, Modifier.fillMaxWidth().clip(shape).background(palette.card).border(0.5.dp, palette.border, shape)) {
        Menu({ StatusChoices(options, tracking.status) { save(tracking.withStatus(it, item)) } }) { open ->
            ValueCell(T.library.status, Modifier.clickable(onClick = open)) { Labelled(tracking.status.symbol, Texts.observed(tracking.status.label()), tracking.status.color(), value) }
        }
        Box {
            ValueCell(T.library.chapter2, Modifier.clickable { isEditing = true }) {
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(chapterNumberText(entry.lastRead, entry.volumes), style = value.digits, maxLines = 1)
                    chapterTotal(item.chapter, entry.volumes)?.let { Text("/ $it", style = value.digits, color = palette.muted, maxLines = 1) }
                }
            }
        }
        if (scale != null) {
            Menu({
                Choices(listOf<Pair<Double?, String>>(null to T.library.noScore) + scale.choices(tracking.score).map { it to score(it) }, tracking.score) { save(tracking.copy(score = it)) }
            }) { open ->
                ValueCell(T.library.score, Modifier.clickable(onClick = open)) { tracking.score?.let { Labelled(R.drawable.ic_star_fill, score(it), palette.star, value) } ?: Text("–", style = value) }
            }
        }
    }
    if (isEditing) TrackingEditor(tracker, item, options, tracking, save) { isEditing = false }
}

/** A value with what it is below, one of several side by side. */
@Composable
fun ValueCell(title: String, modifier: Modifier = Modifier, opens: Boolean = false, height: Dp = 64.dp, value: @Composable () -> Unit) {
    Column(
        modifier.fillMaxWidth().heightIn(min = height).padding(horizontal = 4.dp).semantics(mergeDescendants = true) {},
        Arrangement.spacedBy(3.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
    ) {
        value()
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = Fonts.caption2, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (opens) Symbol(R.drawable.ic_chevron_right, size = 14.dp, tint = palette.muted)
        }
    }
}
