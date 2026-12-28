package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.MetadataRow
import party.cleo.vendetta.core.Publication
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.FirstFittingWidth
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Slanted
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.library.color
import party.cleo.vendetta.settings.color

/** Type, status and score in one slanted strip. */
@Composable
fun FactStrip(item: SeriesItem, modifier: Modifier = Modifier) {
    val (kind, status, score) = Triple(item.kind, item.status, item.score)
    if (kind == null && status == null && score == null) return
    val density = LocalDensity.current
    @Composable
    fun Strip(hasIcon: Boolean, hasKind: Boolean) = Row(
        Modifier.clip(RoundedCornerShape(minOf(palette.cornerRadius, 6.dp))).background(Color.Black.faded(0.78f)).height(20.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (hasKind && kind != null) Row(Modifier.padding(horizontal = 7.dp), Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
            if (hasIcon) Symbol(R.drawable.ic_book, size = 12.dp)
            Text(kind, style = Fonts.caption2.bold, maxLines = 1, softWrap = false)
        }
        if (status != null) Box(Modifier.size(26.dp, 20.dp).background(if (isEink) Color.Transparent else publicationColors.getValue(status), Slanted(6.dp)), Alignment.Center) { Symbol(status.symbol, size = 12.dp) }
        if (score != null) Row(Modifier.padding(horizontal = 6.dp), Arrangement.spacedBy(2.dp), Alignment.CenterVertically) {
            if (hasIcon || !hasKind) Symbol(R.drawable.ic_scale_fill, size = 11.dp)
            Text(score, style = Fonts.caption2.bold.digits, maxLines = 1, softWrap = false)
        }
    }
    CompositionLocalProvider(LocalContentColor provides Color.White, LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.2f))) {
        // The type goes first where there is no room.
        FirstFittingWidth(
            { Strip(hasIcon = true, hasKind = true) }, { Strip(hasIcon = false, hasKind = true) }, { Strip(hasIcon = false, hasKind = false) },
            modifier = modifier.clearAndSetSemantics { contentDescription = listOfNotNull(kind, status?.let { Texts.labeled(it) { it.label() } }, score?.let { T.lists.score(it) }).joinToString() },
        )
    }
}

private val publicationColors by lazy { Publication.entries.associateWith { color(it.color()) ?: Color.Gray } }
private val Publication.symbol
    get() = when (this) {
        Publication.RELEASING -> R.drawable.ic_play_arrow_fill
        Publication.COMPLETED -> R.drawable.ic_check
        Publication.HIATUS -> R.drawable.ic_pause_fill
        Publication.CANCELLED -> R.drawable.ic_close
        Publication.UPCOMING -> R.drawable.ic_schedule
    }

/** What is known about something, line by line. */
@Composable
fun FactList(rows: List<MetadataRow>) {
    val isStriped = palette.style.isStriped
    val isInline = palette.style.hasInlineFacts && LocalDensity.current.fontScale <= 1.5f
    Column(Modifier.fillMaxWidth().padding(horizontal = if (isStriped) 0.dp else Sizes.margin).panel(palette)) {
        rows.forEachIndexed { index, row ->
            if (index > 0 && !isStriped) HorizontalLine()
            val space = Modifier.fillMaxWidth().striped(index, palette).padding(horizontal = if (isStriped) Sizes.margin else palette.inset(14.dp).calculateStartPadding(LayoutDirection.Ltr), vertical = 10.dp)
            val values = @Composable {
                row.value?.let { SelectionContainer { Text(it, style = Fonts.subheadline) } }
                if (row.chips.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    val isShort = row.chips.size > 1 && row.chips.all { it.image != null }
                    row.chips.forEach { ChipView(it, isShort) }
                }
            }
            if (isInline) Row(space, Arrangement.spacedBy(12.dp)) {
                // Level with the first line of chips.
                Text(row.label, Modifier.padding(top = if (row.value == null) 8.dp else 0.dp).width(116.dp.scaledWithText), style = Fonts.subheadline, color = palette.muted)
                Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) { values() }
            } else Column(space, Arrangement.spacedBy(6.dp)) {
                Text(row.label, style = Fonts.caption, color = palette.muted)
                values()
            }
        }
    }
}
