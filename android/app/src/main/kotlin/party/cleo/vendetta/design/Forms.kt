package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderColors
import androidx.compose.material3.SliderDefaults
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T

/** The rows of one group in a form. */
class GroupScope {
    internal val rows = mutableListOf<Pair<Dp, @Composable () -> Unit>>()
    internal val keys = mutableListOf<String?>()
    /** The line below starts where the text does, so behind a tile or a symbol. */
    fun row(hasTile: Boolean = false, hasIcon: Boolean = false, /** Keeps the place in a list that grows at its top. */ key: String? = null, content: @Composable () -> Unit) {
        keys += key
        rows += (if (hasTile) 16.dp + Sizes.tile + Sizes.margin else if (hasIcon) 16.dp + IconSize + 12.dp else 16.dp) to content
    }
}

/** Rows on one card, between a title and a note. */
fun LazyListScope.group(title: String? = null, footer: String? = null, build: GroupScope.() -> Unit) {
    val (rows, keys) = GroupScope().apply(build).run { rows to keys }
    item(contentType = "group title") {
        if (title == null) Spacer(Modifier.height(16.dp))
        else GroupTitle(title)
    }
    items(rows.size, key = if (keys.all { it != null }) ({ keys[it].orEmpty() }) else null, contentType = { "group row" }) { index ->
        val top = if (index == 0) 16.dp else 0.dp
        val bottom = if (index == rows.lastIndex) 16.dp else 0.dp
        Column(Modifier.padding(horizontal = Sizes.margin).clip(RoundedCornerShape(top, top, bottom, bottom)).background(palette.group)) {
            val (inset, row) = rows[index]
            row()
            if (index < rows.lastIndex) HorizontalLine(Modifier.padding(start = inset))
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
fun FormRowLayout(modifier: Modifier = Modifier, enabled: Boolean = true, onHold: (() -> Unit)? = null, onClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) {
    Row(
        modifier.fillMaxWidth().then(if (onClick == null) Modifier else Modifier.combinedClickable(enabled, onLongClickLabel = onHold?.let { T.common.more }, onLongClick = onHold, onClick = onClick))
            .available(enabled, 0.4f).heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically, content = content,
    )
}

/** Something to type, behind what it is. */
@Composable
fun TextRow(label: String, text: String, hint: String, keyboard: KeyboardOptions = KeyboardOptions.Default, change: (String) -> Unit) = FormRowLayout {
    // Below its name, all of the row is there to type in.
    val isLarge = LocalDensity.current.fontScale > 1.5f
    val field = @Composable { modifier: Modifier -> Field(text, change, hint, modifier.semantics { contentDescription = label }, keyboard = keyboard, style = Fonts.body.copy(textAlign = if (isLarge) TextAlign.Start else TextAlign.End), height = 36.dp) }
    if (isLarge) Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
        Text(label)
        field(Modifier)
    } else {
        Text(label)
        field(Modifier.weight(1f))
    }
}

/** Before the name of a setting. */
@Composable
fun RowIcon(@DrawableRes icon: Int?) { if (icon != null) Symbol(icon, size = IconSize, tint = palette.link) }

private val IconSize = 22.dp

/** A white symbol on a colored tile. For rows that lead to a screen, everywhere in the app. */
// parity: app.tiles
class Tile(@DrawableRes val icon: Int, val color: Color) {
    companion object {
        val extensions get() = Tile(R.drawable.ic_extension_fill, Color(0xffff9500))
        val repositories get() = Tile(R.drawable.ic_package_2_fill, Color(0xffa2845e))
        val find get() = Tile(R.drawable.ic_search, Color(0xff007aff))
        val move get() = Tile(R.drawable.ic_swap_horiz, Color(0xff34c759))
        val languages get() = Tile(R.drawable.ic_language, Color(0xff007aff))
        val test get() = Tile(R.drawable.ic_speed, Color(0xff34c759))
        val files get() = Tile(R.drawable.ic_folder_fill, Color(0xff007aff))
        val komga get() = Tile(R.drawable.ic_library_books_fill, Color(0xff5856d6))
        val kavita get() = Tile(R.drawable.ic_library_books_fill, Color(0xff34c759))
        val add get() = Tile(R.drawable.ic_add, Color(0xff8e8e93))
        val server get() = Tile(R.drawable.ic_dns_fill, Color(0xff8e8e93))
    }
}

@Composable
fun TileView(tile: Tile, modifier: Modifier = Modifier.padding(end = Sizes.margin - Sizes.gap)) = Box(
    modifier.size(Sizes.tile).background(if (isEink) palette.text else tile.color, RoundedCornerShape(Sizes.tile * 0.24f)), Alignment.Center,
    // Small enough that wide symbols keep some room.
) { Symbol(tile.icon, size = 16.dp, tint = Color.White) }

@Composable
fun SwitchRow(
    label: String, on: Boolean, enabled: Boolean = true, detail: String? = null, tile: Tile? = null, @DrawableRes icon: Int? = null, picture: @Composable () -> Unit = {},
    onHold: (() -> Unit)? = null, afterName: @Composable () -> Unit = {}, change: (Boolean) -> Unit,
) {
    FormRowLayout(
        Modifier.semantics { toggleableState = ToggleableState(on) }.combinedClickable(enabled, role = Role.Switch, onLongClickLabel = onHold?.let { T.common.more }, onLongClick = onHold) { change(!on) }, enabled,
    ) {
        if (tile != null) TileView(tile)
        RowIcon(icon)
        picture()
        LabelValueLayout(Modifier.weight(1f), isAtEnd = true, { WithAfterName(afterName) { RowTitles(label, detail, it) } }) {
            // The row does the work, so that all of it can be tapped.
            Switch(on, null, enabled = enabled, colors = SwitchDefaults.colors(uncheckedTrackColor = palette.fill, uncheckedBorderColor = palette.muted, uncheckedThumbColor = palette.muted))
        }
    }
    SelectionFeedback(on)
}

/** A row's name, and below it a note. */
@Composable
fun RowTitles(label: String, detail: String?, modifier: Modifier = Modifier, style: TextStyle = Fonts.body) = Column(modifier, Arrangement.spacedBy(2.dp)) {
    Text(label, style = style)
    if (detail != null) Text(detail, style = Fonts.caption, color = palette.muted)
}

/** A name that wraps before what comes behind it is cut off. */
@Composable
fun WithAfterName(afterName: @Composable () -> Unit, name: @Composable (Modifier) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    name(Modifier.weight(1f, fill = false))
    afterName()
}

/** Shows the choice and opens a menu to change it. */
@Composable
fun <T> ChoiceRow(label: String, value: T, options: List<Pair<T, String>>, enabled: Boolean = true, @DrawableRes icon: Int? = null, afterName: @Composable () -> Unit = {}, change: (T) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    FormRowLayout(enabled = enabled, onClick = { isOpen = true }) {
        RowIcon(icon)
        LabelAndValue(label, options.firstOrNull { it.first == value }?.second.orEmpty(), Modifier.weight(1f), maxLines = 2, afterName = afterName)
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
    FormRowLayout(enabled = enabled, onClick = onClick) {
        if (tile != null) TileView(tile)
        RowIcon(icon)
        LabelValueLayout(Modifier.weight(1f), label = { RowTitles(label, note) }) { if (detail != null) Text(detail, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
        Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
    }
}

@Composable
fun ButtonRow(label: String, @DrawableRes icon: Int? = null, destructive: Boolean = false, enabled: Boolean = true, trailing: @Composable () -> Unit = {}, onClick: () -> Unit) {
    val color = if (destructive) palette.destructive else palette.link
    FormRowLayout(enabled = enabled, onClick = onClick) {
        if (icon != null) Symbol(icon, size = IconSize, tint = color)
        Text(label, Modifier.weight(1f), color = color)
        trailing()
    }
}

@Composable
fun ValueRow(label: String, value: String) = FormRowLayout { LabelAndValue(label, value, Modifier.weight(1f)) }

@Composable
fun LabelAndValue(label: String, value: String, modifier: Modifier, maxLines: Int = Int.MAX_VALUE, style: TextStyle = Fonts.body, afterName: @Composable () -> Unit = {}) =
    LabelValueLayout(modifier, label = { WithAfterName(afterName) { Text(label, it) } }) { Text(value, style = style, color = palette.muted, maxLines = maxLines, overflow = TextOverflow.Ellipsis) }

@Composable
fun ColorDot(color: Color) = Box(Modifier.padding(2.dp).clip(RoundedCornerShape(50)).background(color).padding(5.dp))

/** The part that is done differs from the rest by its thickness in black and white. */
@Composable
fun ValueSlider(
    value: Float, change: (Float) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, valueRange: ClosedFloatingPointRange<Float>,
    onValueChangeFinished: (() -> Unit)? = null, colors: SliderColors = SliderDefaults.colors(), touches: MutableInteractionSource = remember { MutableInteractionSource() },
) = Slider(
    value, change,
    if (!isEink) modifier else modifier.drawBehind {
        val part = (value - valueRange.start) / (valueRange.endInclusive - valueRange.start)
        val done = size.width * part
        fun line(height: Float, x: Float, width: Float) = drawRect(Color.Black, Offset(x, (size.height - height) / 2), Size(width, height))
        line(2.dp.toPx(), 0f, size.width)
        line(8.dp.toPx(), if (layoutDirection == LayoutDirection.Rtl) size.width - done else 0f, done)
    },
    enabled, valueRange, onValueChangeFinished = onValueChangeFinished,
    colors = if (!isEink) colors else SliderDefaults.colors(Color.Black, Color.Transparent, Color.Transparent, Color.Transparent, Color.Transparent),
    interactionSource = touches,
)
