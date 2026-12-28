package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlin.math.max
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.browse.GenreChoices
import party.cleo.vendetta.core.Chip
import party.cleo.vendetta.core.ChipGroup
import party.cleo.vendetta.core.ChipLayout
import party.cleo.vendetta.core.ChipSet
import party.cleo.vendetta.core.flagEmoji
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.MenuList
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.named
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.scaledWithText
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

fun LazyListScope.chips(set: ChipSet, id: String, look: ListStyle) = when (set.layout) {
    ChipLayout.ROW -> item(id, "chips row") { ComponentContent(look) { ChipRow(set.groups.flatMap { it.chips }) } }
    ChipLayout.WRAP, ChipLayout.COLUMNS -> each(set.groups, id, "chips", look, 18.dp) { _, group -> ChipGroupView(group, set.layout, set.limit?.toInt()) }
}

@Composable
private fun ChipRow(chips: List<Chip>) = Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin), Arrangement.spacedBy(Sizes.chipGap)) {
    // Without a limit their texts would get no room at all.
    chips.forEach { Box(Modifier.widthIn(max = 320.dp)) { ChipView(it) } }
}

@Composable
private fun ChipGroupView(group: ChipGroup, layout: ChipLayout, limit: Int?) {
    var isOpen by remember(group) { mutableStateOf(false) }
    // One more is not worth a button.
    val open = if (isOpen || limit == null || group.chips.size <= limit + 1) group.chips else group.chips.take(limit)
    val rest = group.chips.size - open.size
    var showsSpoilers by remember(group) { mutableStateOf(false) }
    val shown = if (showsSpoilers) open + group.spoilers else open
    Column(Modifier.fillMaxWidth().padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp)) {
        group.title?.let { SmallTitle(it) }
        when (layout) {
            ChipLayout.WRAP, ChipLayout.ROW -> FlowRow(horizontalArrangement = Arrangement.spacedBy(Sizes.chipGap), verticalArrangement = Arrangement.spacedBy(Sizes.chipGap)) {
                shown.forEach { ChipView(it) }
                if (rest > 0) MoreChips(rest) { isOpen = true }
            }
            ChipLayout.COLUMNS -> {
                shown.chunked(2).forEach { pair ->
                    Row(horizontalArrangement = Arrangement.spacedBy(Sizes.chipGap)) {
                        pair.forEach { Box(Modifier.weight(1f)) { ChipView(it, isWide = true) } }
                        if (pair.size == 1) Box(Modifier.weight(1f))
                    }
                }
                if (rest > 0) MoreChips(rest) { isOpen = true }
            }
        }
        // parity: series.spoiler-tags
        if (group.spoilers.isNotEmpty() && !showsSpoilers) Text(
            T.counts.spoilerTags(group.spoilers.size),
            Modifier.clip(palette.control).clickable { showsSpoilers = true }.heightIn(min = Sizes.chip).wrapContentHeight(),
            style = Fonts.footnote.semibold, color = palette.link,
        )
    }
}

@Composable
private fun MoreChips(number: Int, show: () -> Unit) = Box(
    Modifier.clip(palette.control).clickable(onClick = show).named(T.counts.more(number)).heightIn(min = Sizes.chip).padding(horizontal = 12.dp), Alignment.Center,
) { Text("+$number", style = Fonts.footnote.semibold, color = palette.link) }

/**
 * [isShort] shows only its picture, where many stand side by side. Holding it shows the name.
 * [isWide] fills a column, and [isSmall] is for next to a cover, where several have to fit.
 */
