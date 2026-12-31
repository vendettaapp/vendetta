package party.cleo.vendetta.settings

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.title
import party.cleo.vendetta.core.TabBarItem
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.design.Arranged
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.FormRowLayout
import party.cleo.vendetta.design.RoundAction
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.library.symbol

private const val MAX_TABS = 5

/** Which tabs the bar at the bottom has, and in what order. */
@Composable
fun TabBarScreen(tracker: String) {
    val app = app
    val (shown, hidden) = remember(tracker, AppSettings.revision) { app.core.logErrors { tabBar(tracker) }.orEmpty() }.partition { it.isVisible }
    fun change(work: Vendetta.() -> Unit) {
        app.core.showErrors(work)
        AppSettings.reload()
    }
    fun set(tabs: List<TabBarItem>) = change { setTabBar(tracker, tabs.map { it.id }) }
    val isFull = shown.size >= MAX_TABS
    var isResetting by remember { mutableStateOf(false) }
    Screen(T.tabBar.tabBar) { padding ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(bottom = 24.dp)) {
            group(T.tabBar.inTheBar, if (shown.size == 1) T.tabBar.atLeastOneTabHasTo else if (isFull && hidden.isNotEmpty()) T.tabBar.room(MAX_TABS) else null) {
                row {
                    Arranged(shown, { it.id }, ::set) { tab, handle ->
                        FormRowLayout {
                            RoundAction(T.common.removeNamed(tab.title), R.drawable.ic_do_not_disturb_on_fill, palette.destructive, shown.size > 1) { set(shown - tab) }
                            Name(tab)
                            Symbol(R.drawable.ic_drag_handle, T.android.moveNamed(tab.title), handle.padding(10.dp), 24.dp, palette.muted)
                        }
                    }
                }
            }
            if (hidden.isNotEmpty()) group(T.common.more) {
                hidden.forEach { tab ->
                    row(hasIcon = true) {
                        FormRowLayout {
                            RoundAction(T.common.addNamed(tab.title), R.drawable.ic_add_circle_fill, Color(0xff34c759), !isFull) { set(shown + tab) }
                            Name(tab)
                        }
                    }
                }
            }
            group { row { ButtonRow(T.tabBar.resetTabBar, destructive = true) { isResetting = true } } }
        }
    }
    if (isResetting) ConfirmDialog(T.tabBar.resetTabBar, button = T.common.reset, onClosed = { isResetting = false }) { change { resetTabBar(tracker) } }
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.Name(tab: TabBarItem) {
    Symbol(symbol(tab.icon) ?: R.drawable.ic_circle, size = 22.dp)
    Text(tab.title, Modifier.weight(1f))
}
