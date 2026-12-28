package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.core.LinkRow
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.OnPicture
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Slanted
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.hiddenWhileLoading
import party.cleo.vendetta.design.onPicture
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.shaded

@Composable
fun BannerRail(items: List<LinkRow>) {
    val perform = LocalActionHandler.current
    Rail {
        itemsIndexed(items) { _, item ->
            BannerImage(item.image, item.title, item.subtitle, Modifier.pressable { perform(item.action) }.size(210.dp, 120.dp), palette.cornerRadius, isLarge = false, isMature = item.mature)
        }
    }
}

/** A picture with its words on top. */
@Composable
fun BannerImage(image: String?, title: String, subtitle: String?, modifier: Modifier, corner: Dp, isLarge: Boolean, isMature: Boolean = false) {
    Box(modifier.clip(RoundedCornerShape(corner)).edged(RoundedCornerShape(corner)), Alignment.BottomStart) {
        RemoteImage(image, Modifier.fillMaxSize(), isMature = isMature)
        Box(Modifier.fillMaxSize().hiddenWhileLoading().shaded(Brush.verticalGradient((if (isLarge) 0.5f else 0f) to Color.Black.copy(alpha = if (isLarge) 0f else 0.1f), 1f to Color.Black.copy(alpha = 0.85f))))
        Column(Modifier.onPicture().padding(if (isLarge) 16.dp else 12.dp), Arrangement.spacedBy(if (isLarge) 4.dp else 2.dp)) {
            Text(title, style = (if (isLarge) Fonts.title2 else Fonts.subheadline).bold, color = OnPicture, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) Text(subtitle, style = if (isLarge) Fonts.subheadline else Fonts.caption, color = OnPicture.faded(0.8f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
fun SlimBanners(items: List<LinkRow>) = Rail {
    itemsIndexed(items) { _, item ->
        ActionLink(item.action, Modifier.fillParentMaxWidth().height(68.dp)) {
            Row(Modifier.fillMaxSize().clip(palette.panel).panel(palette), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(start = 14.dp), Arrangement.spacedBy(2.dp)) {
                    Text(item.title, style = Fonts.subheadline.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    item.subtitle?.let { Text(it, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                RemoteImage(item.image, Modifier.size(104.dp, 68.dp).clip(Slanted(14.dp)), isMature = item.mature)
            }
        }
    }
}
