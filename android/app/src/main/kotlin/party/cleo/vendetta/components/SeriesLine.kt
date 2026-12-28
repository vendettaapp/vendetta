package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import party.cleo.vendetta.design.Cover
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

/** A series in a form. */
@Composable
fun SeriesLine(cover: String?, title: String, detail: String, modifier: Modifier = Modifier, isMature: Boolean = false, lines: Int = 2) = Row(modifier, Arrangement.spacedBy(Sizes.gap), Alignment.CenterVertically) {
    Cover(cover, Sizes.cover, isMature = isMature)
    Column(verticalArrangement = Arrangement.spacedBy(Sizes.lines)) {
        Text(title, style = Fonts.subheadline.semibold, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (detail.isNotEmpty()) Text(detail, style = Fonts.footnote, color = palette.muted, maxLines = lines, overflow = TextOverflow.Ellipsis)
    }
}
