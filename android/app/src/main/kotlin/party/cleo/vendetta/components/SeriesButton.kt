package party.cleo.vendetta.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SeriesOverview
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.describeError
import party.cleo.vendetta.design.Block
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.PlaceholderGroup
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.library.CategoryPicker
import party.cleo.vendetta.library.ConfirmRemoval
import party.cleo.vendetta.library.Labelled
import party.cleo.vendetta.library.StatusChoices
import party.cleo.vendetta.library.StatusMenu

/** Opens the page of a series. Holding it shows what can be done without. */
@Composable
fun SeriesButton(item: SeriesItem, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val perform = LocalActionHandler.current
    LongPressMenu(menu = { SeriesMenu(item) }) { hold -> Box(modifier.pressable(onHold = hold) { perform.series(item) }) { content() } }
}

/** What can be done with a series without opening its page. The same wherever one can be held. */
// parity: page.menu
@Composable
fun MenuScope.SeriesMenu(item: SeriesItem, /** Where a tap reads. */ openPage: (() -> Unit)? = null, /** Starts picking several, where that can be done. */ select: (() -> Unit)? = null,
    isInContinueRow: Boolean = false,
) {
    val app = app
    val library = app.library
    val options = app.tracker.tracking
    val entry = library?.entry(item.id)
    SeriesOverviewView(item)
    if (openPage != null) Item(T.library.openPage, R.drawable.ic_book, onClick = openPage) else ContinueItem(item)
    if (library != null && options != null && entry != null) {
        // parity: library.next-read
        entry.nextChapterStep()?.let { next -> Item(next.label, R.drawable.ic_check) { library.set(next.tracking, entry.item) } }
        StatusMenu(entry, library, options)
        Item(T.library.categories2, R.drawable.ic_folder) { app.itemToCategorize = entry.item }
        val isPinned = remember(library.revision) { library.isPinned(entry.item.id) }
        Item(if (isPinned) T.library.unpin else T.library.pin, if (isPinned) R.drawable.ic_keep_off else R.drawable.ic_keep) { library.setPinned(entry.item.id, !isPinned) }
        if (select != null) Item(T.library.select, R.drawable.ic_check_circle, onClick = select)
        if (isInContinueRow) Item(T.library.removeFromRow, R.drawable.ic_visibility_off) { app.setAside(item) }
        Item(T.library.remove, R.drawable.ic_delete, destructive = true) { app.itemToRemove = entry.item }
        return
    }
    if (library != null && options != null && app.tracker.account != null) {
        Submenu(T.lists.addToLibrary, R.drawable.ic_add) { StatusChoices(options, null) { library.set(Tracking(it, null, null, null), item) } }
        Gap()
    }
    HideItem(item)
}

/** What it is about, above what can be done with it. */
// parity: page.glance
@Composable
private fun MenuScope.SeriesOverviewView(item: SeriesItem) {
    // As wide as the menu's texts want to be, but no wider than is good to read.
    Column(Modifier.widthIn(max = 280.dp).padding(horizontal = 12.dp).padding(top = 6.dp, bottom = 10.dp), Arrangement.spacedBy(4.dp)) {
        SeriesSummary(item)
    }
    Gap()
}

/** The lines that say what a series is about. `reason` is why it is shown, where the item doesn't say so itself. */
@Composable
fun SeriesSummary(item: SeriesItem, reason: String? = null) {
    val app = app
    val cached = remember(item) { app.core.logErrors { seriesOverview(app.tracker.id, item) } }
    var failure by remember(item) { mutableStateOf<String?>(null) }
    // From the series' page, when the list knew too little.
    val fetched by produceState<SeriesOverview?>(null, item) {
        value = null
        if (cached?.isPartial == true) try { value = app.core.fetchSeriesOverview(app.tracker.id, item) } catch (e: CoreException) { failure = describeError(e).summary }
    }
    val known = fetched ?: cached
    val why = reason ?: known?.reason
    // The menu is small. Where it says why, there is a whole sheet.
    val (title, text) = if (reason == null) Fonts.subheadline to Fonts.caption else Fonts.headline to Fonts.footnote
    Text(item.title, style = title.semibold, maxLines = 3, overflow = TextOverflow.Ellipsis)
    if (why != null) Text(why, style = if (reason == null) Fonts.footnote.semibold else Fonts.subheadline, color = palette.link)
    known?.score?.let { Labelled(R.drawable.ic_star_fill, it, palette.star, text) }
    listOfNotNull(known?.facts, known?.genres).forEach { Text(it, style = text, color = palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    known?.description?.let { Text(it, style = text, maxLines = 6, overflow = TextOverflow.Ellipsis) }
    if (cached?.isPartial == true && fetched == null) {
        val message = failure
        if (message != null) Text(message, style = text, color = palette.muted)
        else PlaceholderGroup { Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { repeat(4) { Block(12.dp) } } }
    }
}

/** Opens what the menu of a series asks for. */
@Composable
fun SeriesMenuSheets(app: AppModel) {
    val library = app.library ?: return
    app.itemToCategorize?.let { CategoryPicker(library, listOf(it.id)) { app.itemToCategorize = null } }
    app.itemToRemove?.let { item ->
        ConfirmRemoval(T.library.removeQuestion(item.title), T.library.removeText(app.tracker.site), app.tracker.id, listOf(item.id), { app.itemToRemove = null }) { library.set(null, item) }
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
    val perform = LocalActionHandler.current
    return { app.continueReading(item) { perform.series(item) } }
}
/** Its page says best why there is nothing to read. */
fun AppModel.continueReading(item: SeriesItem, page: () -> Unit) { scope.launch { if (!continueReading(item)) page() } }

@Composable
fun MenuScope.ContinueItem(item: SeriesItem) {
    if (app.isLinked(item.id)) Item(T.lists.continueReading, R.drawable.ic_play_arrow_fill, onClick = rememberContinue(item))
}
