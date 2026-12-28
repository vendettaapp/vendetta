package party.cleo.vendetta.design

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.HeadingLook

/** The heading of a part of the library and other lists of the user's own, like those of pages. */
@Composable
fun ListHeading(
    title: String, count: Int? = null, modifier: Modifier = Modifier,
    /** Whether what stands below it is hidden, where a tap does that. */
    isCollapsed: Boolean = false, toggleCollapsed: (() -> Unit)? = null,
) {
    val hasStripStyle = palette.style.heading == HeadingLook.STRIP
    val space = Modifier.fillMaxWidth().then(if (hasStripStyle) Modifier.background(palette.card).heightIn(min = 34.dp).padding(vertical = 6.dp) else Modifier).padding(horizontal = Sizes.margin)
    val tap = if (toggleCollapsed == null) Modifier else Modifier.clickable(onClickLabel = if (isCollapsed) T.library.unfold else T.library.fold, onClick = toggleCollapsed)
    Row(modifier.then(tap).then(space).semantics(mergeDescendants = true) { heading() }, Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Text(title, style = palette.heading)
        if (count != null) Text("$count", style = palette.heading.digits, color = palette.muted)
        if (toggleCollapsed == null) return@Row
        Spacer(Modifier.weight(1f))
        val chevronRotation by animateFloatAsState(if (isCollapsed) -90f else 0f)
        Symbol(R.drawable.ic_expand_more, null, Modifier.rotate(chevronRotation), 20.dp, palette.muted)
    }
}

/** Above what is from one day. */
@Composable
fun DayHeading(day: String, modifier: Modifier = Modifier) = Text(day, modifier.fillMaxWidth().padding(horizontal = Sizes.margin).semantics { heading() }, style = Fonts.footnote.semibold, color = palette.muted)

/** Below a row, from where its text starts. Striped lists have none. */
@Composable
fun RowLine(start: Dp = Sizes.margin) { if (!palette.style.isStriped) HorizontalLine(Modifier.padding(start = start)) }
