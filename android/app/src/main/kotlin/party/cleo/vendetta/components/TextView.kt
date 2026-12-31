package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.core.NoticeTone
import party.cleo.vendetta.core.TextLayout
import party.cleo.vendetta.core.TextSet
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.orBlack
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.panel
import party.cleo.vendetta.design.readable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.Labelled
import party.cleo.vendetta.library.symbol

@Composable
fun TextView(set: TextSet) = when (set.layout) {
    TextLayout.PLAIN -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        set.title?.let { Text(it, Modifier.padding(horizontal = Sizes.margin), style = Fonts.subheadline.semibold) }
        ExpandableText(set.text)
        set.button?.let { Box(Modifier.padding(top = 6.dp)) { ActionRow(listOf(it), Alignment.Start) } }
    }
    TextLayout.BOX -> NoticeView(set)
    TextLayout.INTRO -> IntroView(set)
    TextLayout.PAGE -> EmptyView(set.title.orEmpty(), symbol(set.icon) ?: R.drawable.ic_inbox, set.text.ifEmpty { null }) {
        set.button?.let { Box(Modifier.padding(top = 4.dp)) { ActionRow(listOf(it)) } }
    }
}

/** What a page is about. */
@Composable
private fun IntroView(set: TextSet) = Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette).padding(vertical = Sizes.margin), Arrangement.spacedBy(14.dp)) {
    Row(Modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(14.dp)) {
        set.image?.let { RemoteImage(it, Modifier.size(96.dp).clip(RoundedCornerShape(palette.cornerRadius)), isMature = set.mature) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) {
            set.title?.let { Text(it, Modifier.semantics { heading() }, style = Fonts.title3.bold, maxLines = 3, overflow = TextOverflow.Ellipsis) }
            set.by.forEach { person ->
                ActionLink(person.action) { Labelled(R.drawable.ic_person_fill, person.text, if (person.action == null) palette.muted else palette.link, Fonts.subheadline.semibold) }
            }
            val facts = listOfNotNull(set.note, set.updatedAt?.let(Dates::age)).joinToString(" · ")
            if (facts.isNotEmpty()) Text(facts, style = Fonts.footnote, color = palette.muted)
        }
    }
    if (set.text.isNotEmpty()) ExpandableText(set.text)
    if (set.buttons.isNotEmpty()) ActionRow(set.buttons, Alignment.Start)
}

@Composable
private fun NoticeView(set: TextSet) {
    val tint = when (set.tone) {
        NoticeTone.PLAIN -> null
        NoticeTone.INFO -> palette.link
        NoticeTone.GOOD -> palette.colorNamed("positive") ?: Color(0xff34c759).orBlack()
        NoticeTone.WARNING -> Color(0xffff9500).orBlack()
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin).panel(palette, tint).padding(palette.inset(14.dp, tint != null)), Arrangement.spacedBy(12.dp)) {
        symbol(set.icon)?.let { Symbol(it, tint = tint ?: palette.link) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
            set.title?.let { Text(it, style = Fonts.subheadline.semibold) }
            Text(set.text, Modifier.readable(), style = Fonts.footnote, color = if (set.title == null) palette.text else palette.muted)
            set.button?.let { button ->
                ActionLink(button.action) { Box(Modifier.heightIn(min = 32.dp), Alignment.CenterStart) { Text(button.title, style = Fonts.footnote.semibold, color = palette.link) } }
            }
        }
    }
}
