package party.cleo.vendetta.comments

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.CommentsProvider
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.TrackerIcon

/** Whose comments they are. Stands beside everything that leads to them. */
// parity: comments.icon
@Composable
fun ProviderIcon(provider: CommentsProvider?, size: Dp, modifier: Modifier = Modifier) {
    val path = provider?.iconPath
    if (path != null) TrackerIcon(path, size, modifier) else Symbol(R.drawable.ic_chat_bubble, modifier = modifier, size = size)
}

@Composable
fun MenuScope.CommentsItem(name: String, site: CommentsProvider, onClick: () -> Unit) =
    Item(name, R.drawable.ic_chat_bubble, picture = { ProviderIcon(site, 20.dp) }, onClick = onClick)

/** The comments of the only site there is, or all of them to choose from. */
@Composable
fun MenuScope.CommentMenu(name: String, open: (CommentsProvider) -> Unit) {
    val sites = app.chapterComments
    if (sites.size == 1) CommentsItem(name, sites.first()) { open(sites.first()) }
    else if (sites.isNotEmpty()) Submenu(name, R.drawable.ic_chat_bubble) { CommentChoices(open) }
}

@Composable
fun MenuScope.CommentChoices(open: (CommentsProvider) -> Unit) = app.chapterComments.forEach { site -> CommentsItem(site.name, site) { open(site) } }

/** A button for each site, next to each other. */
@Composable
fun CommentPills(open: (CommentsProvider) -> Unit) {
    val sites = app.chapterComments
    if (sites.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        sites.forEach { site ->
            val label = Modifier.semantics { contentDescription = T.comments.onProvider(site.name) }
            if (sites.size == 1) Pill(T.reader.comments, label, icon = R.drawable.ic_chat_bubble, end = { ProviderIcon(site, 20.dp) }) { open(site) }
            else Pill(site.name, label, start = { ProviderIcon(site, 20.dp) }) { open(site) }
        }
    }
}
