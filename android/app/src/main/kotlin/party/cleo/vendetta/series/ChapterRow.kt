package party.cleo.vendetta.series

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.comments.CommentMenu
import party.cleo.vendetta.comments.ProviderIcon
import party.cleo.vendetta.components.StatLine
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterListItem
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.core.ReadUpToOption
import party.cleo.vendetta.core.ReleaseGroup
import party.cleo.vendetta.core.Upload
import party.cleo.vendetta.core.VolumeHeading
import party.cleo.vendetta.core.chapterActions
import party.cleo.vendetta.core.chapterCommentsPage
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.lines
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.downloads.DownloadMark
import party.cleo.vendetta.settings.AppSettings

/** While selecting, the menu only selects up to a chapter, which the one that the range starts at has no use for. */
fun ChapterListModel.hasMenu(row: ChapterListItem) = selection?.state?.anchor != row.id

@Composable
fun MenuScope.ChapterMenu(model: ChapterListModel, chapter: Chapter, row: ChapterListItem, listed: ChapterListModel.LoadedList) {
    model.selection?.let { return Item(T.chapters.selectUpToHere, R.drawable.ic_done_all) { it.selectRange(row.id) } }
    val actions = remember(row) { chapterActions(listOf(row)) }
    if (model.links.isNotEmpty()) {
        Item(T.chapters.readIt, R.drawable.ic_menu_book) { model.open(chapter, listed.content) }
        // parity: chapters.from-first-page
        if (row.progressText != null) Item(T.chapters.readFromFirstPage, R.drawable.ic_restart_alt) { model.open(chapter, listed.content, fromFirstPage = true) }
        // parity: chapters.private
        if (!AppSettings.options.isPrivate) Item(T.chapters.readPrivately, R.drawable.ic_visibility_off) { model.open(chapter, listed.content, isPrivate = true) }
    }
    Item(T.chapters.details, R.drawable.ic_info) { model.openedChapter = chapter }
    // parity: chapters.comments
    CommentMenu(T.chapters.comments) { model.showComments(it, chapter) }
    GroupMenu(chapter)
    Item(if (row.isBookmarked) T.chapters.removeBookmark else T.chapters.bookmark, if (row.isBookmarked) R.drawable.ic_bookmark_remove else R.drawable.ic_bookmark) { model.bookmark(listOf(chapter), !row.isBookmarked) }
    // parity: chapters.correct-number
    Submenu(T.chapters.wrongNumber, R.drawable.ic_tag) {
        Item(T.chapters.correctNumber) { model.renumberedChapter = chapter }
        if (chapter.number != null) Item(T.chapters.doesntCount) { model.setNumber(chapter, null) }
        chapter.originalNumber?.let { Item(T.chapters.useNumber(it)) { model.setNumber(chapter, it) } }
    }
    if (actions.canMarkRead) Item(T.chapters.markAsRead, R.drawable.ic_check) { model.markRead(listOf(chapter)) }
    if (row.olderUnreadCount > 0u) Item(T.chapters.markOlderAsRead, R.drawable.ic_done_all) { model.markRead(listed.olderUnread(row)) }
    if (actions.canMarkUnread) Item(T.chapters.markAsUnread, R.drawable.ic_undo) { model.markUnread(listOf(chapter)) }
    if (chapter.id in model.downloads) Item(T.chapters.removeDownload, R.drawable.ic_delete, destructive = true) { model.removeDownload(chapter) }
    else if (model.links.isNotEmpty()) Item(T.chapters.downloadIt, R.drawable.ic_download_for_offline) { model.download(listOf(chapter)) }
    Item(T.chapters.select, R.drawable.ic_check_circle) { model.selection = ChapterSelection(listed.content.items, listOf(row.id)) }
}

