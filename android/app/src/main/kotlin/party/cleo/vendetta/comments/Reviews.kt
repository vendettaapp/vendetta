package party.cleo.vendetta.comments

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.components.ExpandableText
import party.cleo.vendetta.components.ScoreMark
import party.cleo.vendetta.components.SeriesButton
import party.cleo.vendetta.components.short
import party.cleo.vendetta.core.Comment
import party.cleo.vendetta.core.Opinion
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.orBlack
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.design.semibold

/** Opinions of a sentence, with how many agree. */
// parity: comments.votes
@Composable
fun VoteList(items: List<Comment>) = Column(Modifier.padding(horizontal = Sizes.margin).fillMaxWidth().panel(palette)) {
    val context = LocalContext.current
    items.forEachIndexed { index, item ->
        if (index > 0) HorizontalLine()
        val likes = item.likes ?: 0
        LongPressMenu(menu = { Item(T.comments.copyText, R.drawable.ic_content_copy) { Browser.copy(context, item.text) } }) { hold ->
            Row(Modifier.pressable(onHold = hold) {}.padding(vertical = 12.dp).padding(end = 14.dp)) {
                Column(Modifier.width(52.dp.scaledWithText).clearAndSetSemantics { contentDescription = T.comments.likes(likes) }, horizontalAlignment = Alignment.CenterHorizontally) {
                    Symbol(R.drawable.ic_arrow_drop_up, size = 24.dp, tint = palette.muted)
                    Text(Texts.short(likes), style = Fonts.footnote.semibold.digits, color = palette.muted, maxLines = 1)
                }
                Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
                    Text(item.author, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    ExpandableText(item.text, 12, Modifier)
                }
            }
        }
    }
}

@Composable
private fun OpinionTag(opinion: Opinion, text: String?) {
    val (color, icon) = when (opinion) {
        Opinion.POSITIVE -> (palette.colorNamed("positive") ?: Color(0xff22c55e).orBlack()) to R.drawable.ic_thumb_up_fill
        Opinion.NEUTRAL -> palette.muted to R.drawable.ic_remove
        Opinion.NEGATIVE -> palette.destructive to R.drawable.ic_thumb_down_fill
    }
    // Some sites have long words for it, and the name beside it needs room too.
    Row(Modifier.widthIn(max = 112.dp.scaledWithText).background(color.faded(0.14f), palette.control).padding(horizontal = 7.dp, vertical = 4.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
        Symbol(icon, size = 12.dp, tint = color)
        Text(text ?: Texts.observed(opinion.label()), style = Fonts.caption2.semibold, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** How many agree, how many don't, and how many answered. */
@Composable
fun VoteCounts(up: UInt?, down: UInt?, replies: UInt?, modifier: Modifier = Modifier) {
    val parts = listOf<Triple<UInt?, Int, (Int) -> String>>(
        Triple(up, R.drawable.ic_arrow_upward) { T.comments.agree(it) }, Triple(down, R.drawable.ic_arrow_downward) { T.comments.disagree(it) }, Triple(replies, R.drawable.ic_chat_bubble) { T.comments.answers(it) },
    ).filter { it.first != null }
    if (parts.isNotEmpty()) Row(modifier, Arrangement.spacedBy(14.dp)) {
        parts.forEach { (number, icon, meaning) ->
            Row(Modifier.clearAndSetSemantics { contentDescription = meaning(number!!.toInt()) }, Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
                Symbol(icon, size = 14.dp, tint = palette.muted)
                Text(Texts.short(number!!.toLong()), style = Fonts.caption.digits, color = palette.muted)
            }
        }
    }
}

/** A review. Where it is about another series, it is a card that leads there. */
@Composable
fun ReviewView(review: Comment, modifier: Modifier = Modifier) {
    val series = review.series
    if (series != null) SeriesButton(series, modifier) { ReviewCard(review, series) } else FullReview(review, modifier)
}

@Composable
private fun FullReview(review: Comment, modifier: Modifier) = Column(modifier.fillMaxWidth().panel(palette).padding(palette.inset(14.dp)), Arrangement.spacedBy(8.dp)) {
    Byline(review)
    review.title?.let { Text(it, style = Fonts.subheadline.bold) }
    if (review.parts.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        review.parts.forEach { part ->
            Row(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(4.dp)) {
                Text(part.label, style = Fonts.caption, color = palette.muted)
                Text(part.value, style = Fonts.caption.semibold)
            }
        }
    }
    ExpandableText(review.text, 8, Modifier)
    VoteCounts(review.upvotes, review.downvotes, review.replies)
}

@Composable
private fun ReviewCard(review: Comment, series: SeriesItem) = Row(Modifier.fillMaxWidth().panel(palette).heightIn(min = 128.dp).padding(palette.inset(12.dp)), Arrangement.spacedBy(12.dp)) {
    Cover(series.cover, 78.dp, isMature = series.mature)
    Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
        Text(series.title, style = Fonts.subheadline.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Byline(review)
        Text(remember(review) { short(review.text) }, style = Fonts.caption, color = palette.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Byline(review: Comment) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        RemoteImage(review.avatar, Modifier.size(28.dp).clip(CircleShape), icon = R.drawable.ic_person_fill)
        Column(Modifier.weight(1f)) {
            Text(review.author, style = Fonts.footnote.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val facts = listOfNotNull(review.createdAt?.let(Dates::age), review.status)
            if (facts.isNotEmpty()) Text(facts.joinToString(" · "), style = Fonts.caption2, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        review.opinion?.let { OpinionTag(it, review.opinionText) }
        review.score?.let { ScoreMark(it) }
    }
}
