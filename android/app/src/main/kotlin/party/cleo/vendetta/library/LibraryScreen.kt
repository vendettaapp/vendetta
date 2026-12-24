package party.cleo.vendetta.library

import party.cleo.vendetta.app.Texts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.HidesTabs
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.app.rememberTopList
import party.cleo.vendetta.app.site
import party.cleo.vendetta.app.title
import party.cleo.vendetta.browse.FilterSheet
import party.cleo.vendetta.components.ContinueItem
import party.cleo.vendetta.components.LayoutChoices
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.gridRows
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.rememberLook
import party.cleo.vendetta.components.series
import party.cleo.vendetta.components.shape
import party.cleo.vendetta.core.AppOptions
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.LibraryGrouping
import party.cleo.vendetta.core.LibraryShelf
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.ShelfCount
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.core.librarySorts
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Dot
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.HoldMenu
import party.cleo.vendetta.design.IconAction
import party.cleo.vendetta.design.ListHeading
import party.cleo.vendetta.design.MenuAction
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.reader.shape
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton

private class LibraryPlace(tracker: Tracker) {
    var shelf by mutableStateOf(
        tracker.tracking?.statuses?.firstOrNull { it == AppSettings.options.libraryStatus }?.let { LibraryShelf.Status(it) } ?: LibraryShelf.All,
    )
    /** Whoever left the app and comes back to a locked one is asked again. */
    var openedAt = AppLock.departures
    var query by mutableStateOf("")
    /** Set while several series are being picked. */
    var selected by mutableStateOf<Set<String>?>(null)

    fun toggle(id: String) { selected = selected?.let { if (id in it) it - id else it + id } }
}

// parity: library.shelves, library.sort, library.filters, library.search, library.menu, search.other-titles
@Composable
fun LibraryScreen(tracker: Tracker) {
    val library = app.library
    val perform = LocalPerform.current
    if (library != null && (tracker.account != null || library.entries.isNotEmpty())) return LibraryList(tracker, library)
    Screen(T.library.library, isRoot = true, leading = { TrackerButton(tracker) }, actions = { IconAction(T.library.history, R.drawable.ic_schedule) { perform.open(Place.History) } }) { padding ->
        Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) {
            EmptyView(
                T.library.yoursOn(tracker.site), R.drawable.ic_library_books,
                T.library.signInToSeeWhat,
            ) { SignInButton(tracker, T.library.signIn, Modifier.padding(top = 8.dp)) }
        }
    }
}