/** Stands above the first chapter of a volume, with what can be done with all of its chapters. */
// parity: chapters.volumes
@Composable
fun VolumeRow(model: ChapterListModel, volume: VolumeHeading, listed: ChapterListModel.LoadedList) {
    val selection = model.selection
    val isSelected = selection != null && selection.ids.containsAll(volume.chapterIds)
    var isOpen by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().background(palette.fill.faded(0.35f)).pressable(onClick = { if (selection == null) isOpen = true else selection.toggle(volume) }).heightIn(min = 44.dp).padding(horizontal = Sizes.margin),
        Arrangement.spacedBy(if (selection == null) 8.dp else 12.dp), Alignment.CenterVertically,
    ) {
        if (selection != null) SelectionCircle(isSelected)
        Text(volume.title, style = Fonts.subheadline.semibold, maxLines = 1)
        Text(volume.range, Modifier.weight(1f), style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (selection == null) Box {
            Symbol(R.drawable.ic_more_vert, T.common.more, tint = palette.muted)
            MenuList(isOpen, { isOpen = false }) {
                val ids = volume.chapterIds.toSet()
                val actions = remember(listed, volume) { chapterActions(listed.content.items.filter { it.id in ids }) }
                val chapters = volume.chapterIds.mapNotNull { listed.chaptersById[it] }
                if (actions.canMarkRead) Item(T.chapters.markAsRead, R.drawable.ic_check) { model.markRead(chapters) }
                if (actions.canMarkUnread) Item(T.chapters.markAsUnread, R.drawable.ic_undo) { model.markUnread(chapters) }
                if (model.links.isNotEmpty()) Item(T.chapters.downloadIt, R.drawable.ic_download_for_offline) { model.download(chapters) }
                Item(T.chapters.select, R.drawable.ic_check_circle) { model.selection = ChapterSelection(listed.content.items, volume.chapterIds) }
            }
        }
    }
}

/** What else is by the group that made a chapter. */
// parity: chapters.group-page
@Composable
private fun MenuScope.GroupMenu(chapter: Chapter) {
    val perform = LocalActionHandler.current
    val groups = remember(chapter) { chapter.groupsWithPage() }
    fun open(group: ReleaseGroup) = group.page?.let { perform.open(Place.Page(it)) }
    if (groups.size == 1) Item(T.chapters.moreFrom(groups.first().name), R.drawable.ic_group) { open(groups.first()) }
    else if (groups.isNotEmpty()) Submenu(T.chapters.moreFromGroups, R.drawable.ic_group) { groups.forEach { Item(it.name) { open(it) } } }
}

@Composable
private fun SelectionCircle(isSelected: Boolean) {
    if (isSelected) Symbol(R.drawable.ic_check_circle_fill, T.android.selected, tint = palette.mark) else Symbol(R.drawable.ic_circle, T.android.notSelected, tint = palette.muted)
}

// parity: chapters.bookmarks
@Composable
fun ChapterRow(chapter: Chapter, row: ChapterListItem, index: Int, download: DownloadState?, /** Null outside of selecting. */ isSelected: Boolean?, onHold: (() -> Unit)?, onClick: () -> Unit) {
    Column(Modifier.pressable(onHold = onHold, onClick = onClick).striped(index, palette)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = Sizes.margin, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            if (isSelected != null) SelectionCircle(isSelected)
            Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(chapter.name, style = if (row.isRead && isEink) Fonts.subheadline else Fonts.subheadline.semibold, color = if (row.isRead) palette.muted else palette.text, maxLines = 1)
                    row.subtitle?.let { Text(it, style = Fonts.subheadline, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                val details = listOfNotNull(row.progressText, chapter.releasedAt?.let(Dates::age), row.groups).joinToString(" · ")
                if (details.isNotEmpty()) Text(details, style = Fonts.caption, color = palette.muted, maxLines = lines(1), overflow = TextOverflow.Ellipsis)
            }
            // parity: chapters.locked
            if (row.isLocked) Symbol(R.drawable.ic_lock_fill, T.chapters.isLocked, size = 16.dp, tint = palette.muted)
            if (download != null) DownloadMark(download)
            if (row.isBookmarked) Symbol(R.drawable.ic_bookmark_fill, T.chapters.bookmarked, size = 16.dp, tint = palette.link)
            if (row.isNext) {
                Text(T.chapters.next, Modifier.background(palette.primary, CircleShape).padding(horizontal = 8.dp, vertical = 3.dp), style = Fonts.caption2.bold, color = palette.onPrimary)
            } else if (row.isRead) {
                Symbol(R.drawable.ic_check, T.chapters.isRead, size = 16.dp, tint = palette.muted)
            }
        }
        HorizontalLine(Modifier.padding(start = Sizes.margin))
    }
}

