package party.cleo.vendetta.design

import androidx.annotation.DrawableRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MenuDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.showTouchIndicators

/** What an open menu can contain. A submenu takes the menu's place. */
class MenuScope(val close: () -> Unit) {
    internal var innerMenu by mutableStateOf<(@Composable MenuScope.() -> Unit)?>(null)

    @Composable
    fun Item(label: String, @DrawableRes icon: Int? = null, detail: String? = null, destructive: Boolean = false, checked: Boolean = false, enabled: Boolean = true, picture: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
        val color = if (destructive) palette.destructive else palette.text
        DropdownMenuItem(
            {
                Column {
                    Text(label, style = Fonts.subheadline, color = color)
                    if (detail != null) Text(detail, style = Fonts.caption, color = palette.muted)
                }
            },
            {
                close()
                onClick()
            },
            leadingIcon = when {
                picture != null -> picture
                icon != null -> ({ Symbol(icon, size = 20.dp, tint = color) })
                else -> null
            },
            trailingIcon = if (checked) ({ Symbol(R.drawable.ic_check, T.android.selected, size = 20.dp, tint = palette.link) }) else null,
            enabled = enabled,
        )
    }

    @Composable
    fun <T> Choices(options: List<Pair<T, String>>, selected: T?, onPick: (T) -> Unit) {
        options.forEach { (value, name) -> Item(name, checked = value == selected) { onPick(value) } }
    }

    @Composable
    fun Submenu(label: String, @DrawableRes icon: Int? = null, value: String? = null, content: @Composable MenuScope.() -> Unit) {
        DropdownMenuItem(
            {
                Column {
                    Text(label, style = Fonts.subheadline)
                    if (value != null) Text(value, style = Fonts.caption, color = palette.muted)
                }
            },
            { innerMenu = content },
            leadingIcon = icon?.let { { Symbol(it, size = 20.dp) } },
            trailingIcon = { Symbol(R.drawable.ic_chevron_right, size = 18.dp, tint = palette.muted) },
        )
    }

    @Composable
    fun Title(text: String) = Text(text, Modifier.padding(horizontal = 12.dp, vertical = 6.dp), style = Fonts.caption.semibold, color = palette.muted)

    @Composable
    fun Gap() = HorizontalLine(Modifier.padding(vertical = 4.dp))
}

/** Something that opens a menu below itself. */
@Composable
fun Menu(content: @Composable MenuScope.() -> Unit, modifier: Modifier = Modifier, button: @Composable (open: () -> Unit) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    Box(modifier) {
        button { isOpen = true }
        MenuList(isOpen, { isOpen = false }, content)
    }
}

/** The menu itself, for things that open one when they are held. */
@Composable
fun MenuList(isOpen: Boolean, onClosed: () -> Unit, content: @Composable MenuScope.() -> Unit) {
    // Most menus never open. An open one still has to fade out.
    val wasOpen = remember { booleanArrayOf(false) }
    if (isOpen) wasOpen[0] = true
    if (!wasOpen[0]) return
    val close by rememberUpdatedState(onClosed)
    DropdownMenu(isOpen, onClosed, Modifier.widthIn(min = 200.dp).showTouchIndicators(), containerColor = palette.sheet, shadowElevation = if (isEink) 0.dp else MenuDefaults.ShadowElevation, shape = RoundedCornerShape(16.dp), border = BorderStroke(if (isEink) 1.5.dp else 0.5.dp, palette.border)) {
        val scope = remember { MenuScope { close() } }
        (scope.innerMenu ?: content)(scope)
    }
}

/** Something that opens a menu when it is held. */
@Composable
fun LongPressMenu(enabled: Boolean = true, menu: @Composable MenuScope.() -> Unit, modifier: Modifier = Modifier, content: @Composable (onHold: (() -> Unit)?) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    Box(modifier) {
        content(if (enabled) ({ isOpen = true }) else null)
        MenuList(isOpen, { isOpen = false }, menu)
    }
}
