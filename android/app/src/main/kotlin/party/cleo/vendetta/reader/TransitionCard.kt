package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.short
import party.cleo.vendetta.comments.CommentPills
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterTransition
import party.cleo.vendetta.core.LibraryPrompt
import party.cleo.vendetta.core.ReaderBackground
import party.cleo.vendetta.core.NextSeries
import party.cleo.vendetta.core.ReaderTransition
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.core.chapterStartText
import party.cleo.vendetta.core.chapterCommentsPage
import party.cleo.vendetta.core.hasGroupChanged
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.isLight
import party.cleo.vendetta.design.orBlack
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.library.StatusChoices
import party.cleo.vendetta.library.score
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.sources.SiteCheck

/** The direction of the language. Around the pages, it is always from left to right. */
val LocalDirectionOfTexts = staticCompositionLocalOf { LayoutDirection.Ltr }

/** The card before the first page, between two chapters and after the last page. */
@Composable
fun TransitionCard(transition: ReaderTransition, model: ReaderModel, modifier: Modifier = Modifier) {
    // A chapter that isn't open yet comes from the tracker's list.
    val from = model.chapter(transition.before)
    val to = model.chapter(transition.after)
    val before = from?.chapter ?: to?.let { model.previous(it.chapter) }
    val after = to?.chapter ?: from?.let { model.next(it.chapter) }
    val color = when (model.options.background) {
        ReaderBackground.WHITE -> Color.Black
        ReaderBackground.SYSTEM -> palette.text
        ReaderBackground.BLACK, ReaderBackground.GRAY -> Color.White
        ReaderBackground.PAGE -> if (model.displayedPaperColor?.isLight == true) Color.Black else Color.White
    }
    CompositionLocalProvider(LocalContentColor provides color, LocalLayoutDirection provides LocalDirectionOfTexts.current) {
        when (transition.shows) {
            // The color filters are meant for pages, so this reverts their inversion.
            ChapterTransition.LINE -> TransitionLine(from, to, modifier.inverted(model.options.invertsAll()))
            ChapterTransition.CARD -> CardFrame(modifier.inverted(model.options.invertsAll())) {
                if (before != null) TransitionChapter(if (from?.isReady == true) T.reader.finished else T.reader.previous, before, from, model)
                // parity: reader.comments
                if (from?.isReady == true) CommentPills { model.openComments = chapterCommentsPage(it.id, model.item.id, from.chapter) }
                val missing = if (before != null && after != null) model.missingChapterCount(before, after) else 0
                if (missing > 0) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Symbol(R.drawable.ic_warning_fill, size = 18.dp, tint = Warning)
                    Text(T.reader.missingHere(missing), style = Fonts.footnote.semibold, color = Warning)
                }
                // parity: reader.other-group
                if (hasGroupChanged(from?.sourceChapter?.group, to?.sourceChapter?.group)) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Symbol(R.drawable.ic_group, size = 18.dp)
                    Text(T.reader.anotherGroup, style = Fonts.footnote.semibold)
                }
                if (after != null) TransitionChapter(T.reader.next, after, to, model) else {
                    Text(T.reader.thatWasTheNewestChapter, Modifier.faded(0.7f))
                    // parity: reader.next-expected
                    val expectedRelease by produceState<String?>(null, model.chapters) { value = model.app.runInBackground { expectedReleaseText(model.tracker, model.item.id, model.chapters) } }
                    expectedRelease?.let { Text(it, Modifier.faded(0.7f), style = Fonts.subheadline) }
                    model.completionChapter?.takeIf { model.libraryEntry?.tracking?.status != TrackingStatus.COMPLETED }?.let { last ->
                        Pill(T.follow.complete, icon = TrackingStatus.COMPLETED.symbol, prominent = true) { model.answerPrompt(LibraryPrompt.COMPLETE, last) }
                    }
                    if (from != null) {
                        ScoreButtons(model, from.chapter)
                        // parity: reader.next-series
                        val nextSeries by produceState<NextSeries?>(null) { failure { value = model.app.runInBackground { suggestNextSeries(model.tracker, model.item.id) } } }
                        nextSeries?.let { series -> Pill(series.label, icon = R.drawable.ic_menu_book, height = 44.dp) { model.app.read(series.item) } }
                    }
                    Pill(T.reader.backToSeries, onClick = model::showSeries)
                }
            }
        }
    }
}

