package party.cleo.vendetta.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.edit
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.settings.AppSettings

/** Switches a screen between rows and covers. */
@Composable
fun MenuScope.LayoutChoices(showsCovers: Boolean, change: (Boolean) -> Unit) {
    Item(T.lists.list, R.drawable.ic_format_list_bulleted, checked = !showsCovers) { change(false) }
    Item(T.lists.covers, R.drawable.ic_grid_view, checked = showsCovers) { change(true) }
    if (showsCovers) ColumnsMenu()
}

/** How many covers stand next to each other, the same everywhere. */
@Composable
private fun MenuScope.ColumnsMenu() {
    val names = listOf(0u to T.lists.automatic) + (2u..6u).map { it to "$it" }
    val current = AppSettings.options.columns
    Submenu(T.lists.columns, R.drawable.ic_view_column, names.firstOrNull { it.first == current }?.second) {
        Choices(names, current) { new -> AppSettings.update { it.copy(columns = new) } }
    }
}

// parity: page.layout
@Composable
fun LayoutMenu(showsCovers: Boolean, change: (Boolean) -> Unit, more: @Composable MenuScope.() -> Unit = {}) =
    BarMenuButton(T.lists.layout, if (showsCovers) R.drawable.ic_grid_view else R.drawable.ic_format_list_bulleted) {
        LayoutChoices(showsCovers, change)
        more()
    }

/** A yes or no that this device remembers. */
@Composable
fun rememberChoice(name: String): androidx.compose.runtime.MutableState<Boolean> {
    val context = LocalContext.current
    return remember(name) {
        val preferences = context.getSharedPreferences("app", android.content.Context.MODE_PRIVATE)
        val state = mutableStateOf(preferences.getBoolean(name, false))
        object : androidx.compose.runtime.MutableState<Boolean> by state {
            override var value
                get() = state.value
                set(new) {
                    state.value = new
                    preferences.edit { putBoolean(name, new) }
                }
        }
    }
}
