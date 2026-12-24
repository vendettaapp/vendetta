package party.cleo.vendetta.design

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp

/** The first of these that has room, and the last when none has. */
@Composable
fun Fitting(vararg choices: @Composable () -> Unit, modifier: Modifier = Modifier) = Layout(choices.toList(), modifier) { all, room ->
    val fitting = all.firstOrNull { it.isNotEmpty() && it.first().maxIntrinsicWidth(room.maxHeight) <= room.maxWidth } ?: all.last()
    val placed = fitting.firstOrNull()?.measure(room.copy(minHeight = 0))
    layout(placed?.width ?: 0, placed?.height ?: 0) { placed?.place(0, 0) }
}

/** For places with a fixed width that hold words, which the user may have made larger. */
val Dp.withText @Composable get() = this * LocalDensity.current.fontScale
