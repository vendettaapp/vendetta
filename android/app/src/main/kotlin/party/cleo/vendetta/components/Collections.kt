package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.max
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.core.Collection
import party.cleo.vendetta.core.CollectionLayout
import party.cleo.vendetta.core.CollectionSet
import party.cleo.vendetta.core.TileLook
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Slanted
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.hiddenWhileLoading
import party.cleo.vendetta.design.name
import party.cleo.vendetta.design.onPicture
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.raised
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.shaded
import party.cleo.vendetta.design.solid

fun LazyListScope.collections(set: CollectionSet, id: String, look: ListStyle) = when (set.layout) {
    CollectionLayout.RAIL -> item(id, "collections") { ComponentContent(look) { Rail { itemsIndexed(set.items) { _, item -> CollectionCard(item, 236.dp) } } } }
    CollectionLayout.GRID -> tiles(set.items, id, look, 158.dp, Sizes.gap) { CollectionCard(it) }
    CollectionLayout.LIST -> each(set.items, id, "collection", look, Sizes.gap, Collection::name) { _, item -> CollectionRow(item) }
    CollectionLayout.TILES -> each(set.items, id, "collection tile", look, Sizes.gap, Collection::name) { _, item ->
        when (palette.style.tiles) {
            TileLook.SLANTED -> SlantedTile(item)
            TileLook.BOXED -> BoxedTile(item)
        }
    }
}

/** With its creator and description. */
@Composable
private fun CollectionRow(item: Collection) = ActionLink(item.action, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) {
    Column(Modifier.fillMaxWidth().panel(palette).padding(palette.inset(14.dp)), Arrangement.spacedBy(10.dp)) {
        item.author?.let { author ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                RemoteImage(item.avatar, Modifier.size(24.dp).clip(CircleShape), icon = R.drawable.ic_person_fill)
                Text(author, Modifier.weight(1f, fill = false), style = Fonts.footnote.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                item.createdAt?.let(Dates::age)?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = 1) }
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(item.title, style = Fonts.headline, maxLines = 2, overflow = TextOverflow.Ellipsis)
            (item.text ?: item.subtitle)?.let { Text(remember(it) { withHiddenSpoilers(it) }, style = Fonts.subheadline, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
        }
        if (item.covers.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { item.covers.take(5).forEach { Cover(it, 52.dp, isMature = item.mature) } }
        if (item.note != null || item.stats.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            item.note?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = 1) }
            StatLine(item.stats)
        }
    }
}

/** A few of its covers like a hand of cards. */
@Composable
private fun CollectionCard(item: Collection, width: Dp? = null) = ActionLink(item.action, if (width == null) Modifier.fillMaxWidth() else Modifier.width(width)) {
    Column(Modifier.fillMaxWidth().clip(palette.panel).solid().panel(palette), Arrangement.spacedBy(8.dp)) {
        Box(Modifier.fillMaxWidth().height(148.dp)) {
            // The first is in front, in the middle.
            item.covers.take(3).forEachIndexed { index, url ->
                val side = if (index == 0) 0 else if (index == 1) -1 else 1
                Box(Modifier.align(Alignment.Center).zIndex(-index.toFloat()).graphicsLayer {
                    translationX = side * 36.dp.toPx()
                    translationY = (if (index == 0) 14.dp else 18.dp).toPx()
                    rotationZ = side * 11f
                    scaleX = if (index == 0) 1.06f else 0.94f
                    scaleY = scaleX
                    transformOrigin = TransformOrigin(0.5f, 1f)
                }.raised(4.dp, RoundedCornerShape(palette.cornerRadius))) { Cover(url, 78.dp, isMature = item.mature) }
            }
            item.note?.let { HeroCaption(it, Modifier.align(Alignment.TopEnd)) }
        }
        Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 12.dp), Arrangement.spacedBy(2.dp)) {
            Text(item.title, style = Fonts.subheadline.semibold, minLines = if (width == null) 2 else 1, maxLines = 2, overflow = TextOverflow.Ellipsis)
            item.subtitle?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
    }
}

/** A box like the others on the page, with its covers one behind the other. */
@Composable
private fun BoxedTile(item: Collection) = ActionLink(item.action, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).semantics(mergeDescendants = true) {}) {
    Row(Modifier.fillMaxWidth().clip(palette.panel).solid().panel(palette).padding(12.dp), Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(Sizes.lines)) {
            Text(item.title, style = Fonts.headline, maxLines = 2, overflow = TextOverflow.Ellipsis)
            item.subtitle?.let { Text(it, style = Fonts.footnote, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            item.note?.let { Text(it, style = Fonts.caption.digits, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy((-22).dp)) {
            item.covers.take(4).forEachIndexed { index, url -> Box(Modifier.zIndex(-index.toFloat()).raised(3.dp, RoundedCornerShape(palette.cornerRadius))) { Cover(url, 56.dp, isMature = item.mature) } }
        }
        Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
    }
}

/** As wide as the page, with leaning strips of its covers. */
@Composable
private fun SlantedTile(item: Collection) = ActionLink(item.action, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin)) {
    val slant = 22.dp
    Box(
        Modifier.fillMaxWidth().height(112.dp).clip(palette.panel).background(palette.fill).then(if (palette.style.isOutlined) Modifier.border(1.dp, palette.border, palette.panel) else Modifier),
        Alignment.CenterStart,
    ) {
        Layout({ item.covers.forEach { RemoteImage(it, Modifier.clip(Slanted(slant)), isMature = item.mature) } }, Modifier.fillMaxSize()) { strips, room ->
            val lean = slant.roundToPx()
            val width = (room.maxWidth + lean) / max(strips.size, 1)
            val placed = strips.map { it.measure(Constraints.fixed(width + lean - 2.dp.roundToPx(), room.maxHeight)) }
            layout(room.maxWidth, room.maxHeight) { placed.forEachIndexed { index, strip -> strip.place(index * width - lean, 0) } }
        }
        Box(Modifier.fillMaxSize().hiddenWhileLoading().shaded(Brush.horizontalGradient(listOf(Color.Black.copy(alpha = 0.9f), Color.Black.copy(alpha = 0.55f), Color.Black.copy(alpha = 0.1f)))))
        Column(Modifier.onPicture().padding(start = 16.dp), Arrangement.spacedBy(3.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(item.title.uppercase(), style = Fonts.title2.copy(fontWeight = FontWeight.ExtraBold), color = OnPicture, maxLines = 1)
                Symbol(R.drawable.ic_chevron_right, modifier = Modifier.hiddenWhileLoading(), size = 22.dp, tint = OnPicture)
            }
            item.subtitle?.let { Text(it, style = Fonts.footnote.copy(fontWeight = FontWeight.Medium), color = OnPicture.faded(0.8f), maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        item.note?.let { HeroCaption(it, Modifier.align(Alignment.BottomEnd)) }
    }
}

@Composable
fun SmallTitle(text: String) = Text(text, Modifier.semantics { heading() }, style = Fonts.footnote.semibold, color = palette.muted)
