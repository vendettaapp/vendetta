package party.cleo.vendetta.downloads

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.rememberScrollToTopListState
import party.cleo.vendetta.app.take
import party.cleo.vendetta.app.title
import party.cleo.vendetta.components.SeriesLine
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.core.Download
import party.cleo.vendetta.core.DownloadOverview
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.core.DownloadedSeries
import party.cleo.vendetta.core.RemovableDownloads
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.ListHeading
import party.cleo.vendetta.design.LongPressMenu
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
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.FormKind
import party.cleo.vendetta.settings.FormScreen
import party.cleo.vendetta.settings.TrackerButton

/** What went wrong, or what is in the way. */
val DownloadState.problem get() = when (this) {
    is DownloadState.Queued -> reason
    is DownloadState.Failed -> reason
    is DownloadState.Completed, is DownloadState.Downloading -> null
}
private val Download.key get() = "$tracker ${item.id} $chapter"

@Composable
fun DownloadsScreen(row: String?) {
    val downloads = app.downloads
    val list = downloadList(isOnPage = false)
    // The setting may allow what was waiting.
    LaunchedEffect(AppSettings.options) { downloads.run("a setting changed") }
    FormScreen(T.downloads.downloads, FormKind.Page(SettingsPage.DOWNLOADS), row, list)
}

/** The same without the settings. */
@Composable
fun DownloadsTab(tracker: Tracker) {
    val list = downloadList(isOnPage = true)
    Screen(T.downloads.downloads, isRoot = true, leading = { TrackerButton(tracker) }) { padding ->
        LazyColumn(Modifier.fillMaxSize(), rememberScrollToTopListState(app.downloads.revision), contentPadding = padding + PaddingValues(bottom = 24.dp), content = list)
    }
}