/** The end of a series has more buttons than fit on a phone that is held sideways. The card scrolls then. */
@Composable
private fun CardFrame(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) = Box(modifier, Alignment.Center) {
    val scroll = rememberScrollState()
    // A card that fits leaves the swipes to the reader.
    Column(Modifier.verticalScroll(scroll, enabled = scroll.maxValue in 1..<Int.MAX_VALUE).padding(24.dp), Arrangement.spacedBy(20.dp), Alignment.CenterHorizontally, content)
}

// parity: reader.thin-breaks
@Composable
private fun TransitionLine(from: ReaderChapter?, to: ReaderChapter?, modifier: Modifier) = Row(
    modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    HorizontalDivider(Modifier.weight(1f), 1.dp, LocalContentColor.current.faded(if (isEink) 1f else 0.3f))
    if (to != null) Text(chapterStartText(to.chapter.name, from?.sourceChapter?.group, to.sourceChapter?.group), style = Fonts.footnote.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    HorizontalDivider(Modifier.weight(1f), 1.dp, LocalContentColor.current.faded(if (isEink) 1f else 0.3f))
}

private val Warning get() = Color(0xffff9500).orBlack()

/** Buttons for the score and the status at the end of a series. [last] is the chapter that was just read. */
@Composable
private fun ScoreButtons(model: ReaderModel, last: Chapter) {
    if (model.canBeAdded) Pill(T.lists.addToLibrary, icon = R.drawable.ic_add) { model.addToLibrary(last) }
    val entry = model.libraryEntry ?: return
    val tracking = entry.tracking
    val options = model.tracking ?: return
    Row(horizontalArrangement = Arrangement.spacedBy(Sizes.gap), verticalAlignment = Alignment.CenterVertically) {
        options.score?.let { scale ->
            Menu({
                Choices(listOf<Pair<Double?, String>>(null to T.reader.noScore) + scale.choices(tracking.score).map { it to score(it) }, tracking.score) { model.updateTracking(tracking.copy(score = it)) }
            }) { open -> Pill(tracking.score?.let(::score) ?: T.reader.score, icon = if (tracking.score == null) R.drawable.ic_star else R.drawable.ic_star_fill, onClick = open) }
        }
        Menu({ StatusChoices(options, tracking.status) { model.updateTracking(tracking.withStatus(it, entry.item)) } }) { open ->
            Pill(Texts.observed(tracking.status.label()), icon = tracking.status.symbol, onClick = open)
        }
    }
}

@Composable
private fun TransitionChapter(label: String, chapter: Chapter, readerChapter: ReaderChapter?, model: ReaderModel) = Column(
    verticalArrangement = Arrangement.spacedBy(4.dp), horizontalAlignment = Alignment.CenterHorizontally,
) {
    @Composable
    fun SecondaryText(text: String) = Text(text, Modifier.faded(0.7f), style = Fonts.footnote, textAlign = TextAlign.Center, maxLines = 3, overflow = TextOverflow.Ellipsis)
    Text(label, Modifier.faded(0.7f), style = Fonts.subheadline)
    Text(chapter.name, style = Fonts.title3.bold, textAlign = TextAlign.Center)
    model.title(chapter)?.let { SecondaryText(it) }
    when (val state = readerChapter?.state) {
        null -> {}
        is ReaderChapter.State.Loading -> CircularProgressIndicator(Modifier.padding(top = 6.dp).size(24.dp), Color.Gray.orBlack(), 3.dp)
        is ReaderChapter.State.Failed -> {
            SecondaryText(state.error.short)
            Pill(if (state.error.check == null) T.common.tryAgain else T.common.openCheck, Modifier.padding(top = 4.dp)) {
                model.readerScope.launch {
                    SiteCheck.open(state.error.check)
                    model.retry(readerChapter)
                }
            }
        }
        is ReaderChapter.State.Unmatched -> Pill(readerChapter.link?.sourceName?.let { T.reader.findOn(it) } ?: T.reader.findOnSource, Modifier.padding(top = 4.dp)) { model.chapterToMatch = readerChapter }
        is ReaderChapter.State.Ready -> readerChapter.sourceChapter?.group?.let { SecondaryText(it) }
    }
}
