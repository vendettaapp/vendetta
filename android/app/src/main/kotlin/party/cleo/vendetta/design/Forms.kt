package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R

/** The rows of one group in a form. */
class GroupScope {
    internal val rows = mutableListOf<Pair<Dp, @Composable () -> Unit>>()
    /** The line below starts where the text does, so behind a tile or a symbol. */
    fun row(hasTile: Boolean = false, hasIcon: Boolean = false, content: @Composable () -> Unit) {
        rows += (if (hasTile) 16.dp + Sizes.tile + Sizes.margin else if (hasIcon) 16.dp + IconSize + 12.dp else 16.dp) to content
    }
}

/** Rows on one card, between a title and a note. */
fun LazyListScope.group(title: String? = null, footer: String? = null, build: GroupScope.() -> Unit) {
    val rows = GroupScope().apply(build).rows
    item(contentType = "group title") {
        if (title == null) Spacer(Modifier.height(16.dp))
        else GroupTitle(title)
    }
    items(rows.size, contentType = { "group row" }) { index ->
        val top = if (index == 0) 16.dp else 0.dp
        val bottom = if (index == rows.lastIndex) 16.dp else 0.dp
        Column(Modifier.padding(horizontal = Sizes.margin).clip(RoundedCornerShape(top, top, bottom, bottom)).background(palette.group)) {
            val (inset, row) = rows[index]
            row()
            if (index < rows.lastIndex) Line(Modifier.padding(start = inset))
        }
    }
    if (footer != null) item(contentType = "group footer") {
        Text(footer, Modifier.padding(horizontal = 32.dp).padding(top = 8.dp), style = Fonts.footnote, color = palette.muted)
    }
}

@Composable
fun GroupTitle(title: String) = Text(
    title, Modifier.padding(horizontal = 32.dp).padding(top = 24.dp, bottom = 8.dp).semantics { heading() }, style = Fonts.footnote.semibold, color = palette.muted,
)

/** Every row of a form, so that they all have one size. */
@Composable
fun FormLine(modifier: Modifier = Modifier, enabled: Boolean = true, onHold: (() -> Unit)? = null, onClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) {
    Row(
        modifier.fillMaxWidth().then(if (onClick == null) Modifier else Modifier.combinedClickable(enabled, onLongClick = onHold, onClick = onClick))
            .graphicsLayer { alpha = if (enabled) 1f else 0.4f }.heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically, content = content,
    )
}

/** Before the name of a setting. */
@Composable
fun RowIcon(@DrawableRes icon: Int?) { if (icon != null) Symbol(icon, size = IconSize, tint = palette.link) }

private val IconSize = 22.dp

/** A white symbol on a coloured tile. For rows that lead to a screen, everywhere in the app. */
// parity: app.tiles
class Tile(@DrawableRes val icon: Int, val color: Color) {
    companion object {
        val extensions get() = Tile(R.drawable.ic_extension_fill, Color(0xffff9500))
        val repositories get() = Tile(R.drawable.ic_package_2_fill, Color(0xffa2845e))
        val move get() = Tile(R.drawable.ic_swap_horiz, Color(0xff34c759))
        val languages get() = Tile(R.drawable.ic_language, Color(0xff007aff))
        val files get() = Tile(R.drawable.ic_folder_fill, Color(0xff007aff))
        val komga get() = Tile(R.drawable.ic_library_books_fill, Color(0xff5856d6))
        val server get() = Tile(R.drawable.ic_dns_fill, Color(0xff8e8e93))
    }
}

@Composable
fun TileView(tile: Tile, modifier: Modifier = Modifier.padding(end = Sizes.margin - Sizes.gap)) = Box(
    modifier.size(Sizes.tile).background(tile.color, RoundedCornerShape(Sizes.tile * 0.24f)), Alignment.Center,
    // Small enough that wide symbols keep some room.
) { Symbol(tile.icon, size = 16.dp, tint = Color.White) }

