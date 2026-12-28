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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** Shows all chapters to jump to another one. */
@Composable
fun ReaderChapterList(model: ReaderModel, onClosed: () -> Unit) = Sheet(onClosed, isHalf = true) { close ->
    var text by remember { mutableStateOf("") }
    // parity: reader.find-chapter
    val found = remember(text) { model.chapters(text) }
    val open = { chapter: Chapter ->
        close()
        if (chapter.id != model.current.id) model.jump(chapter)
    }
    val list = rememberLazyListState((model.chapters.indexOfFirst { it.id == model.current.id } - 3).coerceAtLeast(0))
    SheetBar(T.reader.chapters, trailing = { BarTextButton(T.common.done, onClick = close) })
    SearchField(text, { text = it }, T.reader.findAChapter) { found.firstOrNull()?.let(open) }
    if (found.isEmpty()) NoResults(text)
    LazyColumn(state = list) {
        items(found, { it.id }) { chapter ->
            val isCurrent = chapter.id == model.current.id
            val isRead = model.isRead(chapter)
            Column(Modifier.clickable { open(chapter) }) {
                Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    RowTitles(chapter.name, model.title(chapter), Modifier.weight(1f).faded(if (isRead && !isCurrent) 0.5f else 1f), Fonts.subheadline.semibold)
                    if (isCurrent) Symbol(R.drawable.ic_book_fill, T.reader.openNow, size = 20.dp) else if (isRead) Symbol(R.drawable.ic_check, T.reader.isRead, size = 16.dp, tint = palette.muted)
                }
                HorizontalLine(Modifier.padding(start = Sizes.margin))
            }
        }
    }
}
