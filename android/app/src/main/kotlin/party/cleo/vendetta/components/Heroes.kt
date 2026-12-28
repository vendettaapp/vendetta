package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.hiddenWhileLoading
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.onPicture
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.shaded

/** One picture after the other, as wide as the page. */
@Composable
fun HeroCarousel(items: List<SeriesItem>) = Rail {
    itemsIndexed(items) { _, item ->
        SeriesButton(item) { BannerImage(item.cover, item.title, item.subtitle, Modifier.fillParentMaxWidth().height(260.dp), palette.cornerRadius * 2, isLarge = true, isMature = item.mature) }
    }
}

/** From edge to edge, with where it is among them. */
@Composable
fun FullHero(items: List<SeriesItem>) = Box {
    val palette = palette
    val pager = rememberPagerState { items.size }
    HorizontalPager(pager, beyondViewportPageCount = 1) { index ->
        val item = items.getOrNull(index) ?: return@HorizontalPager
        SeriesButton(item) {
            Box(Modifier.fillMaxWidth().height(380.dp), Alignment.BottomStart) {
                RemoteImage(item.cover, Modifier.fillMaxSize(), isMature = item.mature)
                Box(Modifier.fillMaxSize().shaded(Brush.verticalGradient(0.45f to palette.background.copy(alpha = 0f), 0.8f to palette.background.copy(alpha = 0.85f), 1f to palette.background)))
                Column(Modifier.onPicture().padding(start = Sizes.margin, end = 72.dp, bottom = 10.dp), Arrangement.spacedBy(6.dp)) {
                    if (item.badges.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { item.badges.forEach { BadgeView(it) } }
                    Text(item.title, style = Fonts.title1.bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    (item.note ?: item.subtitle)?.let { Text(it, style = Fonts.subheadline, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
            }
        }
    }
    Text(
        "${pager.currentPage + 1} / ${items.size}",
        Modifier.align(Alignment.BottomEnd).hiddenWhileLoading().padding(Sizes.margin).background(Color.Black.faded(0.6f), palette.control).padding(horizontal = 9.dp, vertical = 4.dp).clearAndSetSemantics {},
        style = Fonts.caption.semibold.digits, color = Color.White,
    )
}

/** The one in the middle is what it is about. */
@Composable
fun FocusHero(items: List<SeriesItem>) = Column(verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
    val list = rememberLazyListState()
    val width = 196.dp
    /** How far a cover is from the middle, in covers. */
    fun distance(index: Int): Float {
        val place = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == index } ?: return 1f
        val middle = list.layoutInfo.run { (viewportStartOffset + viewportEndOffset) / 2 }
        return (abs(place.offset + place.size / 2 - middle).toFloat() / place.size).coerceAtMost(1f)
    }
    val current by remember(items) {
        derivedStateOf {
            val middle = list.layoutInfo.run { (viewportStartOffset + viewportEndOffset) / 2 }
            items.getOrNull(list.layoutInfo.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - middle) }?.index ?: 0)
        }
    }
    BoxWithConstraints {
        LazyRow(
            Modifier.fillMaxWidth(), list, PaddingValues(horizontal = ((maxWidth - width) / 2).coerceAtLeast(0.dp)), horizontalArrangement = Arrangement.spacedBy(4.dp),
            flingBehavior = rememberSnapFlingBehavior(list, SnapPosition.Center),
        ) {
            itemsIndexed(items) { index, item ->
                SeriesButton(item, Modifier.graphicsLayer {
                    val away = distance(index)
                    scaleX = 1 - 0.16f * away
                    scaleY = scaleX
                    if (!isEink) alpha = 1 - 0.45f * away
                }) { Cover(item.cover, width, isMature = item.mature) { if (palette.style.showsFacts) FactStrip(item, Modifier.align(Alignment.BottomStart).hiddenWhileLoading().padding(8.dp)) } }
            }
        }
    }
    current?.let { item ->
        Column(Modifier.padding(horizontal = 32.dp), Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally) {
            Text(item.title, style = Fonts.headline, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(item.note ?: item.subtitle ?: item.genres.take(3).joinToString(" · "), style = Fonts.footnote, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Words in the corner of a picture. */
@Composable
fun HeroCaption(text: String, modifier: Modifier) = Text(
    text, modifier.padding(8.dp).background(Color.Black.faded(0.72f), palette.control).padding(horizontal = 7.dp, vertical = 4.dp), style = Fonts.caption2.bold, color = Color.White, maxLines = 1,
)
