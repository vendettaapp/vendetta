package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.Sizes

/** A series in a rail. */
@Composable
fun CoverCard(item: SeriesItem, width: Dp, rank: Int? = null) = SeriesButton(item) { SeriesCard(item, width = width, rank = rank) { SeriesMarks(item) } }

/** Covers side by side, as many as the user wants. */
@Composable
private fun <T> GridRow(columns: Int, items: List<T>, cell: @Composable (T) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(Sizes.gap)) {
        items.forEach { Box(Modifier.weight(1f)) { cell(it) } }
        repeat(columns - items.size) { Box(Modifier.weight(1f)) }
    }
}

fun <T> LazyListScope.gridRows(items: List<T>, id: String, look: ListStyle, cell: @Composable (T) -> Unit) =
    itemsIndexed(items.chunked(look.columns), { index, _ -> "$id $index" }, { _, _ -> "grid" }) { index, row ->
        Box(Modifier.padding(top = if (index == 0) 0.dp else 18.dp)) { ComponentContent(look, index > 0) { GridRow(look.columns, row, cell) } }
    }

fun LazyListScope.grid(items: List<SeriesItem>, id: String, look: ListStyle) = gridRows(items, id, look) { item -> SeriesButton(item) { SeriesCard(item) { SeriesMarks(item) } } }

/** As many as fit, whatever the user wants for series. */
fun <T> LazyListScope.tiles(items: List<T>, id: String, look: ListStyle, width: Dp, gap: Dp, cell: @Composable (T) -> Unit) {
    val columns = look.fitting(width)
    itemsIndexed(items.chunked(columns), { index, _ -> "$id $index" }, { _, _ -> "tiles" }) { index, row ->
        Box(Modifier.padding(top = if (index == 0) 0.dp else gap)) { ComponentContent(look, index > 0) { GridRow(columns, row, cell) } }
    }
}
