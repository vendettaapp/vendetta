package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Progress
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.hasLargeText
import party.cleo.vendetta.design.hiddenWhileLoading
import party.cleo.vendetta.design.lines
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.library.Labelled
import party.cleo.vendetta.library.color
import party.cleo.vendetta.library.title

/** Everything a list says about one series. */
@Composable
fun SeriesRow(item: SeriesItem, layout: SeriesLayout, rank: Int, modifier: Modifier = Modifier, /** It stands above the rows of its day. */ hidesAge: Boolean = false) {
    val isRich = layout == SeriesLayout.ROWS
    val isLarge = hasLargeText
    val showsFacts = palette.style.showsFacts
    val width = if (isRich) Sizes.card else Sizes.cover
    val height = width / palette.coverAspect
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(Sizes.gap), if (isRich) Alignment.Top else Alignment.CenterVertically) {
        if (layout == SeriesLayout.RANKING) {
            Column(Modifier.widthIn(min = 26.dp), Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally) {
                Text("${item.rank ?: rank}", style = Fonts.headline.digits, color = palette.muted, softWrap = false)
                ChangeMark(item.change)
            }
        }
        Cover(item.cover, width, isMature = item.mature) {
            GenreSquares(item.genres, Modifier.align(Alignment.BottomEnd), if (isRich) 6 else 4)
            TrackedBadge(item.id, isSmall = true)
        }
        if (layout == SeriesLayout.COLUMNS) {
            Column(Modifier.widthIn(min = 34.dp), Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally) {
                Text("$rank", style = Fonts.title2.copy(fontWeight = FontWeight.ExtraBold).digits, color = if (rank <= 3) palette.link else palette.text, softWrap = false)
                ChangeMark(item.change)
            }
        }
        Column(
            Modifier.weight(1f).then(if (isRich && LocalDensity.current.fontScale <= 1.3f) Modifier.height(height) else Modifier),
            Arrangement.spacedBy(Sizes.lines),
        ) {
            item.relation?.let {
                Text(it, Modifier.border(1.dp, palette.border, RoundedCornerShape(4.dp)).padding(horizontal = 6.dp, vertical = 2.dp), style = Fonts.caption2.semibold, color = palette.muted, maxLines = 1)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(item.title, Modifier.weight(1f).alignByBaseline(), style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (isRich) item.rank?.let { Text("#$it", Modifier.alignByBaseline(), style = Fonts.caption.semibold.digits, color = palette.link, softWrap = false) }
            }
            if (layout != SeriesLayout.UPDATES && layout != SeriesLayout.COLUMNS) item.originalTitle?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = lines(1), overflow = TextOverflow.Ellipsis) }
            val progress = item.progress
            if (progress != null) {
                ProgressLine(progress)
                if (isLarge) ProgressNumbers(progress)
                item.subtitle?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = lines(1), overflow = TextOverflow.Ellipsis) }
            } else if (layout == SeriesLayout.UPDATES) {
                UpdateRow(item, hidesAge)
            } else {
                // In columns, the facts under it already say what it is. In others, a note can be why it is suggested, which names other series.
                // parity: page.for-you
                val hasStrip = layout == SeriesLayout.COLUMNS && showsFacts
                val line = item.note ?: if (hasStrip && item.genres.isNotEmpty()) item.genres.take(3).joinToString(" · ") else item.subtitle
                if (line != null) Text(line, style = Fonts.footnote, color = palette.muted, maxLines = lines(if (item.note == null || layout == SeriesLayout.COLUMNS) 1 else 2), overflow = TextOverflow.Ellipsis)
                if (hasStrip) FactStrip(item, Modifier.hiddenWhileLoading()) else StatLine(item.stats)
            }
            if (isRich) {
                if (item.tags.isNotEmpty()) {
                    Text(item.tags.joinToString(" · "), style = Fonts.caption, color = palette.link, maxLines = lines(1), overflow = TextOverflow.Ellipsis)
                }
                // Takes what is left, so that every row is as tall as its cover.
                item.description?.let {
                    Text(remember(it) { withHiddenSpoilers(it) }, Modifier.weight(1f, fill = false), style = Fonts.caption, color = palette.muted, maxLines = 5, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (!isLarge) item.progress?.let { ProgressNumbers(it) }
        // Unless a star says it already.
        val score = item.score
        if (layout == SeriesLayout.RANKING && score != null && item.stats.none { it.icon == "star" }) Text(
            score, Modifier.background(palette.fill, RoundedCornerShape(minOf(palette.cornerRadius, 6.dp))).edged(RoundedCornerShape(minOf(palette.cornerRadius, 6.dp))).padding(horizontal = 7.dp, vertical = 4.dp).semantics { contentDescription = T.lists.score(score) },
            style = Fonts.footnote.semibold.digits, softWrap = false,
        )
    }
}

/** "91 / 92", or only the latest chapter. */
val Progress.place: String?
    get() {
        val read = chapter ?: return total
        return total?.let { "$read / $it" } ?: read
    }

/** Where another user is with a series: "Reading 6 days ago". */
@Composable
private fun ProgressLine(progress: Progress) = FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
    progress.status?.let { Text(it.title, style = Fonts.footnote.semibold, color = it.color(), maxLines = 1) }
    progress.updatedAt?.let(Dates::age)?.let { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 1) }
}

@Composable
private fun ProgressNumbers(progress: Progress) = Column(verticalArrangement = Arrangement.spacedBy(Sizes.lines), horizontalAlignment = Alignment.End) {
    progress.place?.let { Text(it, style = Fonts.footnote.semibold.digits, color = if (progress.chapter == null) palette.muted else palette.text, softWrap = false) }
    progress.score?.let { Labelled(R.drawable.ic_star_fill, it, palette.star, Fonts.caption) }
}

@Composable
private fun UpdateRow(item: SeriesItem, hidesAge: Boolean) {
    val perform = LocalActionHandler.current
    val isLarge = hasLargeText
    val facts: @Composable RowScope.() -> Unit = {
        item.chapter?.let { Text(it, style = Fonts.footnote.semibold, color = palette.link, maxLines = 1) }
        item.by.take(2).forEach { group ->
            val action = group.action
            Text(
                group.text, (if (isLarge) Modifier else Modifier.weight(1f, fill = false)).then(if (action == null) Modifier else Modifier.clickable { perform(action) }),
                style = Fonts.footnote, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (!hidesAge) item.updatedAt?.let(Dates::age)?.let { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 1) }
    }
    // One line, whose names give way, unless hardly anything would be left of them.
    if (isLarge) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) { facts() } else Row(horizontalArrangement = Arrangement.spacedBy(6.dp), content = facts)
    if (item.subtitle != null || item.stats.isNotEmpty()) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            item.subtitle?.let { Text(it, Modifier.weight(1f, fill = false), style = Fonts.caption, color = palette.muted, maxLines = lines(1), overflow = TextOverflow.Ellipsis) }
            StatLine(item.stats)
        }
    }
}
