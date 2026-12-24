package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.host
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LeafPart
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.sources.SiteCheck

/** One page, or half of one: its picture, or how loading it is going. */
@Composable
fun PageView(page: ReaderPage, model: ReaderModel, modifier: Modifier = Modifier, part: LeafPart = LeafPart.WHOLE) {
    val treatment = model.treatment(part)
    var attempt by remember { mutableIntStateOf(0) }
    var picture by remember(page, treatment, page.visit) { mutableStateOf(model.store.ready(page, treatment)) }
    var error by remember(page, treatment, page.visit, attempt) { mutableStateOf<CoreException?>(null) }
    LaunchedEffect(page, treatment, page.visit, attempt) {
        while (picture == null) {
            try {
                error = failure { picture = model.store.picture(page, treatment) }
                if (error != null) return@LaunchedEffect
            } catch (_: CancellationException) {
                currentCoroutineContext().ensureActive()
                // Dropped for a page that seemed more important.
                delay(300)
            }
        }
        // Also one that was there already, which may have been cropped differently the last time.
        picture?.let { model.store.shows(page, it) }
        page.isLoaded = true
        model.findPaper(page)
    }
    if (error != null) LaunchedEffect(page) { model.retries.collect { attempt += 1 } }
    Box(modifier.semantics {
        role = Role.Image
        contentDescription = T.reader.page(page.index + 1)
    }, Alignment.Center) {
        val shown = picture
        val problem = error
        when {
            shown?.animation != null -> MovingPicture(shown.animation)
            shown != null -> SlicedPicture(shown)
            problem != null -> LoadAgain(page, problem) {
                SiteCheck.allow(problem.check?.host())
                model.loadFailedPages()
            }
            // parity: reader.loading-ring
            // Until something came, there is only the wait.
            page.progress > 0 -> CircularProgressIndicator({ page.progress }, Modifier.size(34.dp), Color.Gray, 3.dp, Color.Gray.copy(alpha = 0.3f), gapSize = 0.dp)
            else -> CircularProgressIndicator(Modifier.size(28.dp), Color.Gray, 3.dp)
        }
    }
}

@Composable
private fun LoadAgain(page: ReaderPage, error: CoreException, retry: () -> Unit) = Row(
    Modifier.padding(24.dp).clip(RoundedCornerShape(16.dp)).background(palette.fill).clickable(onClick = retry).padding(16.dp, 12.dp),
    Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
) {
    Symbol(R.drawable.ic_refresh, tint = palette.text)
    Column(Modifier.weight(1f, fill = false), Arrangement.spacedBy(2.dp)) {
        Text(if (error.check == null) T.reader.loadPageAgain(page.index + 1) else T.common.openCheck, style = Fonts.subheadline.semibold, color = palette.text)
        Text(error.detail, style = Fonts.caption, color = palette.muted)
    }
}