/** What failed, what is waiting, and what is here. */
@Composable
private fun downloadList(/** Between a tracker's pages, and not in the settings. */ isOnPage: Boolean): LazyListScope.() -> Unit {
    val app = app
    val downloads = app.downloads
    // In the settings it's about space, on a page about what to read.
    val overview = remember(downloads.revision) { app.core.logErrors { downloadOverview(isAboutSpace = !isOnPage) } ?: DownloadOverview(emptyList(), emptyList(), emptyList(), 0u, false) }
    val (failed, waiting, done) = overview
    var asks by remember { mutableStateOf(false) }
    var cancels by remember { mutableStateOf(false) }
    var asksForRead by remember { mutableStateOf(false) }
    var asksForNotInLibrary by remember { mutableStateOf(false) }
    val read by produceState<RemovableDownloads?>(null, downloads.revision, app.historyRevision, AppSettings.revision) { value = downloads.finishedDownloads() }
    val notInLibrary by produceState<RemovableDownloads?>(null, downloads.revision, app.library?.revision) { value = downloads.downloadsNotInLibrary() }
    val isPaused = remember(downloads.revision) { downloads.isPaused }
    if (cancels) ConfirmDialog(T.downloads.cancelAllDownloads, T.downloads.whatIsAlreadyHereStays, T.downloads.cancelDownloads, onClosed = { cancels = false }, onConfirm = downloads::cancelAll)
    if (asks) ConfirmDialog(T.downloads.deleteAllDownloads2, button = T.downloads.deleteAll, onClosed = { asks = false }) { downloads.remove() }
    read?.takeIf { asksForRead }?.let {
        ConfirmDialog(T.downloads.deleteReadQuestion(it.chapterCount.toInt()), T.downloads.thisFrees(Texts.size(it.size.toLong())), T.common.delete, onClosed = { asksForRead = false }, onConfirm = downloads::removeFinished)
    }
    notInLibrary?.takeIf { asksForNotInLibrary }?.let {
        ConfirmDialog(
            T.downloads.deleteNotInLibraryQuestion(it.chapterCount.toInt()), T.downloads.thisFrees(Texts.size(it.size.toLong())), T.common.delete,
            onClosed = { asksForNotInLibrary = false }, onConfirm = downloads::removeNotInLibrary,
        )
    }
    // A source that doesn't answer is named in the rows it holds up already.
    val pause = downloads.pauseReason.takeIf { reason -> !isPaused && waiting.none { it.state.problem?.summary == reason } }
    val title = if (isPaused) T.downloads.paused else T.downloads.waiting
    if (isOnPage) return {
        if (failed.isEmpty() && waiting.isEmpty() && done.isEmpty()) item("empty") { EmptyView(T.downloads.noDownloads, R.drawable.ic_download, T.downloads.holdAChapterInA, Modifier.padding(top = 60.dp)) }
        if (failed.isNotEmpty()) {
            item("failed") { ListHeading(T.downloads.failed, failed.size, Modifier.padding(top = 12.dp, bottom = 10.dp)) }
            item("failedButtons") {
                Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 6.dp).height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                    val space = Modifier.weight(1f).fillMaxHeight()
                    Pill(T.common.tryAgain, space, R.drawable.ic_refresh, height = 44.dp, onClick = downloads::retry)
                    if (waiting.isEmpty()) Pill(T.downloads.cancelAll, space, R.drawable.ic_close, height = 44.dp) { cancels = true }
                }
            }
            itemsIndexed(failed, { _, it -> it.key }) { index, it -> PageRow(index) { QueuedRow(it) } }
        }
        if (waiting.isNotEmpty()) {
            item("waiting") { ListHeading(title, waiting.size, Modifier.padding(top = if (failed.isEmpty()) 12.dp else 28.dp, bottom = 10.dp)) }
            item("buttons") {
                Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 6.dp).height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                    val space = Modifier.weight(1f).fillMaxHeight()
                    Pill(if (isPaused) T.downloads.resume else T.downloads.pause, space, if (isPaused) R.drawable.ic_play_arrow_fill else R.drawable.ic_pause_fill, height = 44.dp) { downloads.setPaused(!isPaused) }
                    if (overview.canRetryWaiting) Pill(T.common.tryAgain, space, R.drawable.ic_refresh, height = 44.dp, onClick = downloads::retry)
                    Pill(T.downloads.cancelAll, space, R.drawable.ic_close, height = 44.dp) { cancels = true }
                }
            }
            pause?.let { item("pause") { Text(it, Modifier.padding(horizontal = Sizes.margin, vertical = 4.dp), style = Fonts.footnote, color = palette.muted) } }
            if (!isPaused && downloads.needsMobileDataPermission) item("mobile") {
                Pill(T.downloads.useMobileDataOnce, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 6.dp), R.drawable.ic_cell_tower, height = 44.dp, onClick = downloads::useMobileData)
            }
            itemsIndexed(waiting, { _, it -> it.key }) { index, it -> PageRow(index) { QueuedRow(it) } }
        }
        if (done.isNotEmpty()) {
            item("here") { ListHeading(T.downloads.onThisDevice, done.size, Modifier.padding(top = if (failed.isEmpty() && waiting.isEmpty()) 12.dp else 28.dp, bottom = 2.dp)) }
            itemsIndexed(done) { index, series -> PageRow(index, Sizes.text()) { CompletedRow(series, isOnPage = true) } }
            if (read != null) item("deleteRead") { Pill(T.downloads.deleteReadChapters, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = 20.dp), R.drawable.ic_delete, height = 44.dp) { asksForRead = true } }
            if (notInLibrary != null) item("deleteNotInLibrary") {
                Pill(T.downloads.deleteNotInLibrary, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = if (read == null) 20.dp else 10.dp), R.drawable.ic_delete, height = 44.dp) { asksForNotInLibrary = true }
            }
            item("delete") { Pill(T.downloads.deleteAllDownloads, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).padding(top = if (read == null && notInLibrary == null) 20.dp else 10.dp, bottom = 20.dp), R.drawable.ic_delete, height = 44.dp) { asks = true } }
        }
    }
    return {
        if (failed.isNotEmpty()) group(T.downloads.failed) {
            row { ButtonRow(T.common.tryAgain, onClick = downloads::retry) }
            if (waiting.isEmpty()) row { ButtonRow(T.downloads.cancelAll, destructive = true) { cancels = true } }
            failed.forEach { row { QueuedRow(it) } }
        }
        if (waiting.isNotEmpty()) group(title, pause) {
            row { ButtonRow(if (isPaused) T.downloads.resume else T.downloads.pause) { downloads.setPaused(!isPaused) } }
            if (!isPaused && downloads.needsMobileDataPermission) row { ButtonRow(T.downloads.useMobileDataOnce, onClick = downloads::useMobileData) }
            if (overview.canRetryWaiting) row { ButtonRow(T.common.tryAgain, onClick = downloads::retry) }
            row { ButtonRow(T.downloads.cancelAll, destructive = true) { cancels = true } }
            waiting.forEach { row { QueuedRow(it) } }
        }
        if (done.isNotEmpty()) {
            group(T.downloads.onThisDevice, T.downloads.space(free = Texts.size(VendettaApp.context.filesDir.usableSpace), used = Texts.size(overview.size.toLong()))) { done.forEach { row { CompletedRow(it, isOnPage = false) } } }
            group {
                if (read != null) row { ButtonRow(T.downloads.deleteReadChapters, destructive = true) { asksForRead = true } }
                if (notInLibrary != null) row { ButtonRow(T.downloads.deleteNotInLibrary, destructive = true) { asksForNotInLibrary = true } }
                row { ButtonRow(T.downloads.deleteAllDownloads, destructive = true) { asks = true } }
            }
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
private fun QueuedRow(download: Download) {
    val app = app
    val downloads = app.downloads
    val perform = LocalActionHandler.current
    Menu({
        // parity: downloads.queue-ways
        download.state.problem?.suggestedAction?.let { step -> Item(step.label, R.drawable.ic_arrow_outward) { step.target.take(app, perform) } }
        if (download.canPrioritize) Item(T.downloads.downloadNext, R.drawable.ic_vertical_align_top) { downloads.prioritize(download) }
        Item(T.downloads.openSeries, R.drawable.ic_book) { app.show(download.item.id, download.tracker) }
        Item(T.common.remove, R.drawable.ic_delete, destructive = true) { downloads.remove(download.tracker, download.item.id, listOf(download.chapter)) }
    }) { open ->
        FormRowLayout(onHold = open, onClick = open) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
                Text(download.item.title, style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row {
                    Text(download.name, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted)
                    download.progressText?.let { Text(it, style = Fonts.footnote.digits, color = palette.muted) }
                }
                download.state.problem?.let { Text(it.summary, style = Fonts.footnote, color = if (download.state is DownloadState.Queued) palette.muted else palette.destructive) }
            }
            DownloadMark(download.state)
        }
    }
}

/** What is here of one series. */
@Composable
private fun CompletedRow(series: DownloadedSeries, isOnPage: Boolean) {
    val app = app
    val (tracker, item, chapters) = series
    val size = "${T.counts.chapters(chapters.size)} · ${Texts.size(series.size.toLong())}"
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { if (it != null) app.downloads.save(series, it) }
    LongPressMenu(menu = {
        // Others know it by another id.
        if (isOnPage && tracker == app.tracker.id) {
            SeriesMenu(item)
            Gap()
        }
        Item(T.downloads.saveAsCbz, R.drawable.ic_folder) { pick.launch(null) }
        Item(T.downloads.removeDownloads, R.drawable.ic_download, destructive = true) { app.downloads.remove(tracker, item.id, chapters) }
    }) { open ->
        FormRowLayout(onHold = open, onClick = { app.show(item.id, tracker) }) { SeriesLine(item.cover, item.title, app.downloads.saveProgress[tracker to item.id] ?: size, Modifier.weight(1f), item.mature) }
    }
}