@Composable
private fun LibraryList(tracker: Tracker, library: LibraryModel) {
    val app = app
    val perform = LocalPerform.current
    val place = kept("library") { LibraryPlace(tracker) }
    val options = AppSettings.options
    // By their id in the filter sheet. Kept until they are changed.
    val filters = options.libraryFilters[tracker.id].orEmpty()
    // Series may have a source now, so this is also asked again whenever the screen opens.
    val view = remember(library.changes, AppSettings.changes, place.shelf, place.query, if (filters.isEmpty()) 0 else app.downloads.changes) {
        app.core.quietly { libraryView(tracker.id, place.shelf, place.query, filters) }
    } ?: return
    val shown = view.shown.mapNotNull(library.entries::get)
    val selected = place.selected
    val look = rememberLook(options.libraryCovers)
    var isFiltering by remember { mutableStateOf(false) }
    var showsStatistics by remember { mutableStateOf(false) }

    // Categories can disappear while one is open.
    LaunchedEffect(view.shelves, AppLock.departures) {
        val open = view.shelves.firstOrNull { it.shelf == place.shelf }
        if (open == null || open.isLocked && place.openedAt != AppLock.departures) place.shelf = LibraryShelf.All
    }
    val scope = rememberCoroutineScope()
    val pick = { item: ShelfCount ->
        if (!item.isLocked || item.shelf == place.shelf) place.shelf = item.shelf
        else scope.launch {
            if (!AppLock.ask(T.lock.openCategory(item.title))) return@launch
            place.openedAt = AppLock.departures
            place.shelf = item.shelf
        }
        Unit
    }
    HidesTabs(selected != null) { place.selected = null }

    val open = { entry: LibraryEntry -> if (place.selected == null) perform.series(entry.item) else place.toggle(entry.item.id) }
    val menu: @Composable MenuScope.(LibraryEntry) -> Unit = { entry -> SeriesMenu(entry.item) { place.selected = setOf(entry.item.id) } }

    Screen(
        if (selected == null) T.library.library else T.counts.selectedSeries(selected.size), isRoot = true,
        leading = {
            if (selected == null) {
                TrackerButton(tracker)
            } else {
                val ids = view.shown.toSet()
                val hasAll = selected.containsAll(ids)
                BarButton(if (hasAll) T.library.selectNone else T.library.selectAll) { place.selected = if (hasAll) emptySet() else ids }
            }
        },
        actions = {
            if (selected != null) return@Screen BarButton(T.common.done) { place.selected = null }
            IconAction(T.library.history, R.drawable.ic_schedule) { perform.open(Place.History) }
            Box {
                IconAction(T.library.filter, R.drawable.ic_filter_list) { isFiltering = true }
                if (filters.isNotEmpty()) Box(Modifier.align(Alignment.TopEnd).padding(8.dp)) { Dot(palette.primary) }
            }
            MenuAction(T.common.options, R.drawable.ic_more_vert) {
                Item(T.library.select, R.drawable.ic_check_circle, enabled = shown.isNotEmpty()) { place.selected = emptySet() }
                // parity: library.random
                Item(T.library.openAtRandom, R.drawable.ic_shuffle, enabled = shown.isNotEmpty()) { perform.series(shown.random().item) }
                Arranging(options)
                Gap()
                Item(T.library.statistics, R.drawable.ic_bar_chart) { showsStatistics = true }
            }
        },
        below = { SearchField(place.query, { place.query = it }, T.library.searchYourLibrary) },
        bottom = { if (selected != null) tracker.tracking?.let { SelectionBar(tracker, library, it, selected) { place.selected = null } } },
        refresh = { library.refresh(force = true) },
    ) { padding ->
        /** A series can be in several groups. */
        fun LazyListScope.series(entries: List<LibraryEntry>, group: String) {
            if (look.showsCovers) gridRows(entries, group, look) { entry ->
                HoldMenu(selected == null, { menu(entry) }) { hold -> LibraryCell(entry, selected?.contains(entry.item.id), hold) { open(entry) } }
            } else itemsIndexed(entries, { _, entry -> "$group ${entry.item.id}" }, { _, _ -> "row" }) { index, entry ->
                HoldMenu(selected == null, { menu(entry) }, Modifier.animateItem()) { hold -> LibraryRow(index, entry, selected?.contains(entry.item.id), hold) { open(entry) } }
            }
        }
        LazyColumn(Modifier.fillMaxSize(), rememberTopList(), contentPadding = padding + PaddingValues(bottom = 8.dp)) {
            item("shelves") {
                Shelves(view.shelves, place.shelf, { name -> AppSettings.change { it.copy(libraryViews = it.libraryViews + (tracker.id to it.libraryViews[tracker.id].orEmpty().filter { one -> one.name != name })) } }, pick)
            }
            if (tracker.account == null) item("signed out") { SignedOut(tracker) }
            else if (library.waiting > 0) item("waiting") { Waiting(library.waiting) }
            if (view.groups.isEmpty()) series(shown, "library")
            view.groups.forEachIndexed { index, group ->
                item("group ${group.title}", "heading") {
                    ListHeading(group.title, group.series.size, Modifier.padding(top = if (index == 0) 4.dp else 24.dp, bottom = if (look.showsCovers) 10.dp else 2.dp))
                }
                series(group.series.mapNotNull(library.entries::get), "group ${group.title}")
            }
            if (shown.isEmpty()) {
                if (library.isSyncing && library.entries.isEmpty()) placeholder(shape(SeriesLayout.COMPACT), "loading", look, app)
                else item("empty") {
                    val isFiltered = place.query.isNotEmpty() || filters.isNotEmpty()
                    EmptyView(
                        if (isFiltered) T.library.noMatches else T.library.nothingHereYet, R.drawable.ic_inbox,
                        if (isFiltered) T.library.tryAnotherTitleOrFilter else T.library.seriesYouTrackAppearHere, Modifier.padding(top = 60.dp),
                    )
                }
            }
            // parity: library.search-everywhere
            if (place.query.isNotEmpty() && selected == null) item("everywhere") {
                Box(Modifier.fillMaxWidth().padding(top = 20.dp), Alignment.Center) {
                    Pill(T.library.searchAll(tracker.site), icon = R.drawable.ic_search) { perform.open(Place.Search(place.query, emptyMap())) }
                }
            }
        }
    }
    if (isFiltering) FilterSheet(view.filters, filters, { new -> AppSettings.change { it.copy(libraryFilters = if (new.isEmpty()) it.libraryFilters - tracker.id else it.libraryFilters + (tracker.id to new)) } }, keep = { new, name ->
        if (app.core.attempt { keepLibraryView(tracker.id, name, new) } != null) {
            AppSettings.reload()
            place.shelf = LibraryShelf.Filtered(name)
        }
    }) { isFiltering = false }
    if (showsStatistics) StatisticsSheet(view.statistics) { showsStatistics = false }
}

