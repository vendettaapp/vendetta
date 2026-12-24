package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.core.NoticeTone
import party.cleo.vendetta.core.TextLayout
import party.cleo.vendetta.core.TextSet
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

@Composable
fun TextView(set: TextSet) = when (set.layout) {
    TextLayout.PLAIN -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        set.title?.let { Text(it, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline.semibold) }
        ExpandableText(set.text)
        set.button?.let { Box(Modifier.padding(top = 6.dp)) { ActionRow(listOf(it)) } }
    }
    TextLayout.BOX -> NoticeView(set)
    TextLayout.PAGE -> EmptyView(set.title.orEmpty(), symbol(set.icon) ?: R.drawable.ic_inbox, set.text.ifEmpty { null }) {
        set.button?.let { Box(Modifier.padding(top = 4.dp)) { ActionRow(listOf(it)) } }
    }
}

@Composable
private fun NoticeView(set: TextSet) {
    val tint = when (set.tone) {
        NoticeTone.PLAIN -> null
        NoticeTone.INFO -> palette.link
        NoticeTone.GOOD -> palette.named("positive") ?: Color(0xff34c759)
        NoticeTone.WARNING -> Color(0xffff9500)
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette, tint).padding(palette.inset(14.dp, tint != null)), Arrangement.spacedBy(12.dp)) {
        symbol(set.icon)?.let { Symbol(it, tint = tint ?: palette.link) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
            set.title?.let { Text(it, style = Fonts.subheadline.semibold) }
            Text(set.text, style = Fonts.footnote, color = if (set.title == null) palette.text else palette.muted)
            set.button?.let { button ->
                Opens(button.action) { Box(Modifier.heightIn(min = 32.dp), Alignment.CenterStart) { Text(button.title, style = Fonts.footnote.semibold, color = palette.link) } }
            }
        }
    }
}
