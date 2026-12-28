package party.cleo.vendetta.components

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListPrefetchStrategy
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.Caption
import party.cleo.vendetta.core.CardLook
import party.cleo.vendetta.core.CoverSize
import party.cleo.vendetta.core.SeriesGroup
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.SeriesSet
import party.cleo.vendetta.design.DayHeading
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.RowLine
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.library.title

/** Series, in whatever way they are listed. */
fun LazyListScope.series(set: SeriesSet, id: String, look: ListStyle, app: AppModel) {
    fun wanted(items: List<SeriesItem>) = if (look.isLoading) items else app.withoutHidden(items)
    if (set.groups.isEmpty()) {
        val library = set.library
        return list(set, if (library == null || look.isLoading) wanted(set.items) else app.library?.rail(library).orEmpty(), id, look)
    }
    set.groups.forEachIndexed { index, group ->
        item("$id group $index", "series group") { ComponentContent(look, index > 0) { GroupHeading(group, Modifier.padding(top = if (index == 0) 0.dp else 20.dp, bottom = 10.dp)) } }
        list(set, wanted(group.items), "$id $index", look)
    }
}

private fun LazyListScope.list(set: SeriesSet, items: List<SeriesItem>, id: String, look: ListStyle) {
    fun single(content: @Composable () -> Unit) = item(id, set.layout) { ComponentContent(look) { content() } }
    when (set.layout) {
        SeriesLayout.RAIL -> single { CoverRail(items, set.size, set.ranked) }
        SeriesLayout.GRID -> grid(items, id, look)
        SeriesLayout.LARGE -> single { HeroCarousel(items) }
        SeriesLayout.FULL -> single { FullHero(items) }
        SeriesLayout.FOCUS -> single { FocusHero(items) }
        SeriesLayout.COLUMNS -> single { RankedColumns(items, set.rows.toInt().coerceAtLeast(1)) }
        SeriesLayout.COMPACT, SeriesLayout.ROWS, SeriesLayout.RANKING, SeriesLayout.UPDATES -> rows(items, set.layout, set.days, id, look)
    }
}

private fun LazyListScope.rows(items: List<SeriesItem>, wanted: SeriesLayout, days: Boolean, id: String, look: ListStyle) {
    if (look.showsCovers) return grid(if (wanted == SeriesLayout.UPDATES) items.distinctBy { it.id }.map { it.short() } else items.map { if (it.progress == null) it else it.short() }, id, look)
    // Tall rows are for those that have something to say in them.
    val layout = if (wanted == SeriesLayout.ROWS && items.none { it.description != null || it.tags.isNotEmpty() }) SeriesLayout.COMPACT else wanted
    val hasDays = days && layout == SeriesLayout.UPDATES
    // Days need the whole width.
    rows(items, id, layout, look, columns = if (hasDays) 1 else look.rowColumns) { index, row, item ->
        ComponentContent(look, index > 0) { Column {
            val day = if (hasDays) item.day else null
            if (day != null && day != items.getOrNull(index - 1)?.day) DayHeading(Dates.name(day), Modifier.padding(top = if (index == 0) 0.dp else 16.dp, bottom = 4.dp))
            SeriesButton(item) {
                Column(Modifier.striped(row, palette)) {
                    SeriesRow(item, layout, index + 1, Modifier.padding(horizontal = Sizes.margin, vertical = Sizes.row), hidesAge = hasDays)
                    RowLine(Sizes.text(if (layout == SeriesLayout.ROWS) Sizes.card else Sizes.cover))
                }
            }
        } }
    }
}

/** Such as a day, with a line up to the edge. */
@Composable
private fun GroupHeading(group: SeriesGroup, modifier: Modifier) = Row(modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
    Text(group.title, Modifier.semantics { heading() }, style = Fonts.subheadline.semibold)
    group.subtitle?.let { Text(it, style = Fonts.footnote, color = palette.muted) }
    HorizontalLine(Modifier.weight(1f))
}

@Composable
private fun CoverRail(items: List<SeriesItem>, size: CoverSize, ranked: Boolean) {
    val base = when (size) {
        CoverSize.SMALL -> 100.dp
        CoverSize.MEDIUM -> Sizes.card
        CoverSize.LARGE -> 160.dp
    }
    val scale = LocalDensity.current.fontScale.coerceIn(1f, 1.6f)
    val width = base * palette.style.cardScale.toFloat() * scale
    // Room for two-line titles, so the page doesn't jump while the rail scrolls.
    val text = when (palette.style.card) {
        CardLook.BELOW -> 62.dp
        CardLook.BOXED -> 70.dp
        CardLook.ON_COVER -> 0.dp
    }
    Rail(Modifier.heightIn(min = width / palette.coverAspect + text * scale)) { itemsIndexed(items) { index, item -> CoverCard(item, width, if (ranked) index + 1 else null) } }
}

/** Things side by side that come to rest at the screen's margin. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Rail(modifier: Modifier = Modifier, content: LazyListScope.() -> Unit) {
    // As many as are seen at once are made ahead, before the rail itself scrolls in.
    val state = rememberLazyListState(prefetchStrategy = remember { LazyListPrefetchStrategy(4) })
    LazyRow(
        modifier.fillMaxWidth(), state, PaddingValues(horizontal = Sizes.margin), horizontalArrangement = Arrangement.spacedBy(Sizes.gap),
        flingBehavior = rememberSnapFlingBehavior(state, SnapPosition.Start), content = content,
    )
}

/** Below a cover there is room for one line, so it says what the list is about. */
private fun SeriesItem.short(): SeriesItem {
    val theirs = progress?.let { listOfNotNull(it.status?.title, it.place) }
    val line = (theirs ?: listOfNotNull(chapter, updatedAt?.let(Dates::age))).joinToString(" · ")
    return copy(caption = Caption(line, line))
}

val SeriesItem.day get() = updatedAt?.let(Dates::date)?.let { Dates.day(it.epochSecond) }
