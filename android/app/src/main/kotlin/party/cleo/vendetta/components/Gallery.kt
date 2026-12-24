package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.core.Flow
import party.cleo.vendetta.core.GalleryItem
import party.cleo.vendetta.core.PictureSet
import party.cleo.vendetta.core.flagEmoji
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.PictureViewer
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable

/** Opens the viewer for all covers of the series on screen. */
val LocalShowCovers = staticCompositionLocalOf<(() -> Unit)?> { null }

fun LazyListScope.gallery(set: PictureSet, id: String, look: ListLook) = when (set.layout) {
    Flow.RAIL -> item(id, "pictures") { Drawn(look) { Rail { itemsIndexed(set.items) { _, item -> Box(Modifier.width(Sizes.card * palette.style.cardScale.toFloat())) { GalleryPicture(item, set.items) } } } } }
    Flow.GRID -> tiles(set.items, id, look, 140.dp, 14.dp) { GalleryPicture(it, set.items) }
}

@Composable
private fun GalleryPicture(item: GalleryItem, all: List<GalleryItem>) {
    // parity: series.samples
    var isLarge by remember { mutableStateOf(false) }
    val open = if (item.full != null) ({ isLarge = true }) else LocalShowCovers.current
    if (isLarge) {
        val large = all.mapNotNull { it.full }
        PictureViewer(large, large.indexOf(item.full)) { isLarge = false }
    }
    Column((if (open == null) Modifier else Modifier.pressable(onClick = open)).fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
        Cover(item.image)
        val words = listOfNotNull(item.flag?.let(::flagEmoji), item.caption).joinToString(" ")
        if (words.isNotEmpty()) Text(words, style = Fonts.footnote.copy(fontWeight = FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
