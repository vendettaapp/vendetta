package party.cleo.vendetta.components

import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** A few rows at a time. */
@Composable
fun RankedColumns(items: List<SeriesItem>, rows: Int) = BoxWithConstraints {
    // The next column looks in.
    val width = minOf(maxWidth - Sizes.margin * 2 - 40.dp, 420.dp)
    val list = rememberLazyListState()
    LazyRow(
        Modifier.fillMaxWidth(), list, PaddingValues(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(16.dp),
        flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Start),
    ) {
        itemsIndexed(items.chunked(rows)) { column, part ->
            Column(Modifier.width(width), Arrangement.spacedBy(Sizes.gap)) { part.forEachIndexed { index, item -> SeriesButton(item) { SeriesRow(item, SeriesLayout.COLUMNS, column * rows + index + 1) } } }
        }
    }
}

/** How far something moved since last time. */
@Composable
fun ChangeMark(change: Int?, modifier: Modifier = Modifier) {
    if (change == null) return
    val color = if (change == 0) palette.muted else palette.colorNamed(if (change > 0) "positive" else "destructive") ?: palette.muted
    val label = if (change == 0) T.lists.unchanged else if (change > 0) T.lists.upBy(change) else T.lists.downBy(-change)
    Row(modifier.clearAndSetSemantics { contentDescription = label }, verticalAlignment = Alignment.CenterVertically) {
        if (change != 0) Symbol(if (change > 0) R.drawable.ic_arrow_drop_up else R.drawable.ic_arrow_drop_down, size = 14.dp, tint = color)
        Text(if (change == 0) "–" else "${abs(change)}", style = Fonts.caption2.semibold.digits, color = color)
    }
}
