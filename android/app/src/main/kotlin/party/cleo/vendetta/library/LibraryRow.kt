package party.cleo.vendetta.library

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.components.GenreSquares
import party.cleo.vendetta.components.SeriesCard
import party.cleo.vendetta.core.CardLook
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.UnreadMark
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.RowLine
import party.cleo.vendetta.design.SelectionMark
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.settings.AppSettings

@Composable
fun LibraryRow(index: Int, entry: LibraryEntry, isPinned: Boolean, isSelected: Boolean?, onHold: (() -> Unit)?, onClick: () -> Unit) {
    val tracking = entry.tracking
    Column(Modifier.striped(index, palette).pressable(onHold = onHold, onClick = onClick)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = Sizes.row), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
            Cover(entry.item.cover, Sizes.cover, isMature = entry.item.mature) {
                GenreSquares(entry.item.genres, Modifier.align(Alignment.BottomEnd), 4)
                if (isSelected != null) SelectionMark(isSelected)
            }
            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                Text(entry.item.title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    Labelled(tracking.status.symbol, tracking.status.title, tracking.status.color())
                    tracking.score?.let { Labelled(R.drawable.ic_star_fill, score(it), palette.star) }
                    if (isPinned) Symbol(R.drawable.ic_keep_fill, T.library.pinned, size = 15.dp, tint = palette.muted)
                    if (entry.isPending) Symbol(R.drawable.ic_sync, T.library.waitingToBeSent, size = 15.dp, tint = palette.muted)
                }
                Text(entry.place, style = Fonts.caption.digits, color = palette.muted)
            }
        }
        RowLine(Sizes.text())
    }
}

@Composable
fun Labelled(icon: Int, text: String, color: Color, style: androidx.compose.ui.text.TextStyle = Fonts.footnote) =
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        Symbol(icon, size = 15.dp, tint = color)
        Text(text, style = style, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }

val LibraryEntry.place: String
    get() {
        val latest = item.chapter ?: return tracking.chapter?.let { T.library.chapter(it) } ?: T.library.notStarted
        val read = tracking.chapter ?: return T.library.notStartedLatest(latest)
        val unread = unreadCount?.toInt() ?: 0
        return T.library.chapterOf(number = read, total = latest) + if (unread > 0) " · " + T.library.unread(unread.toInt()) else ""
    }

// parity: library.unread
@Composable
fun LibraryCell(entry: LibraryEntry, isPinned: Boolean, isSelected: Boolean?, onHold: (() -> Unit)?, onClick: () -> Unit) {
    val unread = entry.unreadCount ?: 0u
    val style = palette.style
    Box(Modifier.pressable(onHold = onHold, onClick = onClick)) {
        SeriesCard(entry.item, entry.tracking.chapter?.let { T.library.chapterShort(it) } ?: entry.tracking.status.title) {
            Row(Modifier.align(Alignment.TopEnd), verticalAlignment = Alignment.CenterVertically) {
                // parity: library.pin
                if (isPinned) Box(Modifier.padding(5.dp).size(18.dp).background(palette.primary, CircleShape), Alignment.Center) {
                    Symbol(R.drawable.ic_keep_fill, T.library.pinned, size = 11.dp, tint = palette.onPrimary)
                }
                if (unread > 0u) when (AppSettings.options.unreadMark) {
                    UnreadMark.NUMBER -> Text(
                        "$unread",
                        Modifier.padding(5.dp).background(palette.primary, palette.control).padding(horizontal = 7.dp, vertical = 3.dp)
                            .semantics { contentDescription = T.library.unread(unread.toInt()) },
                        style = Fonts.caption2.bold.digits, color = palette.onPrimary,
                    )
                    UnreadMark.DOT -> Box(
                        Modifier.padding(7.dp).size(12.dp).background(palette.primary, CircleShape).border(0.5.dp, Color.Black.faded(0.35f), CircleShape)
                            .semantics { contentDescription = T.library.unread(unread.toInt()) },
                    )
                    UnreadMark.OFF -> {}
                }
            }
            GenreSquares(entry.item.genres, Modifier.align(if (style.card == CardLook.ON_COVER || style.showsFacts || style.showsScore) Alignment.TopStart else Alignment.BottomEnd))
            // parity: library.progress
            entry.progress?.takeIf { AppSettings.options.showsProgress }?.let { progress ->
                Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color.Black.faded(0.45f))) {
                    Box(Modifier.fillMaxHeight().fillMaxWidth(progress.toFloat()).background(entry.tracking.status.color()))
                }
            }
            if (isSelected != null) SelectionMark(isSelected)
        }
    }
}
