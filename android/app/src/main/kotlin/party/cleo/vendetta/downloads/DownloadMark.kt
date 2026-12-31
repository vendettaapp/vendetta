package party.cleo.vendetta.downloads

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.AutoDownload
import party.cleo.vendetta.core.DownloadState
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.series.ChapterListModel

/** Several chapters of a series at once, and what should always be here. */
// parity: series.download, series.keep-ready
@Composable
fun MenuScope.DownloadMenu(model: ChapterListModel, autoDownload: AutoDownload, setAutoDownload: (AutoDownload) -> Unit) {
    val app = app
    Submenu(T.chapters.downloadIt, R.drawable.ic_download_for_offline) {
        remember(app.historyRevision, app.downloads.revision) { model.batches() }.forEach { batch -> Item(batch.label) { model.download(model.chapters.orEmpty().filter { it.id in batch.chapters }) } }
        Gap()
        Title(T.chapters.alwaysKeepReady)
        Choices(AutoDownload.entries.map { it to Texts.observed(it.label()) }, autoDownload, setAutoDownload)
    }
}

/** What a download is doing, next to its chapter. */
// parity: chapters.download-ring
@Composable
fun DownloadMark(state: DownloadState) {
    val size = 18.dp
    when (state) {
        is DownloadState.Completed -> Symbol(R.drawable.ic_download_for_offline_fill, T.downloads.downloaded, size = size, tint = palette.muted)
        is DownloadState.Queued -> DownloadRing(0f, T.downloads.waitingToDownload, size)
        is DownloadState.Downloading -> DownloadRing(if (state.pageCount == 0u) 0f else state.downloadedPageCount.toFloat() / state.pageCount.toFloat(), if (state.pageCount == 0u) T.downloads.downloading else T.downloads.downloadingPages(state.pageCount.toInt(), done = state.downloadedPageCount), size)
        is DownloadState.Failed -> Symbol(R.drawable.ic_error, T.downloads.couldntBeDownloaded, size = size, tint = palette.destructive)
    }
}

/** Fills up around an arrow. */
@Composable
private fun DownloadRing(part: Float, name: String, size: Dp) {
    val shown by animateFloatAsState(part)
    val track = palette.muted.faded(0.3f)
    val front = palette.link
    Box(Modifier.size(size), Alignment.Center) {
        // As large as the circles in the symbols beside it.
        Canvas(Modifier.size(size * 0.76f)) {
            val line = Stroke(2.dp.toPx(), cap = StrokeCap.Round)
            drawCircle(track, style = line)
            if (shown > 0) drawArc(front, -90f, 360 * shown, false, style = line)
        }
        Symbol(R.drawable.ic_arrow_downward, name, size = size * 0.5f, tint = palette.muted)
    }
}
