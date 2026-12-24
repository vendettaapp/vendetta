package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.site
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.library.CategoryPicker
import party.cleo.vendetta.library.StatusChoices
import party.cleo.vendetta.library.StatusMenu

/** Opens the page of a series. Holding it shows what can be done without. */
@Composable
fun SeriesButton(item: SeriesItem, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val perform = LocalPerform.current
    HoldMenu(menu = { SeriesMenu(item) }) { hold -> Box(modifier.pressable(onHold = hold) { perform.series(item) }) { content() } }
}

/** What can be done with a series without opening its page. The same wherever one can be held. */
// parity: page.menu
@Composable
fun MenuScope.SeriesMenu(item: SeriesItem, /** Starts picking several, where that can be done. */ select: (() -> Unit)? = null) {
    val app = app
    val library = app.library
    val options = app.tracker.tracking
    val entry = library?.entry(item.id)
    ContinueItem(item)
    if (library != null && options != null && entry != null) {
        StatusMenu(entry, library, options)
        Item(T.library.categories2, R.drawable.ic_folder) { app.categorizing = entry.item }
        if (select != null) Item(T.library.select, R.drawable.ic_check_circle, onClick = select)
        Item(T.library.remove, R.drawable.ic_delete, destructive = true) { app.removing = entry.item }
        return
    }
    if (library != null && options != null && app.tracker.account != null) {
        Submenu(T.lists.addToLibrary, R.drawable.ic_add) { StatusChoices(options, null) { library.set(Tracking(it, null, null, null), item) } }
        Gap()
    }
    HideItem(item)
}

/** Opens what the menu of a series asks for. */
@Composable
fun SeriesMenuSheets(app: AppModel) {
    val library = app.library ?: return
    app.categorizing?.let { CategoryPicker(library, listOf(it.id)) { app.categorizing = null } }
    app.removing?.let { item ->
        Confirm(T.library.removeQuestion(item.title), T.library.removeText(app.tracker.site), T.common.remove, onClosed = { app.removing = null }) { library.set(null, item) }
    }
}

/** Keeps a series out of lists and search. The library's settings bring it back. */
// parity: series.hide
@Composable
fun MenuScope.HideItem(item: SeriesItem, done: () -> Unit = {}) {
    val app = app
    Item(T.lists.hideThisSeries, R.drawable.ic_block) {
        app.hide(item)
        done()
    }
}

/** Opens the reader where it was left. */
@Composable
fun rememberContinue(item: SeriesItem): () -> Unit {
    val app = app
    val perform = LocalPerform.current
    // Its page says best why there is nothing to read.
    return { app.scope.launch { if (!app.continueReading(item)) perform.series(item) } }
}

@Composable
fun MenuScope.ContinueItem(item: SeriesItem) {
    if (app.isLinked(item.id)) Item(T.lists.continueReading, R.drawable.ic_play_arrow_fill, onClick = rememberContinue(item))
}
