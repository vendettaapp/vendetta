package party.cleo.vendetta.comments

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.ProvideHiddenTabs
import party.cleo.vendetta.app.Route
import party.cleo.vendetta.app.Stack
import party.cleo.vendetta.app.TrackerDestination
import party.cleo.vendetta.app.app
import party.cleo.vendetta.browse.PageScreen
import party.cleo.vendetta.browse.id
import party.cleo.vendetta.components.ActionRow
import party.cleo.vendetta.components.ComponentContent
import party.cleo.vendetta.components.ListStyle
import party.cleo.vendetta.components.Rail
import party.cleo.vendetta.components.each
import party.cleo.vendetta.core.Comment
import party.cleo.vendetta.core.CommentLayout
import party.cleo.vendetta.core.CommentSet
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.name
import party.cleo.vendetta.design.names
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

fun LazyListScope.comments(set: CommentSet, id: String, look: ListStyle) {
    when (set.layout) {
        CommentLayout.THREAD -> {
            if (set.heading != null || set.note != null || set.buttons.isNotEmpty()) item("$id top", "comments top") { ComponentContent(look) { CommentsTop(set) } }
            each(set.items.threads(), id, "comments", look, name = { it.first().name }) { index, thread -> CommentThread(thread, index == 0) }
        }
        CommentLayout.VOTES -> item(id, "votes") { ComponentContent(look) { VoteList(set.items) } }
        CommentLayout.REVIEWS -> each(set.items, id, "review", look, 12.dp, Comment::name) { _, review -> ReviewView(review, Modifier.padding(horizontal = Sizes.margin)) }
        CommentLayout.CARDS -> item(id, "review cards") { ComponentContent(look) {
            val names = remember(set.items) { set.items.names(Comment::name) }
            Rail { itemsIndexed(set.items, { index, _ -> names[index] }) { _, review -> ReviewView(review, Modifier.width(310.dp)) } }
        } }
    }
}

/** Whose comments they are and what can be done about them, or why there are none. */
@Composable
private fun CommentsTop(comments: CommentSet) = Column(Modifier.padding(bottom = if (comments.items.isEmpty()) 0.dp else 16.dp), Arrangement.spacedBy(16.dp)) {
    val site = app.comments.firstOrNull { it.id == comments.provider }
    comments.heading?.let {
        Row(Modifier.padding(horizontal = Sizes.margin).semantics(mergeDescendants = true) { heading() }, Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            ProviderIcon(site, 20.dp)
            Text(it, style = Fonts.subheadline.semibold)
        }
    }
    comments.note?.let {
        Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
            ProviderIcon(site, 36.dp)
            Text(it, style = Fonts.subheadline, color = palette.muted, textAlign = TextAlign.Center)
        }
    }
    if (comments.buttons.isNotEmpty()) ActionRow(comments.buttons)
}

/** Over the reader, which stays where it was. */
// parity: reader.comments
@Composable
fun CommentsSheet(page: PageRef, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val tracker = app.tracker
    val routes = remember { mutableStateListOf(Route(Place.Page(page))) }
    Box(Modifier.fillMaxWidth().fillMaxHeight()) {
        ProvideHiddenTabs {
            Stack(routes, close) { place -> if (place == routes.first().place) PageScreen(tracker, page, close = close) else TrackerDestination(tracker, place) }
        }
    }
}
