package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.Badge
import party.cleo.vendetta.core.CardLook
import party.cleo.vendetta.core.ControlLook
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.library.title
import party.cleo.vendetta.settings.AppSettings

/** What covers say about a series besides its facts. */
@Composable
fun BoxScope.SeriesMarks(item: SeriesItem) {
    val style = palette.style
    val isOnCover = style.card == CardLook.ON_COVER
    TrackedBadge(item.id)
    GenreSquares(item.genres, Modifier.align(if (isOnCover || style.showsFacts || style.showsScore) Alignment.TopStart else Alignment.BottomEnd))
    if (item.badges.isNotEmpty() && !(style.showsFacts && item.kind != null)) {
        Row(Modifier.align(if (isOnCover) Alignment.TopStart else Alignment.BottomStart).padding(6.dp), Arrangement.spacedBy(4.dp)) { item.badges.forEach { BadgeView(it) } }
    }
}

@Composable
fun RankBadge(rank: Int, modifier: Modifier) {
    val corner = palette.cornerRadius
    Box(
        modifier.background(palette.rank(rank), RoundedCornerShape(topStart = corner, bottomEnd = corner)).height(24.dp.scaledWithText).widthIn(min = 24.dp.scaledWithText).padding(horizontal = 4.dp)
            .semantics { contentDescription = T.lists.rank(rank) },
        Alignment.Center,
    ) { Text("$rank", style = Fonts.caption.bold.digits, color = Color.White, softWrap = false) }
}

@Composable
fun BadgeView(badge: Badge) {
    val color = badge.accent?.let(palette::colorNamed) ?: palette.muted
    Text(
        // Only the first letter: not every language writes all words with a capital.
        badge.text.replaceFirstChar(Char::uppercase),
        Modifier.background(if (isEink) palette.background else color.faded(0.16f), palette.control).edged(palette.control).padding(horizontal = 7.dp, vertical = 3.dp),
        style = Fonts.caption2.bold, color = color, maxLines = 1,
    )
}

/** Marks covers of series that are already tracked. */
// parity: page.marks
@Composable
fun BoxScope.TrackedBadge(id: String, /** For the covers of rows. */ isSmall: Boolean = false) {
    val status = app.library?.entry(id)?.tracking?.status
    if (status == null || !AppSettings.options.marksTracked) return
    Box(Modifier.align(Alignment.TopEnd).padding(if (isSmall) 3.dp else 5.dp).size(if (isSmall) 18.dp else 24.dp).background(Color.Black.faded(0.65f), if (palette.style.controls == ControlLook.SQUARE) palette.control else CircleShape), Alignment.Center) {
        Symbol(status.symbol, status.title, size = if (isSmall) 11.dp else 14.dp, tint = Color.White)
    }
}
