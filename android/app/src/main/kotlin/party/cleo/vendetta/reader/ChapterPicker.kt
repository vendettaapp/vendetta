package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.ChapterMatch
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.RowTitles
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** Lets the user pick the right chapter from the source's list. */
// parity: chapters.match
@Composable
fun ChapterPicker(model: ReaderModel, chapter: ReaderChapter, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    var query by remember { mutableStateOf("") }
    val chapters = chapter.lookup?.chapters.orEmpty()
    val bestMatch = chapter.sourceChapter?.id ?: when (val result = chapter.lookup?.result) {
        is ChapterMatch.Found -> chapters[result.index.toInt()].id
        is ChapterMatch.Unmatched -> result.nearest?.let { chapters[it.toInt()].id }
        null -> null
    }
    val shown = chapters.filter { it.name.contains(query, ignoreCase = true) }
    SheetBar(T.reader.whichOneIs(chapter.chapter.name), leading = { BarTextButton(T.common.cancel, onClick = close) })
    SearchField(query, { query = it }, T.search.search)
    LazyColumn(state = rememberLazyListState((chapters.indexOfFirst { it.id == bestMatch } - 3).coerceAtLeast(0)), contentPadding = PaddingValues(bottom = 24.dp)) {
        item {
            Text(
                chapter.link?.sourceName?.let { T.reader.chaptersOn(it) } ?: T.reader.chaptersOnSource,
                Modifier.padding(horizontal = Sizes.margin, vertical = 8.dp), style = Fonts.footnote, color = palette.muted,
            )
        }
        // Without keys, as a source can list the same chapter twice.
        items(shown) { source ->
            Column(Modifier.background(if (source.id == bestMatch) palette.fill else Color.Transparent).clickable { model.matchChapter(source, chapter) }) {
                Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Sizes.margin, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    RowTitles(source.name, listOfNotNull(source.releasedAt?.let { Dates.age(it * 1000) }, source.group).joinToString(" · ").ifEmpty { null }, style = Fonts.subheadline.semibold)
                }
                HorizontalLine(Modifier.padding(start = Sizes.margin))
            }
        }
    }
}

@Composable
fun UnmatchedChapterView(model: ReaderModel, chapter: ReaderChapter, modifier: Modifier = Modifier) = EmptyView(
    T.reader.whichChapterIsIt, R.drawable.ic_help, chapter.chapter.name.let { name -> chapter.link?.sourceName?.let { T.reader.nothingClear(chapter = name, source = it) } ?: T.reader.nothingClearOnSource(name) }, modifier,
) { Pill(T.reader.chooseChapter, Modifier.padding(top = 4.dp)) { model.chapterToMatch = chapter } }