@Composable
fun SwitchRow(
    label: String, on: Boolean, enabled: Boolean = true, detail: String? = null, tile: Tile? = null, @DrawableRes icon: Int? = null, picture: @Composable () -> Unit = {},
    onHold: (() -> Unit)? = null, change: (Boolean) -> Unit,
) {
    FormLine(
        Modifier.semantics { toggleableState = ToggleableState(on) }.combinedClickable(enabled, role = Role.Switch, onLongClick = onHold) { change(!on) }, enabled,
    ) {
        if (tile != null) TileView(tile)
        RowIcon(icon)
        picture()
        Titles(label, detail, Modifier.weight(1f))
        // The row does the work, so that all of it can be tapped.
        Switch(on, null, enabled = enabled, colors = SwitchDefaults.colors(uncheckedTrackColor = palette.fill, uncheckedBorderColor = palette.muted, uncheckedThumbColor = palette.muted))
    }
    SelectionFeedback(on)
}

/** A row's name, and below it a note. */
@Composable
fun Titles(label: String, detail: String?, modifier: Modifier = Modifier, style: TextStyle = Fonts.body) = Column(modifier, Arrangement.spacedBy(2.dp)) {
    Text(label, style = style)
    if (detail != null) Text(detail, style = Fonts.caption, color = palette.muted)
}

/** Shows the choice and opens a menu to change it. */
@Composable
fun <T> ChoiceRow(label: String, value: T, options: List<Pair<T, String>>, enabled: Boolean = true, @DrawableRes icon: Int? = null, change: (T) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    FormLine(enabled = enabled, onClick = { isOpen = true }) {
        RowIcon(icon)
        LabelAndValue(label, options.firstOrNull { it.first == value }?.second.orEmpty(), Modifier.weight(1f), maxLines = 2)
        // The menu opens below the choice, not below the name.
        Box {
            Symbol(R.drawable.ic_unfold_more, size = 18.dp, tint = palette.muted)
            MenuList(isOpen, { isOpen = false }) { Choices(options, value, change) }
        }
    }
    SelectionFeedback(value)
}

@Composable
fun LinkRow(label: String, tile: Tile? = null, @DrawableRes icon: Int? = null, detail: String? = null, note: String? = null, enabled: Boolean = true, onClick: () -> Unit) {
    FormLine(enabled = enabled, onClick = onClick) {
        if (tile != null) TileView(tile)
        RowIcon(icon)
        Titles(label, note, Modifier.weight(1f))
        if (detail != null) Text(detail, color = palette.muted, maxLines = 1)
        Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
    }
}

@Composable
fun ButtonRow(label: String, @DrawableRes icon: Int? = null, destructive: Boolean = false, enabled: Boolean = true, trailing: @Composable () -> Unit = {}, onClick: () -> Unit) {
    val color = if (destructive) palette.destructive else palette.link
    FormLine(enabled = enabled, onClick = onClick) {
        if (icon != null) Symbol(icon, size = IconSize, tint = color)
        Text(label, Modifier.weight(1f), color = color)
        trailing()
    }
}

@Composable
fun ValueRow(label: String, value: String) = FormLine { LabelAndValue(label, value, Modifier.weight(1f)) }

/** When both are long, the value gets what it needs, but no more than half. */
@Composable
private fun LabelAndValue(label: String, value: String, modifier: Modifier, maxLines: Int = Int.MAX_VALUE) = Layout({
    Text(label)
    Text(value, color = palette.muted, textAlign = TextAlign.End, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
}, modifier) { (name, shown), room ->
    val width = room.maxWidth
    val gap = 12.dp.roundToPx()
    val most = maxOf((width - gap) / 2, width - gap - name.maxIntrinsicWidth(room.maxHeight)).coerceAtLeast(0)
    val right = shown.measure(Constraints(maxWidth = most, maxHeight = room.maxHeight))
    val left = name.measure(Constraints(maxWidth = (width - gap - right.width).coerceAtLeast(0), maxHeight = room.maxHeight))
    val height = maxOf(left.height, right.height, room.minHeight)
    layout(width, height) {
        left.placeRelative(0, (height - left.height) / 2)
        right.placeRelative(width - right.width, (height - right.height) / 2)
    }
}

@Composable
fun Dot(color: Color = palette.destructive) = Box(Modifier.padding(2.dp).clip(RoundedCornerShape(50)).background(color).padding(5.dp))