/** How the library is sorted, grouped and drawn. */
@Composable
private fun MenuScope.Arranging(options: AppOptions) {
    Submenu(T.library.sortBy, R.drawable.ic_swap_vert, Texts.said(options.librarySort.label())) {
        Choices(librarySorts().map { it to Texts.said(it.label()) }, options.librarySort) { new -> AppSettings.change { it.copy(librarySort = new) } }
        Gap()
        Item(T.library.reverseOrder, checked = options.libraryReversed) { AppSettings.change { it.copy(libraryReversed = !it.libraryReversed) } }
    }
    // parity: library.groups
    Submenu(T.library.groupBy, R.drawable.ic_splitscreen, Texts.said(options.libraryGrouping.label())) {
        Choices(LibraryGrouping.entries.map { it to Texts.said(it.label()) }, options.libraryGrouping) { new -> AppSettings.change { it.copy(libraryGrouping = new) } }
    }
    Gap()
    LayoutChoices(options.libraryCovers) { new -> AppSettings.change { it.copy(libraryCovers = new) } }
}

@Composable
private fun SignedOut(tracker: Tracker) = Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Text(T.library.youreSignedOutChangesStay, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted)
    SignInButton(tracker, T.library.signIn, height = Sizes.chip)
}

/** Changes that the tracker doesn't have yet. */
@Composable
private fun Waiting(changes: Int) = Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_sync, size = 16.dp, tint = palette.muted)
    Text(T.library.changesWaiting(changes), style = Fonts.footnote, color = palette.muted)
}

@Composable
fun MenuScope.StatusChoices(options: TrackingOptions, current: TrackingStatus?, pick: (TrackingStatus) -> Unit) =
    options.statuses.forEach { Item(Texts.said(it.label()), it.symbol, checked = it == current) { pick(it) } }

@Composable
fun MenuScope.StatusMenu(entry: LibraryEntry, library: LibraryModel, options: TrackingOptions) {
    val tracking = entry.tracking
    Submenu(T.library.status, tracking.status.symbol, Texts.said(tracking.status.label())) { StatusChoices(options, tracking.status) { library.set(tracking.copy(status = it), entry.item) } }
}

@Composable
private fun Shelves(all: List<ShelfCount>, current: LibraryShelf, delete: (String) -> Unit, pick: (ShelfCount) -> Unit) {
    val lastOwn = all.indexOfLast { it.shelf is LibraryShelf.Category || it.shelf is LibraryShelf.Filtered }
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 12.dp),
        Arrangement.spacedBy(Sizes.chipGap), Alignment.CenterVertically,
    ) {
        all.forEachIndexed { index, item ->
            val on = item.shelf == current
            val own = item.shelf as? LibraryShelf.Filtered
            HoldMenu(own != null, { if (own != null) Item(T.library.deleteThisShelf, R.drawable.ic_delete, destructive = true) { delete(own.name) } }) { hold ->
                ChipBox(on, onHold = hold, onClick = { pick(item) }) {
                    Text(item.title)
                    // parity: library.hidden-categories
                    if (item.isLocked && !on) Symbol(R.drawable.ic_lock_fill, T.lock.unlock, size = 14.dp, tint = palette.muted)
                    else Text("${item.count}", style = Fonts.footnote.semibold.digits, color = if (on) palette.onChosen.copy(alpha = 0.8f) else palette.muted)
                }
            }
            // The user's own are apart from the tracker's.
            if (index == lastOwn) Box(Modifier.size(1.dp, 20.dp).background(palette.border))
        }
    }
    SelectionFeedback(current)
}
