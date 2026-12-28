package party.cleo.vendetta.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.HeadingLook
import party.cleo.vendetta.core.MoreLook
import party.cleo.vendetta.core.Selector
import party.cleo.vendetta.core.SelectorLook
import party.cleo.vendetta.core.SelectorStyle
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.ChoiceBar
import party.cleo.vendetta.design.FirstFittingWidth
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold

// parity: page.selectors
@Composable
fun SectionHeader(model: SectionModel) {
    val section = model.section
    val look = palette.style
    val heading = section.selectors.firstOrNull { it.style == SelectorStyle.HEADING }
    val hasTitle = section.title != null || heading != null
    val isStrip = look.heading == HeadingLook.STRIP && hasTitle
    fun isWide(selector: Selector) = look.selector == SelectorLook.FOLDER || selector.options.size > 3
    // More than a few choices have a row of their own from side to side.
    val tabs = section.selectors.filter { it.style == SelectorStyle.TABS && isWide(it) }
    // The others stand at the title where they fit, or in the row after.
    val small = section.selectors.filter { it.style == SelectorStyle.MENU || (it.style == SelectorStyle.TABS && !isWide(it)) }
    Column(Modifier.fillMaxWidth().padding(bottom = Sizes.gap), Arrangement.spacedBy(10.dp)) {
        section.selectors.filter { it.style == SelectorStyle.SEARCH }.forEach { selector ->
            // Looks when the typing is done, not at every letter.
            var typed by remember(model) { mutableStateOf(model.selected[selector.id].orEmpty()) }
            val search = { model.selected += selector.id to typed.trim() }
            SearchField(typed, { typed = it; if (it.isEmpty()) search() }, selector.options.firstOrNull()?.title ?: T.page.search, onSubmit = search)
        }
        // Those that don't fit go on to the edge of the screen.
        val choices = @Composable { modifier: Modifier ->
            Row(modifier.padding(horizontal = Sizes.margin), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                small.forEach { selector ->
                    val pick = { id: String -> model.selected += selector.id to id }
                    if (selector.style == SelectorStyle.MENU) SelectorMenu(selector, model.selected[selector.id], pick)
                    else ChoiceBar(selector.options, model.selected[selector.id], look.selector, pick = pick)
                }
            }
        }
        if (hasTitle || tabs.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(if (isStrip && look.selector == SelectorLook.FOLDER) 0.dp else 10.dp)) {
            // "See all" only leaves its arrow when these stand in the same row.
            val title = @Composable { isShort: Boolean -> SectionTitle(model, heading, hasChoices = !isStrip && small.isNotEmpty(), isShort) }
            val aside = Modifier.padding(horizontal = Sizes.margin)
            if (isStrip) {
                val accent = palette.colorNamed(section.accent)
                Box(
                    Modifier.fillMaxWidth().background(palette.card).then(if (accent == null) Modifier else Modifier.background(accent.faded(0.12f)).drawBehind { drawRect(accent, size = Size(5.dp.toPx(), size.height)) })
                        .heightIn(min = 34.dp).padding(horizontal = Sizes.margin, vertical = 6.dp), Alignment.CenterStart,
                ) { title(false) }
            } else if (hasTitle && (small.isEmpty() || tabs.isNotEmpty())) Box(aside) { title(false) }
            // They go below a title that leaves them no room.
            else if (hasTitle) FirstFittingWidth({
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f).padding(start = Sizes.margin)) { title(true) }
                    choices(Modifier)
                }
            }, {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(aside) { title(false) }
                    choices(Modifier.horizontalScroll(rememberScrollState()))
                }
            })
            tabs.forEach { WideSelector(it, model) }
        }
        if (small.isNotEmpty() && (isStrip || !hasTitle || tabs.isNotEmpty())) choices(Modifier.horizontalScroll(rememberScrollState()))
        section.selectors.filter { it.style == SelectorStyle.CHIPS }.forEach { selector -> SelectorChips(selector, model) }
    }
    SelectionFeedback(model.selected)
}

