package party.cleo.vendetta.series

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.components.ListStyle
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterLayout
import party.cleo.vendetta.core.ChapterListItem
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** The chapters that stand side by side: one in a list, and as many as fit in a grid. Every volume starts a new line. */
fun ChapterListModel.LoadedList.lines(look: ListStyle): List<List<ChapterListItem>> {
    if (options.layout != ChapterLayout.GRID) return content.items.map(::listOf)
    val columns = look.chapterColumns(content.needsWideTiles)
    val lines = mutableListOf<MutableList<ChapterListItem>>()
    for (row in content.items) if (lines.isEmpty() || row.volumeHeading != null || lines.last().size == columns) lines += mutableListOf(row) else lines.last() += row
    return lines
}

/** The chapters as small tiles with their numbers, so that a long series fits on a few screens. */
// parity: chapters.grid
fun LazyListScope.chapterTiles(model: ChapterListModel, listed: ChapterListModel.LoadedList, look: ListStyle) {
    val columns = look.chapterColumns(listed.content.needsWideTiles)
    items(listed.lines(look), { ROW_KEY_PREFIX + it.first().id }, { "chapter tiles" }) { line ->
        Column {
            line.first().volumeHeading?.let { VolumeRow(model, it, listed) }
            Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = Sizes.gap / 2), Arrangement.spacedBy(Sizes.gap)) {
                line.forEach { row -> listed.chaptersById[row.id]?.let { ChapterTile(model, it, row, listed, Modifier.weight(1f)) } }
                repeat(columns - line.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun ChapterTile(model: ChapterListModel, chapter: Chapter, row: ChapterListItem, listed: ChapterListModel.LoadedList, modifier: Modifier) {
    val selection = model.selection
    val isSelected = selection != null && row.id in selection.ids
    val isDownloaded = model.downloads[row.id] is DownloadState.Completed
    // The tile of the next chapter, or while selecting those that are.
    val isFilled = if (selection == null) row.isNext else isSelected
    val front = if (isFilled) palette.onPrimary else if (row.isRead) palette.muted else palette.text
    val spokenText = listOfNotNull(
        chapter.name, row.subtitle, row.progressText, T.chapters.next.takeIf { row.isNext }, T.chapters.isRead.takeIf { row.isRead }, T.chapters.isLocked.takeIf { row.isLocked },
        T.downloads.downloaded.takeIf { isDownloaded }, T.chapters.bookmarked.takeIf { row.isBookmarked },
    ).joinToString()
    LongPressMenu(model.hasMenu(row), modifier = modifier, menu = { ChapterMenu(model, chapter, row, listed) }) { hold ->
        Box(
            Modifier.fillMaxWidth().clip(palette.control).background(if (isFilled) palette.primary else palette.fill.faded(if (row.isRead) 0.35f else 1f)).highlighted(row.id == model.highlightedChapter)
                .pressable(onHold = hold) { if (selection == null) model.open(chapter, listed.content) else selection.toggle(row.id) }
                .semantics { selected = isSelected }.heightIn(min = 44.dp).padding(horizontal = 4.dp),
            Alignment.Center,
        ) {
            Text(row.tileLabel, Modifier.clearAndSetSemantics { contentDescription = spokenText }, style = if (row.isRead) Fonts.subheadline else Fonts.subheadline.semibold, color = front, maxLines = 1, overflow = TextOverflow.Ellipsis, autoSize = TextAutoSize.StepBased(10.sp, Fonts.subheadline.fontSize))
            Row(Modifier.align(Alignment.TopEnd).padding(top = 4.dp), Arrangement.spacedBy(1.dp)) {
                val marks = if (isFilled) palette.onPrimary else palette.muted
                if (row.isLocked) Symbol(R.drawable.ic_lock_fill, size = 10.dp, tint = marks)
                if (isDownloaded) Symbol(R.drawable.ic_arrow_downward, size = 10.dp, tint = marks)
                if (row.isBookmarked) Symbol(R.drawable.ic_bookmark_fill, size = 10.dp, tint = if (isFilled) palette.onPrimary else palette.link)
            }
        }
    }
}
