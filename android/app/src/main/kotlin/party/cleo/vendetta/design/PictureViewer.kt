package party.cleo.vendetta.design

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.SeriesCover
import party.cleo.vendetta.series.LargeCover

/** What someone posted, large. */
// parity: page.comment-pictures
@Composable
fun PictureViewer(images: List<String>, first: Int, close: () -> Unit) = Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    val pager = rememberPagerState(first) { images.size }
    Themed(Palette(isDark = true)) {
        Surface(color = Color.Black) {
            Column(Modifier.fillMaxSize().systemBarsPadding()) {
                SheetBar(if (images.size > 1) T.counts.of(number = pager.currentPage + 1, total = images.size) else "", leading = { IconAction(T.common.close, R.drawable.ic_close, onClick = close) })
                HorizontalPager(pager, Modifier.weight(1f), beyondViewportPageCount = 1) { index -> LargeCover(SeriesCover(images[index], null, T.comments.picture), isShown = index == pager.settledPage) }
            }
        }
    }
}