/** From side to side, or scrolling where they don't fit. */
@Composable
private fun WideSelector(selector: Selector, model: SectionModel) {
    val look = palette.style.selector
    val margin = if (look == SelectorLook.FOLDER) 0.dp else Sizes.margin
    val pick = { id: String -> model.selected += selector.id to id }
    FirstFittingWidth({
        ChoiceBar(selector.options, model.selected[selector.id], look, Modifier.padding(horizontal = margin).fillMaxWidth(), isFull = true, pick = pick)
    }, {
        Box(Modifier.fillMaxWidth().then(if (look == SelectorLook.FOLDER) Modifier.background(palette.card) else Modifier).horizontalScroll(rememberScrollState()).padding(horizontal = margin)) {
            ChoiceBar(selector.options, model.selected[selector.id], look, pick = pick)
        }
    })
}

/** Holding it changes the section, where that can be done. */
@Composable
private fun SectionTitle(model: SectionModel, heading: Selector?, /** Stand in the same row. */ hasChoices: Boolean, isShort: Boolean) {
    val section = model.section
    val perform = LocalActionHandler.current
    val editing = LocalPageEditing.current
    val style = palette.heading
    val seeAll = section.seeAll
    val hasLink = seeAll != null && palette.style.more == MoreLook.LINK && !hasChoices
    LongPressMenu(editing != null, menu = { if (editing != null) SectionMenu(section, editing) }) { hold ->
        Column(Modifier.semantics { heading() }, Arrangement.spacedBy(2.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                // The link is at the end of the row.
                val share = Modifier.weight(1f, fill = hasLink)
                if (heading != null) Row(share, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    // Two or more headings, one of which counts.
                    heading.options.forEach { option ->
                        val on = option.id == model.selected[heading.id]
                        Text(
                            option.title, Modifier.semantics { selected = on }.combinedClickable(null, null, onLongClick = hold) { model.selected += heading.id to option.id },
                            style = if (on && isEink) style.copy(textDecoration = TextDecoration.Underline) else style, color = if (on) palette.text else palette.muted.faded(0.7f), maxLines = 1,
                        )
                    }
                } else Row(
                    share.then(if (seeAll != null && !hasLink) Modifier.combinedClickable(null, null, onClickLabel = T.android.showAll, onLongClick = hold) { perform(seeAll) }
                    else if (hold != null) Modifier.combinedClickable(null, null, onLongClick = hold) {} else Modifier),
                    Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
                ) {
                    val quiet = Fonts.subheadline.toSpanStyle().copy(color = palette.muted)
                    val words = buildAnnotatedString {
                        append(section.title.orEmpty())
                        section.count?.let { withStyle(quiet) { append("  $it") } }
                    }
                    Text(words, Modifier.weight(1f, fill = false), style = style, maxLines = if (isShort) 1 else 3, overflow = TextOverflow.Ellipsis)
                    if (seeAll != null && !hasLink) when (palette.style.more) {
                        MoreLook.LINK -> Symbol(R.drawable.ic_arrow_forward, size = 18.dp, tint = palette.link)
                        MoreLook.ARROW -> Symbol(R.drawable.ic_chevron_right, size = 22.dp, tint = palette.muted)
                    }
                }
                if (hasLink) Row(Modifier.clickable { perform(seeAll) }, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Text(T.page.seeAll, style = Fonts.subheadline.semibold, color = palette.link, maxLines = 1, softWrap = false)
                    Symbol(R.drawable.ic_arrow_forward, size = 16.dp, tint = palette.link)
                }
            }
            section.subtitle?.let { Text(it, style = Fonts.subheadline, color = palette.muted) }
        }
    }
}

/** The first choice is that nothing is chosen, so it has no chip. */
@Composable
private fun SelectorChips(selector: Selector, model: SectionModel) =
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin), Arrangement.spacedBy(Sizes.chipGap)) {
        selector.options.drop(1).forEach { option ->
            val on = option.id == model.selected[selector.id]
            ChipBox(on, onClick = { model.selected += selector.id to if (on) selector.options.first().id else option.id }) { Text(option.title, maxLines = 1) }
        }
    }

@Composable
private fun SelectorMenu(selector: Selector, selected: String?, pick: (String) -> Unit) {
    Menu({ Choices(selector.options.map { it.id to it.title }, selected, pick) }) { open ->
        ChipBox(onClick = open) {
            Text(selector.options.firstOrNull { it.id == selected }?.title.orEmpty())
            Symbol(R.drawable.ic_unfold_more, size = 16.dp)
        }
    }
}
