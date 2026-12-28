package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.core.LinkGroup
import party.cleo.vendetta.core.LinkLayout
import party.cleo.vendetta.core.LinkRow
import party.cleo.vendetta.core.LinkSet
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HorizontalLine
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

/** Places to go to. */
fun LazyListScope.links(set: LinkSet, id: String, look: ListStyle) {
    val links = set.groups.flatMap { it.links }
    when (set.layout) {
        LinkLayout.LIST -> each(set.groups, id, "links", look, 18.dp) { _, group -> LinkGroupView(group) }
        LinkLayout.CARDS -> item(id, "banners") { ComponentContent(look) { BannerRail(links) } }
        LinkLayout.SLIM -> item(id, "slim banners") { ComponentContent(look) { SlimBanners(links) } }
        LinkLayout.ARTICLES -> each(links, id, "article", look, Sizes.gap) { _, article -> ArticleRow(article) }
    }
}

@Composable
private fun LinkGroupView(group: LinkGroup) = Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
    group.title?.let { SmallTitle(it) }
    val inset = palette.inset(14.dp).calculateStartPadding(LayoutDirection.Ltr)
    Column(Modifier.panel(palette)) {
        group.links.forEachIndexed { index, link ->
            if (index > 0) HorizontalLine(Modifier.padding(start = inset + if (link.icon == null) 0.dp else 36.dp))
            ActionLink(link.action) { LinkLine(link, inset) }
        }
    }
}

@Composable
private fun LinkLine(link: LinkRow, inset: Dp) = Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = inset, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    symbol(link.icon)?.let { Symbol(it, tint = palette.link) }
    Column(Modifier.weight(1f), Arrangement.spacedBy(1.dp)) {
        Text(link.title, style = Fonts.subheadline.semibold)
        link.subtitle?.let { Text(it, style = Fonts.caption, color = palette.muted) }
    }
    link.note?.let { Text(it, style = Fonts.footnote.digits, color = palette.muted) }
    Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
}

@Composable
private fun ArticleRow(article: LinkRow) = ActionLink(article.action, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) {
    Row(Modifier.fillMaxWidth().panel(palette).padding(palette.inset(12.dp)), Arrangement.spacedBy(Sizes.gap)) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
            Text(article.title, style = Fonts.subheadline.semibold, maxLines = 3, overflow = TextOverflow.Ellipsis)
            article.text?.let { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
            val origin = listOfNotNull(article.source, article.createdAt?.let(Dates::age)).joinToString(" · ")
            if (origin.isNotEmpty()) Text(origin, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        article.image?.let { RemoteImage(it, Modifier.size(68.dp).clip(RoundedCornerShape(palette.cornerRadius)), isMature = article.mature) }
    }
}
