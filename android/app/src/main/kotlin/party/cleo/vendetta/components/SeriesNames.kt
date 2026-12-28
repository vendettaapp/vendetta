package party.cleo.vendetta.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Browser
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.ChipGroup
import party.cleo.vendetta.core.HeaderLook
import party.cleo.vendetta.core.HeaderSet
import party.cleo.vendetta.core.flagEmoji
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.bold
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

val HeaderSet.names get() = titles.sumOf { it.chips.size }
private fun HeaderSet.namesLabel() = if (names > 1) T.android.showNames(names) else null

/** Some are whole sentences, and would push everything else off the screen. */
@Composable
fun HeaderName(header: HeaderSet, style: TextStyle, open: () -> Unit, lines: Int = 4, color: Color = palette.text, shrinks: Boolean = false) {
    var isWhole by remember(header.title) { mutableStateOf(false) }
    val context = LocalContext.current
    LongPressMenu(menu = { Item(T.series.copyTitle, R.drawable.ic_content_copy) { Browser.copy(context, header.title) } }) { hold ->
        Text(
            header.title, Modifier.combinedClickable(null, null, onClickLabel = header.namesLabel(), onLongClick = hold) { if (header.names > 1) open() else isWhole = !isWhole }.semantics { heading() },
            color = color, autoSize = if (shrinks) TextAutoSize.StepBased(15.sp, style.fontSize) else null, style = style.bold, maxLines = if (isWhole) Int.MAX_VALUE else lines, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Opens all the others, as the title does, where the tracker knows them. */
// parity: series.titles
@Composable
fun OtherName(header: HeaderSet, open: () -> Unit, color: Color = palette.muted, lines: Int = if (palette.style.header == HeaderLook.FACTS) 1 else 2) {
    val subtitle = header.subtitle ?: return
    val hasFacts = palette.style.header == HeaderLook.FACTS
    Row((if (header.names > 1) Modifier.clickable(null, null, onClickLabel = header.namesLabel(), onClick = open) else Modifier).semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (hasFacts) header.flag?.let(::flagEmoji)?.let { Text(it, style = Fonts.subheadline) }
        Text(subtitle, Modifier.weight(1f, fill = false), style = Fonts.subheadline, color = color, maxLines = lines, overflow = TextOverflow.Ellipsis)
        if (header.names > 1) Symbol(R.drawable.ic_expand_more, size = 18.dp, tint = color)
    }
}

@Composable
fun AlternativeTitlesSheet(titles: List<ChipGroup>, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val context = LocalContext.current
    SheetBar(T.series.names, trailing = { BarTextButton(T.common.done, onClick = close) })
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        titles.forEach { language ->
            group(language.title) {
                language.chips.forEach { chip ->
                    row {
                        LongPressMenu(menu = { Item(T.common.copy, R.drawable.ic_content_copy) { Browser.copy(context, chip.text) } }) { hold ->
                            FormRowLayout(Modifier.combinedClickable(onLongClick = hold) {}) { Text(chip.text) }
                        }
                    }
                }
            }
        }
    }
}
