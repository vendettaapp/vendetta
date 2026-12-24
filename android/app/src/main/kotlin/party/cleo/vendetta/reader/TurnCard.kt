package party.cleo.vendetta.reader

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.check
import party.cleo.vendetta.app.detail
import party.cleo.vendetta.app.host
import party.cleo.vendetta.comments.CommentPills
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ReaderBackdrop
import party.cleo.vendetta.core.chapterComments
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.isLight
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.library.StatusChoices
import party.cleo.vendetta.library.options
import party.cleo.vendetta.library.score
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.sources.SiteCheck

/** Before the first page, between two chapters, and after the last page. */
@Composable
fun TurnCard(turn: ReaderTurn, model: ReaderModel, modifier: Modifier = Modifier) {
    // A side that hasn't been opened yet is still known from the tracker's list.
    val from = model.chapter(turn.before)
    val to = model.chapter(turn.after)
    val before = from?.chapter ?: to?.let { model.previous(it.chapter) }
    val after = to?.chapter ?: from?.let { model.next(it.chapter) }
    val color = when (model.options.backdrop) {
        ReaderBackdrop.WHITE -> Color.Black
        ReaderBackdrop.SYSTEM -> palette.text
        ReaderBackdrop.BLACK, ReaderBackdrop.GRAY -> Color.White
        ReaderBackdrop.PAGE -> if (model.paper?.isLight == true) Color.Black else Color.White
    }
    CompositionLocalProvider(LocalContentColor provides color) {
        Column(modifier.padding(24.dp), Arrangement.spacedBy(20.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            if (before != null) TurnSide(if (from?.isReady == true) T.reader.finished else T.reader.previous, before, from, model)
            // parity: reader.comments
            if (from?.isReady == true) CommentPills { model.commented = chapterComments(it.id, model.item.id, from.chapter) }
            val missing = if (before != null && after != null) model.missing(before, after) else 0
            if (missing > 0) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Symbol(R.drawable.ic_warning_fill, size = 18.dp, tint = Warning)
                Text(T.reader.missingHere(missing), style = Fonts.footnote.semibold, color = Warning)
            }
            if (after != null) TurnSide(T.reader.next, after, to, model) else {
                Text(T.reader.thatWasTheNewestChapter, Modifier.alpha(0.7f))
                if (from != null) ScoreButtons(model)
                Pill(T.reader.backToSeries) { model.wantsClose = true }
            }
        }
    }
}

private val Warning = Color(0xffff9500)

/** At the end of a series, where there is something to say about it. */
@Composable
private fun ScoreButtons(model: ReaderModel) {
    val tracking = model.entry?.tracking ?: return
    val options = model.tracking ?: return
    Row(horizontalArrangement = Arrangement.spacedBy(Sizes.gap), verticalAlignment = Alignment.CenterVertically) {
        options.score?.let { scale ->
            Menu({
                Choices(listOf<Pair<Double?, String>>(null to T.reader.noScore) + scale.options(tracking.score).map { it to score(it) }, tracking.score) { model.change(tracking.copy(score = it)) }
            }) { open -> Pill(tracking.score?.let(::score) ?: T.reader.score, icon = if (tracking.score == null) R.drawable.ic_star else R.drawable.ic_star_fill, onClick = open) }
        }
        Menu({ StatusChoices(options, tracking.status) { model.change(tracking.copy(status = it)) } }) { open ->
            Pill(Texts.said(tracking.status.label()), icon = tracking.status.symbol, onClick = open)
        }
    }
}

@Composable
private fun TurnSide(label: String, chapter: Chapter, opened: ReaderChapter?, model: ReaderModel) = Column(
    verticalArrangement = Arrangement.spacedBy(4.dp), horizontalAlignment = Alignment.CenterHorizontally,
) {
    @Composable
    fun quiet(text: String) = Text(text, Modifier.alpha(0.7f), style = Fonts.footnote, textAlign = TextAlign.Center, maxLines = 3, overflow = TextOverflow.Ellipsis)
    Text(label, Modifier.alpha(0.7f), style = Fonts.subheadline)
    Text(chapter.name, style = Fonts.title3.bold, textAlign = TextAlign.Center)
    chapter.subtitle?.let { quiet(it) }
    when (val state = opened?.state) {
        null -> {}
        is ReaderChapter.State.Loading -> CircularProgressIndicator(Modifier.padding(top = 6.dp).size(24.dp), Color.Gray, 3.dp)
        is ReaderChapter.State.Failed -> {
            quiet(state.error.detail)
            Pill(if (state.error.check == null) T.common.tryAgain else T.common.openCheck, Modifier.padding(top = 4.dp)) {
                SiteCheck.allow(state.error.check?.host())
                model.retry(opened)
            }
        }
        is ReaderChapter.State.Unsure -> Pill(opened.link?.sourceName?.let { T.reader.findOn(it) } ?: T.reader.findOnSource, Modifier.padding(top = 4.dp)) { model.choosing = opened }
        is ReaderChapter.State.Ready -> opened.found?.group?.let { quiet(it) }
    }
}