/** Everything known about one chapter, and what can be done with it. */
@Composable
fun ChapterSheet(chapter: Chapter, model: ChapterListModel, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val app = app
    val library = app.library
    val isSignedIn = app.tracker.account != null
    val context = LocalContext.current
    val perform = LocalActionHandler.current
    val groups = remember(chapter) { chapter.groupsWithPage() }
    SheetBar(chapter.name, trailing = { BarTextButton(T.common.done, onClick = close) })
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        if (model.links.isEmpty()) group(footer = T.chapters.thenChaptersOpenHere) {
            if (model.isFindingSource) row {
                CircularProgressIndicator(Modifier.size(22.dp), palette.muted, 2.dp)
                Text(T.finding.looking, Modifier.padding(start = 12.dp), color = palette.muted)
            } else row {
                ButtonRow(T.chapters.linkASource, R.drawable.ic_link) {
                    close()
                    perform.open(Place.Own { LinkSourceScreen(model.tracker, model.item.id, model.titles, model.sources::link) })
                }
            }
        }
        val entry = library?.entry(model.item.id)
        val option = chapter.readUpToOption(entry?.tracking)
        if (library != null && option != null && (entry != null || isSignedIn)) {
            val from = (option as? ReadUpToOption.MarkRead)?.goesBackFrom
            group(footer = if (entry == null) T.chapters.thisAlsoAddsTheSeries else from?.let { T.chapters.goesBack(from = it, to = chapter.number.orEmpty()) }) {
                row {
                    when (option) {
                        ReadUpToOption.IsLastRead -> FormRowLayout {
                            Symbol(R.drawable.ic_check, tint = palette.muted)
                            Text(T.chapters.lastChapterYouRead, color = palette.muted)
                        }
                        is ReadUpToOption.MarkRead -> ButtonRow(T.chapters.markAsReadUpTo, R.drawable.ic_check) {
                            library.readUpTo(chapter, entry?.item ?: model.item)
                            close()
                        }
                    }
                }
            }
        }
        if (app.chapterComments.isNotEmpty()) group(T.chapters.comments) {
            app.chapterComments.forEach { site ->
                row {
                    FormRowLayout(onClick = { model.showComments(site, chapter) }) {
                        ProviderIcon(site, 24.dp)
                        Text(site.name, Modifier.weight(1f))
                    }
                }
            }
        }
        if (chapter.uploads.isNotEmpty()) group(T.chapters.releases) {
            chapter.uploads.forEach { upload ->
                row { FormRowLayout(onClick = upload.url?.let { { Browser.open(context, it) } }) { UploadLine(upload) } }
            }
        }
        if (groups.isNotEmpty()) group(T.chapterOptions.groups) {
            groups.forEach { group ->
                row {
                    FormRowLayout(onClick = {
                        close()
                        group.page?.let { perform.open(Place.Page(it)) }
                    }) {
                        Text(group.name, Modifier.weight(1f))
                        Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                    }
                }
            }
        }
    }
}

@Composable
private fun UploadLine(upload: Upload) = Row(verticalAlignment = Alignment.CenterVertically) {
    Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(upload.groups.joinToString { it.name }.ifEmpty { T.chapters.unknownGroup }, Modifier.weight(1f, fill = false), style = Fonts.subheadline)
            if (upload.official) Symbol(R.drawable.ic_verified_fill, T.chapters.official, size = 16.dp, tint = palette.link)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            upload.releasedAt?.let(Dates::age)?.let { Text(it, style = Fonts.caption, color = palette.muted) }
            StatLine(upload.stats)
        }
    }
    if (upload.url != null) Symbol(R.drawable.ic_arrow_outward, size = 18.dp, tint = palette.muted)
}
