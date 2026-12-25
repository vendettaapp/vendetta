package party.cleo.vendetta.downloads

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.app.rememberTopList
import party.cleo.vendetta.app.title
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.core.Download
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.ListHeading
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.RowLine
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.striped
import party.cleo.vendetta.reader.chapter
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.FormKind
import party.cleo.vendetta.settings.FormScreen
import party.cleo.vendetta.settings.TrackerButton

val Download.progress get() = T.counts.of(number = done, total = pages).takeIf { state is DownloadState.Loading && pages > 0u }

@Composable
fun DownloadsScreen(row: String?) {
    val downloads = app.downloads
    val list = downloadList(isOnPage = false)
    // The setting may allow what was waiting.
    LaunchedEffect(AppSettings.options.downloadsOnMobile) { downloads.run() }
    FormScreen(T.downloads.downloads, FormKind.Page(SettingsPage.DOWNLOADS), row, list)
}

/** The same without the settings. */
@Composable
fun DownloadsTab(tracker: Tracker) {
    val list = downloadList(isOnPage = true)
    Screen(T.downloads.downloads, isRoot = true, leading = { TrackerButton(tracker) }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), rememberTopList(), contentPadding = padding + PaddingValues(bottom = 24.dp), content = list)
    }
}

/** What is waiting, and what is here. */
@Composable
private fun downloadList(/** Between a tracker's pages, and not in the settings. */ isOnPage: Boolean): LazyListScope.() -> Unit {
    val app = app
    val downloads = app.downloads
    val all = remember(downloads.changes) { app.core.quietly { downloads() }.orEmpty() }
    val (done, open) = all.partition { it.state is DownloadState.Done }
    var asks by remember { mutableStateOf(false) }
    var cancels by remember { mutableStateOf(false) }
    val isPaused = remember(downloads.changes) { downloads.isPaused }
    if (cancels) Confirm(T.downloads.cancelAllDownloads, T.downloads.whatIsAlreadyHereStays, T.downloads.cancelDownloads, onClosed = { cancels = false }, onConfirm = downloads::cancelAll)
    if (asks) Confirm(T.downloads.deleteAllDownloads2, button = T.downloads.deleteAll, onClosed = { asks = false }) { downloads.remove() }
    val title = if (isPaused) T.downloads.paused else T.downloads.waiting
    val first = open.firstOrNull { it.state is DownloadState.Waiting }
    val canRetry = open.any { it.state is DownloadState.Failed }
    val series = done.groupBy { it.tracker to it.item.id }.values.sortedBy { it.first().item.title.lowercase() }
    if (isOnPage) return {
        if (all.isEmpty()) item("empty") { EmptyView(T.downloads.noDownloads, R.drawable.ic_download, T.downloads.holdAChapterInA, Modifier.padding(top = 60.dp)) }
        if (open.isNotEmpty()) {
            item("waiting") { ListHeading(title, open.size, Modifier.padding(top = 12.dp, bottom = 10.dp)) }
            item("buttons") {
                Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 6.dp).height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                    val space = Modifier.weight(1f).fillMaxHeight()
                    Pill(if (isPaused) T.downloads.resume else T.downloads.pause, space, if (isPaused) R.drawable.ic_play_arrow_fill else R.drawable.ic_pause_fill, height = 44.dp) { downloads.setPaused(!isPaused) }
                    if (canRetry) Pill(T.common.tryAgain, space, R.drawable.ic_refresh, height = 44.dp, onClick = downloads::retry)
                    Pill(T.downloads.cancelAll, space, R.drawable.ic_close, height = 44.dp) { cancels = true }
                }
            }
            downloads.pause?.takeIf { !isPaused }?.let { item("pause") { Text(it, Modifier.padding(horizontal = Sizes.margin, vertical = 4.dp), style = Fonts.footnote, color = palette.muted) } }
            itemsIndexed(open, { _, it -> "${it.tracker} ${it.item.id} ${it.chapter}" }) { index, it -> PageRow(index) { WaitingRow(it, canBeNext = it.state is DownloadState.Waiting && it != first) } }
        }
        if (done.isNotEmpty()) {
            item("here") { ListHeading(T.downloads.onThisDevice, series.size, Modifier.padding(top = if (open.isEmpty()) 12.dp else 28.dp, bottom = 2.dp)) }
            itemsIndexed(series) { index, chapters -> PageRow(index, Sizes.text()) { KeptRow(chapters, isOnPage = true) } }
            item("delete") { Pill(T.downloads.deleteAllDownloads, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 20.dp), R.drawable.ic_delete, height = 44.dp) { asks = true } }
        }
    }
    return {
        if (open.isNotEmpty()) group(title, downloads.pause.takeIf { !isPaused }) {
            row { ButtonRow(if (isPaused) T.downloads.resume else T.downloads.pause) { downloads.setPaused(!isPaused) } }
            if (canRetry) row { ButtonRow(T.common.tryAgain, onClick = downloads::retry) }
            row { ButtonRow(T.downloads.cancelAll, destructive = true) { cancels = true } }
            open.forEach { row { WaitingRow(it, canBeNext = it.state is DownloadState.Waiting && it != first) } }
        }
        if (done.isNotEmpty()) {
            group(T.downloads.onThisDevice) { series.forEach { row { KeptRow(it, isOnPage = false) } } }
            group { row { ButtonRow(T.downloads.deleteAllDownloads, destructive = true) { asks = true } } }
        }
    }
}

/** Like the rows of a tracker's pages. */
@Composable
private fun PageRow(index: Int, line: Dp = Sizes.margin, content: @Composable () -> Unit) = Column(Modifier.striped(index, palette)) {
    content()
    RowLine(line)
}

@Composable
private fun WaitingRow(download: Download, canBeNext: Boolean) {
    val app = app
    val downloads = app.downloads
    Menu({
        if (canBeNext) Item(T.downloads.downloadNext, R.drawable.ic_vertical_align_top) { downloads.first(download) }
        Item(T.downloads.openSeries, R.drawable.ic_book) { app.show(download.item.id, download.tracker) }
        Item(T.common.remove, R.drawable.ic_delete, destructive = true) { downloads.remove(download.tracker, download.item.id, listOf(download.chapter)) }
    }) { open ->
        FormLine(onHold = open, onClick = open) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                Text(download.item.title, style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row {
                    Text(download.name, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted)
                    download.progress?.let { Text(it, style = Fonts.footnote.digits, color = palette.muted) }
                }
                (download.state as? DownloadState.Failed)?.let { Text(it.reason, style = Fonts.footnote, color = palette.destructive) }
            }
            DownloadMark(download.state)
        }
    }
}

/** What is here of one series. */
@Composable
private fun KeptRow(chapters: List<Download>, isOnPage: Boolean) {
    val app = app
    val (tracker, item) = chapters.first().let { it.tracker to it.item }
    val size = Texts.size(chapters.sumOf { it.size.toLong() })
    HoldMenu(menu = {
        // Others know it by another id.
        if (isOnPage && tracker == app.tracker.id) {
            SeriesMenu(item)
            Gap()
        }
        Item(T.downloads.removeDownloads, R.drawable.ic_download, destructive = true) { app.downloads.remove(tracker, item.id, chapters.map { it.chapter }) }
    }) { open ->
        FormLine(onHold = open, onClick = { app.show(item.id, tracker) }) { SeriesLine(item.cover, item.title, "${T.counts.chapters(chapters.size)} · $size", Modifier.weight(1f), item.mature) }
    }
}