@Composable
fun ChipView(chip: Chip, isShort: Boolean = false, isWide: Boolean = false, isSmall: Boolean = false) {
    /** Whether its picture could not be loaded, so that only the name says what it is. */
    var isUnknown by remember(chip.image) { mutableStateOf(chip.image == null) }
    val perform = LocalActionHandler.current
    val tracker = app.tracker.id
    val action = chip.action
    val isGenre = chip.text in LocalGenres.current && tracker != null
    var isHeld by remember { mutableStateOf(false) }
    val open = action?.let { { perform(it) } }
    Box {
        val hold = if (isGenre || isShort) ({ isHeld = true }) else null
        val color = chip.accent?.let(palette::colorNamed)
        val content: @Composable RowScope.() -> Unit = {
            CompositionLocalProvider(LocalContentColor provides (color ?: palette.text)) {
                val emoji = chip.flag?.let(::flagEmoji)
                if (chip.image != null) SiteIcon(chip.image, chip.flag, chip.text.takeIf { isShort && !isUnknown }, isUnknown) { isUnknown = true }
                else if (emoji != null) Text(emoji, Modifier.clearAndSetSemantics {})
                symbol(chip.icon)?.let { Symbol(it, size = 14.dp) }
                chip.detail?.let { Text(it, fontWeight = FontWeight.Normal, color = palette.muted, maxLines = 1) }
                palette.genres[chip.text]?.let { GenreSquare(it) }
                if (!isShort || isUnknown) Text(chip.text, if (isWide) Modifier.weight(1f) else Modifier.weight(1f, fill = false), maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (!isShort) chip.count?.let { Text(it, style = LocalTextStyle.current.digits, fontWeight = FontWeight.Normal, color = palette.muted, maxLines = 1, softWrap = false) }
                val weight = chip.weight?.toInt() ?: 0
                if (weight > 1) Symbol(if (weight > 2) R.drawable.ic_keyboard_double_arrow_up else R.drawable.ic_keyboard_arrow_up, size = 16.dp, tint = palette.link)
            }
        }
        // Facts are quiet boxes; what can be opened has a line around it.
        if (isSmall) CompositionLocalProvider(LocalTextStyle provides Fonts.caption.semibold) {
            Row(
                Modifier.clip(palette.control).background(color?.faded(0.2f) ?: if (action == null) palette.fill.faded(0.7f) else Color.Transparent)
                    .then(if (open == null) Modifier else Modifier.border(1.dp, palette.border, palette.control).combinedClickable(onLongClick = hold, onClick = open))
                    .heightIn(min = 28.dp).padding(horizontal = 9.dp),
                Arrangement.spacedBy(5.dp), Alignment.CenterVertically, content = content,
            )
        } else ChipBox(onHold = hold, onClick = open, content = content)
        if (isGenre || isShort) MenuList(isHeld, { isHeld = false }) {
            if (isShort) {
                Title(chip.text)
                if (open != null) Item(T.series.open, R.drawable.ic_arrow_outward, onClick = open)
            }
            if (isGenre) GenreChoices(tracker, chip.text)
        }
    }
}

/** A site's own icon, with the flag of the language it is in. */
// parity: series.link-icons
@Composable
fun SiteIcon(image: String?, flag: String?, name: String?, isUnknown: Boolean, failed: () -> Unit) {
    val size = 20.dp.scaledWithText
    val emoji = flag?.let(::flagEmoji)
    Box(Modifier.padding(end = if (emoji == null) 0.dp else size * 0.16f).size(size)) {
        if (isUnknown) Symbol(R.drawable.ic_language, name, size = size, tint = palette.muted)
        else AsyncImage(image, name, Modifier.fillMaxSize().clip(RoundedCornerShape(size * 0.24f)), onError = { failed() })
        if (emoji != null) Box(
            Modifier.align(Alignment.BottomEnd).offset(size * 0.22f, size * 0.18f).size(size * 0.55f).clip(CircleShape).border(0.5.dp, palette.card, CircleShape).clearAndSetSemantics {},
        ) {
            // Flags are wide; a circle shows their middle, or the left of those whose stars are there.
            val side = if (flag?.uppercase() in listOf("CN", "US", "TW", "MY")) Alignment.CenterStart else Alignment.Center
            Text(emoji, Modifier.fillMaxSize().wrapContentSize(side, unbounded = true), fontSize = with(LocalDensity.current) { (size * 0.8f).toSp() }, maxLines = 1)
        }
    }
}
