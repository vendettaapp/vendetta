package party.cleo.vendetta.reader

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Line
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Titles
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** All chapters, to go to another one. */
@Composable
fun ChapterSheet(model: ReaderModel, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    val list = rememberLazyListState((model.chapters.indexOfFirst { it.id == model.current.id } - 3).coerceAtLeast(0))
    SheetBar(T.reader.chapters, trailing = { BarButton(T.common.done, onClick = close) })
    LazyColumn(state = list) {
        items(model.chapters, { it.id }) { chapter ->
            val isCurrent = chapter.id == model.current.id
            val isRead = model.isRead(chapter)
            Column(Modifier.clickable {
                close()
                if (!isCurrent) model.jump(chapter)
            }) {
                Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Titles(chapter.name, chapter.subtitle, Modifier.weight(1f).alpha(if (isRead && !isCurrent) 0.5f else 1f), Fonts.subheadline.semibold)
                    if (isCurrent) Symbol(R.drawable.ic_book_fill, T.reader.openNow, size = 20.dp) else if (isRead) Symbol(R.drawable.ic_check, T.reader.isRead, size = 16.dp, tint = palette.muted)
                }
                Line(Modifier.padding(start = Sizes.margin))
            }
        }
    }
}
