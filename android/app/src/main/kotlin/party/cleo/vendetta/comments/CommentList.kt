package party.cleo.vendetta.comments

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.components.ExpandableText
import party.cleo.vendetta.components.ScoreMark
import party.cleo.vendetta.core.Comment
import party.cleo.vendetta.core.CommentImage
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.ImageViewer
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold

/** Threads, each with the answers under it. */
// parity: page.comments
fun List<Comment>.threads(): List<List<Comment>> = buildList<MutableList<Comment>> {
    for (comment in this@threads) if (comment.depth == 0u || isEmpty()) add(mutableListOf(comment)) else last().add(comment)
}

/** Answers that are shown before the rest is asked for. */
private const val INITIAL_REPLIES = 2

@Composable
fun CommentThread(comments: List<Comment>, isFirst: Boolean) {
    var isOpen by rememberSaveable { mutableStateOf(false) }
    // One more is not worth a button.
    val shown = if (isOpen || comments.size <= INITIAL_REPLIES + 2) comments else comments.take(INITIAL_REPLIES + 1)
    Column {
        if (!isFirst) HorizontalLine(Modifier.padding(horizontal = Sizes.margin))
        Column(Modifier.padding(top = if (isFirst) 0.dp else 14.dp, bottom = 14.dp), Arrangement.spacedBy(14.dp)) {
            // Further in there would be no room left for the text.
            val line = palette.border.takeIf { palette.style.connectsReplies }
            shown.forEach { comment ->
                val depth = comment.depth.toInt().coerceAtMost(3)
                val joint = if (line == null || depth == 0) Modifier else Modifier.drawBehind {
                    val reach = 14.dp.toPx()
                    drawRect(line, Offset((Sizes.margin + 22.dp * (depth - 1) + 14.dp).toPx(), -reach), Size(1.dp.toPx(), size.height + 2 * reach))
                }
                CommentView(comment, joint.padding(start = 22.dp * depth))
            }
            if (shown.size < comments.size) Text(
                T.comments.moreAnswers(comments.size - shown.size), Modifier.padding(start = Sizes.margin + 22.dp).pressable { isOpen = true }.padding(vertical = 4.dp),
                style = Fonts.footnote.semibold, color = palette.link,
            )
        }
    }
}

@Composable
private fun CommentView(comment: Comment, modifier: Modifier) {
    val context = LocalContext.current
    var viewed by remember { mutableStateOf<Int?>(null) }
    viewed?.let { ImageViewer(comment.images.map { image -> image.url }, it) { viewed = null } }
    val app = app
    LongPressMenu(modifier = modifier, menu = {
        if (comment.text.isNotEmpty()) Item(T.comments.copyText, R.drawable.ic_content_copy) { Browser.copy(context, comment.text) }
        // parity: comments.hide
        Item(T.comments.hidePerson(comment.author), R.drawable.ic_visibility_off, destructive = true) { app.scope.launch { failure { app.updateCommentSettings { setCommentAuthorHidden(comment.author, true) } } } }
    }) { hold ->
        Column(Modifier.pressable(onHold = hold) {}, Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                RemoteImage(comment.avatar, Modifier.size(28.dp).clip(CircleShape), icon = R.drawable.ic_person_fill)
                Row(Modifier.weight(1f), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Text(comment.author, Modifier.weight(1f, fill = false), style = Fonts.footnote.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val facts = listOfNotNull(comment.createdAt?.let(Dates::age), comment.status)
                    if (facts.isNotEmpty()) Text(facts.joinToString(" · "), style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                val likes = comment.likes ?: 0
                if (likes != 0L) Row(Modifier.clearAndSetSemantics { contentDescription = if (likes > 0) T.comments.likes(likes) else T.android.dislikes(-likes) }, horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Symbol(if (likes > 0) R.drawable.ic_thumb_up else R.drawable.ic_thumb_down, size = 14.dp, tint = palette.muted)
                    Text(Texts.short(likes), style = Fonts.caption.digits, color = palette.muted)
                }
                comment.score?.let { ScoreMark(it) }
            }
            comment.title?.let { Text(it, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline.bold) }
            if (comment.text.isNotEmpty()) ExpandableText(comment.text, 10)
            VoteCounts(comment.upvotes, comment.downvotes, comment.replies, Modifier.padding(horizontal = Sizes.margin))
            val picture = @Composable { index: Int, modifier: Modifier ->
                val image = comment.images[index]
                RemoteImage(
                    image.url,
                    modifier.aspectRatio(image.shape).clip(RoundedCornerShape(palette.cornerRadius)).clickable { viewed = index }.semantics { contentDescription = T.comments.picture },
                )
            }
            // As large as it fits, but never a screen of its own.
            if (comment.images.size == 1) Box(Modifier.padding(horizontal = Sizes.margin)) { picture(0, Modifier.widthIn(max = 260.dp * comment.images[0].shape).fillMaxWidth()) }
            else if (comment.images.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
                comment.images.indices.forEach { picture(it, Modifier.height(220.dp)) }
            }
        }
    }
}

private val CommentImage.shape get() = (aspect ?: 1.0).toFloat().coerceIn(0.4f, 3f)
