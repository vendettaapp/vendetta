package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.short
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.InputAction
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.core.secondsUntilLoadText
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.orBlack
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.sources.SiteCheck

/** Shows a page or half of one, or its loading progress or error. [width] is its width on the screen with zoom, in pixels, or 0 while it isn't visible.
 * [visibleMiddleOffset] is the distance from the middle of the page to the middle of its visible part, and [neighbor] is the page next to it on the screen. */
@Composable
fun PageView(page: ReaderPage, model: ReaderModel, modifier: Modifier = Modifier, region: PageRegion = PageRegion.WHOLE, visibleMiddleOffset: () -> Int = { 0 }, neighbor: ReaderPage? = null, width: () -> Float) {
    val options = model.renderOptions(region, neighbor)
    var decodedPage by remember(page, options, page.reloadToken) { mutableStateOf(model.loader.cachedPage(page, options)) }
    LaunchedEffect(page, options, page.reloadToken, page.erasedCopyName) {
        // After an edit the old image stays until the new one is ready.
        val cachedPage = model.loader.cachedPage(page, options)
        if (cachedPage != null) decodedPage = cachedPage
        var isLoaded = cachedPage != null
        while (!isLoaded) {
            try {
                decodedPage = model.loader.decodedPage(page, options)
                isLoaded = true
            } catch (_: CancellationException) {
                currentCoroutineContext().ensureActive()
                // Canceled in favor of a more important page.
                delay(300)
            }
        }
        // Also for a cached page, as it may have been cropped differently the last time.
        decodedPage?.let { model.loader.updateMetadata(page, it) }
        page.isLoaded = true
        model.updatePaperColor(page)
    }
    // parity: reader.other-source
    var isSlow by remember(page, page.reloadToken) { mutableStateOf(false) }
    var isWaiting by remember(page, page.reloadToken) { mutableStateOf(false) }
    if (decodedPage == null) LaunchedEffect(page, page.reloadToken) {
        val textDelay = (secondsUntilLoadText() * 1000).toLong()
        delay(textDelay)
        isWaiting = true
        delay(20_000 - textDelay)
        isSlow = true
    }
    // parity: reader.zoom
    val currentWidth by rememberUpdatedState(width)
    var fullPage by remember(decodedPage) { mutableStateOf<DecodedPage?>(null) }
    decodedPage?.takeIf { it.isReduced }?.let { reducedPage ->
        LaunchedEffect(reducedPage) {
            snapshotFlow { currentWidth() > reducedPage.size.width * 1.1f }.collectLatest { needsFullSize ->
                fullPage = null
                if (!needsFullSize) return@collectLatest
                // Waits until the zoom has likely ended.
                delay(300)
                fullPage = model.loader.fullResolutionPage(page, options, reducedPage)
            }
        }
    }
    // parity: reader.waiting
    val stage = if (isWaiting && decodedPage == null && page.error == null) page.stage.label() else null
    Box(modifier.semantics {
        role = Role.Image
        contentDescription = T.reader.page(page.index + 1)
        if (stage != null) stateDescription = stage
        // TalkBack would touch the middle of the page otherwise, which can be a zone that turns pages.
        onClick(T.inputAction.controls) {
            model.perform(InputAction.TOGGLE_CONTROLS)
            true
        }
    }, Alignment.Center) {
        val visiblePage = fullPage ?: decodedPage
        val error = page.error
        when {
            visiblePage?.animation != null -> AnimatedImage(visiblePage.animation)
            visiblePage != null -> SlicedImage(visiblePage, width) { model.isMagnifying }
            else -> Column(Modifier.offset { IntOffset(0, visibleMiddleOffset()) }, horizontalAlignment = Alignment.CenterHorizontally) {
                when {
                    error != null -> RetryButton(page, error) {
                        model.readerScope.launch {
                            SiteCheck.open(error.check)
                            // parity: downloads.missing-pages
                            if (!page.isFromSource) model.reopen() else model.loader.retryAll()
                        }
                    }
                    // parity: reader.loading-ring
                    else -> {
                        Text("${page.index + 1}", Modifier.padding(bottom = 10.dp), style = Fonts.largeTitle, color = Color.Gray.orBlack())
                        // Before the first bytes arrive, only a spinner is shown.
                        if (page.progress > 0) CircularProgressIndicator({ page.progress }, Modifier.size(34.dp), Color.Gray.orBlack(), 3.dp, Color.Gray.copy(alpha = 0.3f), gapSize = 0.dp)
                        else CircularProgressIndicator(Modifier.size(34.dp), Color.Gray.orBlack(), 3.dp)
                        if (stage != null) Text(stage, Modifier.padding(horizontal = 24.dp).padding(top = 14.dp).clearAndSetSemantics {}, style = Fonts.footnote, color = Color.Gray.orBlack(), textAlign = TextAlign.Center)
                    }
                }
                val otherSources = if (error?.let { describeError(it).isSourceProblem } ?: isSlow) model.otherSources(page) else emptyList()
                if (otherSources.isNotEmpty()) Menu({ otherSources.forEach { link -> Item(link.sourceName) { model.switchSource(link) } } }, Modifier.padding(top = 16.dp)) { open ->
                    Pill(T.reader.tryAnotherSource, height = 32.dp, onClick = open)
                }
            }
        }
    }
}

@Composable
private fun RetryButton(page: ReaderPage, error: CoreException, retry: () -> Unit) = Row(
    Modifier.padding(horizontal = 24.dp).clip(RoundedCornerShape(16.dp)).background(palette.fill).edged(RoundedCornerShape(16.dp)).clickable(onClick = retry).padding(16.dp, 12.dp),
    Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
) {
    Symbol(R.drawable.ic_refresh, tint = palette.text)
    Column(Modifier.weight(1f, fill = false), Arrangement.spacedBy(2.dp)) {
        Text(if (error.check == null) T.reader.loadPageAgain(page.index + 1) else T.common.openCheck, style = Fonts.subheadline.semibold, color = palette.text)
        Text(error.short, style = Fonts.caption, color = palette.muted)
    }
}
