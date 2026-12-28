package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.CardLook
import party.cleo.vendetta.core.RankLook
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LocalIsLoading
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.hiddenWhileLoading
import party.cleo.vendetta.design.lines
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.settings.AppSettings

/** A series as a cover with its title, wherever there are several next to each other. The style says what goes where. */
@Composable
fun SeriesCard(
    item: SeriesItem, /** Instead of what the item says, below the title. */ caption: String? = null, /** Null fills the column of a grid, where the user can leave titles out. */ width: Dp? = null,
    rank: Int? = null, /** On top of the cover. */ marks: @Composable BoxScope.() -> Unit = {},
) {
    val palette = palette
    val style = palette.style
    val hasText = width != null || AppSettings.options.titlesBelowCovers
    // The note stands above the cover where facts are on it.
    val line = caption ?: if (style.showsFacts) item.caption.besideFacts else item.caption.defaultText
    val note = item.note.takeIf { style.showsFacts && item.kind != null }
    // A reason such as "Because you read…" names the series at its end.
    val noteLines = if (caption == null && item.note != null) 2 else 1
    val size = if (width == null) Modifier.fillMaxWidth() else Modifier.width(width)
    val titleSemantics = if (hasText) Modifier else Modifier.semantics { contentDescription = item.title }
    @Composable
    fun Note(modifier: Modifier) {
        if (note != null) Text(note, modifier.fillMaxWidth(), style = Fonts.caption2.semibold, color = palette.muted, textAlign = TextAlign.Center, maxLines = noteLines, overflow = TextOverflow.Ellipsis)
    }
    @Composable
    fun CardCover(isBare: Boolean, more: @Composable BoxScope.() -> Unit = {}) = Cover(item.cover, width, isUnclipped = isBare, isMature = item.mature) {
        more()
        if (style.showsFacts) FactStrip(item, Modifier.align(Alignment.BottomStart).hiddenWhileLoading().padding(6.dp))
        val score = item.score
        if (style.showsScore && score != null) Row(
            Modifier.align(Alignment.BottomEnd).padding(4.dp).background(Color.Black.faded(0.55f), CircleShape).heightIn(min = 20.dp).padding(horizontal = 6.dp).clearAndSetSemantics { contentDescription = T.lists.score(score) },
            Arrangement.spacedBy(2.dp), Alignment.CenterVertically,
        ) {
            Symbol(R.drawable.ic_star_fill, size = 10.dp, tint = Color.White)
            Text(score, style = Fonts.caption2.semibold.digits, color = Color.White, maxLines = 1, softWrap = false)
        }
        marks()
        if (rank != null && style.rank == RankLook.CORNER) RankBadge(rank, Modifier.align(Alignment.TopStart))
    }
    RankedCover(rank.takeIf { style.rank == RankLook.LARGE }) {
        when (style.card) {
            CardLook.BELOW -> Column(size.then(titleSemantics), Arrangement.spacedBy(6.dp)) {
                Note(Modifier)
                CardCover(false)
                if (hasText) CoverText(item.title, line, noteLines)
            }
            CardLook.BOXED -> {
                val shape = RoundedCornerShape(palette.cornerRadius)
                Column(size.then(titleSemantics).clip(shape).background(palette.card).then(if (style.isOutlined) Modifier.border(1.dp, palette.border, shape) else Modifier)) {
                    Note(Modifier.padding(vertical = 6.dp))
                    CardCover(true)
                    // In a row, all boxes are as high as each other.
                    if (hasText) Box(Modifier.padding(horizontal = 9.dp, vertical = 8.dp)) { CoverText(item.title, line, noteLines, isEven = true) }
                }
            }
            CardLook.ON_COVER -> Box(size.then(titleSemantics)) {
                CardCover(false) {
                    val textScrim = if (LocalIsLoading.current) Modifier else Modifier.background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.85f))))
                    if (hasText) Column(
                        Modifier.align(Alignment.BottomStart).fillMaxWidth().then(textScrim).padding(start = 9.dp, end = 9.dp, top = 45.dp, bottom = 9.dp),
                        Arrangement.spacedBy(2.dp),
                    ) {
                        Text(item.title, style = Fonts.footnote.bold, color = Color.White, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (line != null) Text(line, style = Fonts.caption2.copy(fontWeight = FontWeight.Medium), color = Color.White.faded(0.8f), maxLines = noteLines, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/** Large numbers stand behind the cover. */
@Composable
private fun RankedCover(rank: Int?, card: @Composable () -> Unit) {
    if (rank == null) return card()
    val palette = palette
    Row(horizontalArrangement = Arrangement.spacedBy((-10).dp), verticalAlignment = Alignment.Bottom) {
        val size = with(LocalDensity.current) { 76.dp.toSp() }
        Text(
            "$rank", Modifier.offset(y = 12.dp).semantics { contentDescription = T.lists.rank(rank) }, style = TextStyle(fontSize = size, lineHeight = size, fontWeight = FontWeight.Black, letterSpacing = (-0.08).em).digits,
            color = if (rank <= 3) palette.rank(rank) else palette.muted.faded(0.55f), softWrap = false,
        )
        // Sets it apart from the number.
        Box(Modifier.drawBehind {
            val edge = 2.dp.toPx()
            drawRoundRect(palette.background, Offset(-edge, -edge), Size(this.size.width + 2 * edge, this.size.height + 2 * edge), CornerRadius(palette.cornerRadius.toPx() + edge))
        }) { card() }
    }
}

/** What stands below a cover. */
@Composable
private fun CoverText(title: String, subtitle: String?, subtitleLines: Int, /** Always takes two lines. */ isEven: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(title, style = Fonts.footnote.semibold, minLines = if (isEven) 2 else 1, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (subtitle != null) Text(subtitle, style = Fonts.caption, color = palette.muted, minLines = if (isEven) subtitleLines else 1, maxLines = lines(subtitleLines), overflow = TextOverflow.Ellipsis)
    }
}
