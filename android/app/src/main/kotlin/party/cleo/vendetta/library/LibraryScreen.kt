package party.cleo.vendetta.library

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.HideTabs
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.kept
import party.cleo.vendetta.app.log
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.rememberScrollToTopListState
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.app.site
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.app.title
import party.cleo.vendetta.browse.FilterSheet
import party.cleo.vendetta.components.LayoutChoices
import party.cleo.vendetta.components.SeriesMenu
import party.cleo.vendetta.components.continueReading
import party.cleo.vendetta.components.gridRows
import party.cleo.vendetta.components.placeholder
import party.cleo.vendetta.components.placeholderShape
import party.cleo.vendetta.components.rememberListStyle
import party.cleo.vendetta.components.rows
import party.cleo.vendetta.components.series
import party.cleo.vendetta.core.AppOptions
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.LibraryEntry
import party.cleo.vendetta.core.LibraryGrouping
import party.cleo.vendetta.core.LibraryPriority
import party.cleo.vendetta.core.LibraryShelf
import party.cleo.vendetta.core.LibrarySort
import party.cleo.vendetta.core.LibraryTap
import party.cleo.vendetta.core.LibraryView
import party.cleo.vendetta.core.SendProgress
import party.cleo.vendetta.core.SeriesLayout
import party.cleo.vendetta.core.ShelfCount
import party.cleo.vendetta.core.ShelfOrder
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.core.Vendetta
import party.cleo.vendetta.core.librarySorts
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.ChipBox
import party.cleo.vendetta.design.ColorDot
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.ListHeading
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.TextPromptDialog
import party.cleo.vendetta.design.digits
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.settings.AppLock
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.TrackerButton
import party.cleo.vendetta.settings.toggled

private class LibraryScreenState(tracker: Tracker, core: Vendetta) {
    var shelf by mutableStateOf(core.logErrors { libraryStart(tracker.id) } ?: LibraryShelf.All)
    /** What the core made of the library for this shelf. */
    var view by mutableStateOf<LibraryView?>(null)
    var problem by mutableStateOf<CoreException?>(null)
    /** The count when this shelf was opened. A locked shelf asks again after the user has left the app. */
    var departureCount = AppLock.departureCount
    var query by mutableStateOf("")
    /** Set while several series are being picked. */
    var selected by mutableStateOf<Set<String>?>(null)

    fun toggle(id: String) { selected = selected?.let { if (id in it) it - id else it + id } }
}

// parity: library.shelves, library.sort, library.filters, library.search, library.menu, search.other-titles
@Composable
fun LibraryScreen(tracker: Tracker) {
    val library = app.library
    val perform = LocalActionHandler.current
    if (library != null && (tracker.account != null || library.entries.isNotEmpty() || !library.isLoaded || library.loadError != null)) return LibraryList(tracker, library)
    Screen(T.library.library, isRoot = true, leading = { TrackerButton(tracker) }, actions = {
        BarIconButton(T.library.newChapters, R.drawable.ic_calendar_month) { perform.open(Place.Releases) }
        BarIconButton(T.library.history, R.drawable.ic_schedule) { perform.open(Place.History) }
    }) { padding ->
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
    val perform = LocalActionHandler.current
    val place = kept("library") { LibraryScreenState(tracker, app.core) }
    val options = AppSettings.options
    // By their id in the filter sheet. Kept until they are changed.
    val filters = options.libraryFilters[tracker.id].orEmpty()
    var visit by remember { mutableStateOf(library.startVisit()) }
    // Series may have a source now, so this is also asked again whenever the screen opens.
    LaunchedEffect(library.revision, AppSettings.revision, place.shelf, place.query, if (filters.isEmpty()) 0 else app.downloads.revision, visit, app.historyRevision) {
        val (shelf, query, edits) = Triple(place.shelf, place.query, library.userEditCount)
        place.problem = failure { place.view = app.runInBackground { libraryView(tracker.id, shelf, query, filters, visit, edits) } }?.also { it.log() }
    }
    // There is nothing to search, filter or sort yet.
    val isEmpty = library.entries.isEmpty()
    val problem = library.loadError.takeIf { isEmpty } ?: place.problem.takeIf { place.view == null }
    val view = place.view
    // An empty library would say that everything is gone.
    if (problem != null || view == null || !library.isLoaded) return Screen(T.library.library, isRoot = true, leading = { TrackerButton(tracker) }) { padding ->
        if (problem != null) Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) { ErrorView(problem) { library.reload() } }
    }
    val shown = remember(view, library.entries) { view.seriesIds.mapNotNull(library.entries::get) }
    val pinned = remember(view) { view.pinnedIds.toSet() }
    val selected = place.selected
    val look = rememberListStyle(options.showsLibraryCovers)
    var isFiltering by remember { mutableStateOf(false) }
    var showsStatistics by remember { mutableStateOf(false) }
    var isSuggesting by remember { mutableStateOf(false) }
    var showsGone by remember { mutableStateOf(false) }
    var isArranging by remember { mutableStateOf(false) }

    // Categories can disappear while one is open.
    LaunchedEffect(view.shelves, AppLock.departureCount) {
        val open = view.shelves.firstOrNull { it.shelf == place.shelf }
        if (open == null || open.isLocked && place.departureCount != AppLock.departureCount) place.shelf = LibraryShelf.All
    }
    val scope = rememberCoroutineScope()
    val pick = { item: ShelfCount ->
        if (!item.isLocked || item.shelf == place.shelf) place.shelf = item.shelf
        else scope.launch {
            if (!AppLock.authenticate(T.lock.openCategory(item.title))) return@launch
            place.departureCount = AppLock.departureCount
            place.shelf = item.shelf
        }
        Unit
    }
    HideTabs(selected != null) { place.selected = null }

    // parity: library.tap
    val reads = { entry: LibraryEntry -> options.libraryTap == LibraryTap.READING && app.isLinked(entry.item.id) }
    val open = { entry: LibraryEntry ->
        val page = { perform.series(entry.item) }
        if (place.selected != null) place.toggle(entry.item.id) else if (reads(entry)) app.continueReading(entry.item, page) else page()
    }
    val menu: @Composable MenuScope.(LibraryEntry) -> Unit = { entry -> SeriesMenu(entry.item, if (reads(entry)) ({ perform.series(entry.item) }) else null, { place.selected = setOf(entry.item.id) }) }

    Screen(
        if (selected == null) T.library.library else T.counts.selectedSeries(selected.size), isRoot = true, isFull = true,
        leading = {
            if (selected == null) {
                TrackerButton(tracker)
            } else {
                val ids = view.visibleIds.toSet()
                val hasAll = selected.containsAll(ids)
                BarTextButton(if (hasAll) T.library.selectNone else T.library.selectAll) { place.selected = if (hasAll) emptySet() else ids }
            }
        },
        actions = {
            if (selected != null) return@Screen BarTextButton(T.common.done) { place.selected = null }
            BarIconButton(T.library.newChapters, R.drawable.ic_calendar_month) { perform.open(Place.Releases) }
            BarIconButton(T.library.history, R.drawable.ic_schedule) { perform.open(Place.History) }
            if (isEmpty) return@Screen
            Box {
                BarIconButton(T.library.filter, R.drawable.ic_filter_list, modifier = if (filters.isEmpty()) Modifier else Modifier.semantics { stateDescription = T.library.filtersAreOn }) { isFiltering = true }
                if (filters.isNotEmpty()) Box(Modifier.align(Alignment.TopEnd).padding(8.dp)) { ColorDot(palette.primary) }
            }
            BarMenuButton(T.common.options, R.drawable.ic_more_vert) {
                Item(T.library.select, R.drawable.ic_check_circle, enabled = shown.isNotEmpty()) { place.selected = emptySet() }
                Item(T.library.suggestSomething, R.drawable.ic_shuffle, enabled = shown.isNotEmpty()) { isSuggesting = true }
                SortMenu(options, view.order, place.shelf != LibraryShelf.All, { isArranging = true }) { new ->
                    val shelf = place.shelf
                    // Switching to manual order writes a position for every series, which takes a while in a large library.
                    app.scope.launch {
                        failure {
                            app.runInBackground { setLibraryOrder(tracker.id, shelf, new) }
                            AppSettings.reload()
                        }?.tell()
                    }
                }
                Gap()
                Item(T.library.statistics, R.drawable.ic_bar_chart) { showsStatistics = true }
                Item(T.tidying.title, R.drawable.ic_wand_stars) { perform.open(Place.Own { TidyingScreen(tracker, library) }) }
                if (app.linkedTrackers(tracker).isNotEmpty()) Item(T.trackers.compare, R.drawable.ic_swap_horiz) { perform.open(Place.Own { CompareTrackersScreen(tracker) }) }
            }
        },
        below = if (isEmpty) null else ({ SearchField(place.query, { place.query = it }, T.library.searchYourLibrary) }),
        bottom = { if (selected != null) tracker.tracking?.let { SelectionBar(tracker, library, it, selected) { place.selected = null } } },
        refresh = {
            library.refresh(force = true)
            visit = library.startVisit()
        },
    ) { padding ->
        /** A series can be in several groups. */
        fun LazyListScope.series(entries: List<LibraryEntry>, group: String) {
            if (look.showsCovers) gridRows(entries, group, look) { entry ->
                LongPressMenu(selected == null, { menu(entry) }) { hold -> LibraryCell(entry, entry.item.id in pinned, selected?.contains(entry.item.id), hold) { open(entry) } }
            } else rows(entries, group, "row", look, { it.item.id }) { _, row, entry ->
                LongPressMenu(selected == null, { menu(entry) }, Modifier.animateItem()) { hold -> LibraryRow(row, entry, entry.item.id in pinned, selected?.contains(entry.item.id), hold) { open(entry) } }
            }
        }
        LazyColumn(Modifier.fillMaxSize(), rememberScrollToTopListState(), contentPadding = padding + PaddingValues(bottom = 8.dp)) {
            if (!isEmpty) item("shelves") {
                ShelfPicker(tracker, view.shelves, place.shelf, { perform.open(Place.Own { CategoriesScreen(library) }) }, { place.shelf = it }, pick)
            }
            if (tracker.account == null) item("signed out") { SignedOut(tracker) }
            else if (library.pendingChangeCount > 0) item("waiting") {
                LaunchedEffect(library) { library.watchPendingChanges() }
                PendingChangesNotice(library.pendingChangeCount, library.sendProgress) { perform.open(Place.Own { PendingChangesScreen(tracker, library) }) }
            }
            if (library.refreshProblems.isNotEmpty() && selected == null) item("problems") {
                Problems(library.refreshProblems.sumOf { it.series.size }) { perform.open(Place.Own { RefreshProblemsScreen(library) }) }
            }
            // parity: library.gone
            if (library.removedSeries.isNotEmpty() && selected == null) item("gone") { RemovedSeriesNotice(library.removedSeries.size) { showsGone = true } }
            if (view.continueReading.isNotEmpty() && selected == null) {
                item("continue") { ContinueRow(view.continueReading) }
                if (view.groups.isEmpty()) item("all", "heading") { ListHeading(T.reader.allSeries, modifier = Modifier.padding(bottom = if (look.showsCovers) 10.dp else 2.dp)) }
            }
            if (view.groups.isEmpty()) series(shown, "library")
            view.groups.forEachIndexed { index, group ->
                item("group ${group.title}", "heading") {
                    val space = Modifier.padding(top = if (index == 0) 4.dp else 24.dp, bottom = if (look.showsCovers && !group.isCollapsed) 10.dp else 2.dp)
                    ListHeading(group.title, group.seriesIds.size, space, group.isCollapsed) { AppSettings.update { it.copy(collapsedGroups = it.collapsedGroups.toggled(group.title)) } }
                }
                if (!group.isCollapsed) series(group.seriesIds.mapNotNull(library.entries::get), "group ${group.title}")
            }
            if (shown.isEmpty()) {
                if (library.isSyncing && isEmpty) placeholder(placeholderShape(SeriesLayout.COMPACT), "loading", look, app)
                else item("empty") {
                    val isFiltered = !isEmpty && (place.query.isNotEmpty() || filters.isNotEmpty())
                    EmptyView(
                        if (isFiltered) T.library.noMatches else T.library.nothingHereYet, R.drawable.ic_inbox,
                        if (isFiltered) T.library.tryAnotherTitleOrFilter else T.library.seriesYouTrackAppearHere, Modifier.padding(top = 60.dp),
                    ) {
                        if (isEmpty) Pill(T.search.search, Modifier.padding(top = 4.dp), R.drawable.ic_search) {
                            app.requestedQuery = ""
                            app.requestedTab = TabContent.Search
                        } else if (filters.isNotEmpty() && place.query.isEmpty()) Pill(T.search.removeFilters, Modifier.padding(top = 4.dp)) { AppSettings.update { it.copy(libraryFilters = it.libraryFilters - tracker.id) } }
                    }
                }
            }
            // parity: library.search-everywhere
            if (place.query.isNotEmpty() && !isEmpty && selected == null) item("everywhere") {
                Column(Modifier.fillMaxWidth().padding(top = 20.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                    if (view.otherMatchCount > 0u) Pill(T.library.moreElsewhere(view.otherMatchCount.toInt()), icon = R.drawable.ic_library_books) {
                        place.shelf = LibraryShelf.All
                        AppSettings.update { it.copy(libraryFilters = it.libraryFilters - tracker.id) }
                    }
                    Pill(T.library.searchAll(tracker.site), icon = R.drawable.ic_search) { perform.open(Place.Search(place.query, emptyMap())) }
                }
            }
        }
    }
    val filterBy = { new: Map<String, FilterValue> -> AppSettings.update { it.copy(libraryFilters = if (new.isEmpty()) it.libraryFilters - tracker.id else it.libraryFilters + (tracker.id to new)) } }
    if (isFiltering) FilterSheet(view.filters, filters, filterBy, saveFilter = { new, name ->
        if (app.core.showErrors { saveLibraryFilter(tracker.id, name, new) } != null) {
            AppSettings.reload()
            place.shelf = LibraryShelf.SavedFilter(name)
        }
    }, count = { new ->
        val (shelf, query) = place.shelf to place.query
        app.runInBackground { logErrors { libraryCount(tracker.id, shelf, query, new) } }?.toInt()
    }) { isFiltering = false }
    if (isSuggesting) SuggestionSheet(tracker.id, shown.map { it.item.id }, { isSuggesting = false }) { perform.series(it) }
    if (showsStatistics) LibraryStatisticsSheet(view.statistics, { count ->
        place.shelf = count.shelf
        filterBy(count.filters)
    }) { showsStatistics = false }
    if (showsGone) RemovedSeriesSheet(tracker, library) { showsGone = false }
    if (isArranging) ReorderSheet(library, view.order.isReversed, shown.map { it.item }.filter { it.id !in pinned }) {
        isArranging = false
        visit = library.startVisit()
    }
}

/** How the library is sorted, grouped and drawn. */
@Composable
private fun MenuScope.SortMenu(options: AppOptions, order: ShelfOrder, hasOwn: Boolean, arrange: () -> Unit, sort: (ShelfOrder) -> Unit) {
    // parity: library.shelf-order, library.own-order
    Submenu(T.library.sortBy, R.drawable.ic_swap_vert, Texts.observed(order.sort.label())) {
        Choices(librarySorts().map { it to Texts.observed(it.label()) }, order.sort) { sort(order.copy(sort = it)) }
        Gap()
        if (order.sort == LibrarySort.MANUAL) Item(T.library.arrange, R.drawable.ic_drag_handle, onClick = arrange)
        Item(T.library.reverseOrder, checked = order.isReversed) { sort(order.copy(isReversed = !order.isReversed)) }
        if (hasOwn) Item(T.library.onlyThisShelf, checked = order.isCustom) { sort(order.copy(isCustom = !order.isCustom)) }
        // parity: library.first
        if (order.sort != LibrarySort.MANUAL) Submenu(T.library.alwaysFirst, value = Texts.observed(options.libraryPriority.label())) {
            Choices(LibraryPriority.entries.map { it to Texts.observed(it.label()) }, options.libraryPriority) { new -> AppSettings.update { it.copy(libraryPriority = new) } }
        }
    }
    // parity: library.groups
    Submenu(T.library.groupBy, R.drawable.ic_splitscreen, Texts.observed(options.libraryGrouping.label())) {
        Choices(LibraryGrouping.entries.map { it to Texts.observed(it.label()) }, options.libraryGrouping) { new -> AppSettings.update { it.copy(libraryGrouping = new) } }
    }
    Gap()
    LayoutChoices(options.showsLibraryCovers) { new -> AppSettings.update { it.copy(showsLibraryCovers = new) } }
}

@Composable
private fun SignedOut(tracker: Tracker) = Row(Modifier.padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Text(T.library.youreSignedOutChangesStay, Modifier.weight(1f), style = Fonts.footnote, color = palette.muted)
    SignInButton(tracker, T.library.signIn, height = Sizes.chip)
}

/** Series that the tracker lost. */
@Composable
private fun RemovedSeriesNotice(count: Int, open: () -> Unit) = Row(Modifier.clickable(onClick = open).padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_help, size = 16.dp, tint = palette.muted)
    Text(T.library.gone(count), style = Fonts.footnote, color = palette.muted)
    Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
}

/** Series whose sources didn't answer. */
@Composable
private fun Problems(count: Int, open: () -> Unit) = Row(Modifier.clickable(role = Role.Button, onClick = open).padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_error, size = 16.dp, tint = palette.muted)
    Text(T.library.notRefreshed(count), style = Fonts.footnote, color = palette.muted)
    Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
}

/** Changes that the tracker doesn't have yet. */
@Composable
private fun PendingChangesNotice(changes: Int, progress: SendProgress?, open: () -> Unit) = Column(Modifier.clickable(role = Role.Button, onClick = open).padding(horizontal = Sizes.margin).padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
    progress?.let { SendProgressBar(it) }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Symbol(R.drawable.ic_sync, size = 16.dp, tint = palette.muted)
        Text(T.library.changesWaiting(changes), style = Fonts.footnote, color = palette.muted)
        Symbol(R.drawable.ic_chevron_right, size = 16.dp, tint = palette.muted)
    }
}

@Composable
fun MenuScope.StatusChoices(options: TrackingOptions, current: TrackingStatus?, pick: (TrackingStatus) -> Unit) =
    options.statuses.forEach { Item(Texts.observed(it.label()), it.symbol, checked = it == current) { pick(it) } }

@Composable
fun MenuScope.StatusMenu(entry: LibraryEntry, library: LibraryModel, options: TrackingOptions) {
    val tracking = entry.tracking
    Submenu(T.library.status, tracking.status.symbol, Texts.observed(tracking.status.label())) { StatusChoices(options, tracking.status) { library.set(tracking.withStatus(it, entry.item), entry.item) } }
}

/** A chosen one, with a part of its neighbors that shows that there is more. */
@Composable
private fun Modifier.scrollsIntoView(isOn: Boolean): Modifier {
    val place = remember { BringIntoViewRequester() }
    var width by remember { mutableIntStateOf(0) }
    val margin = with(LocalDensity.current) { 48.dp.toPx() }
    LaunchedEffect(isOn, width > 0) { if (isOn && width > 0) place.bringIntoView(Rect(-margin, 0f, width + margin, 1f)) }
    return bringIntoViewRequester(place).onSizeChanged { width = it.width }
}

@Composable
private fun ShelfPicker(tracker: Tracker, all: List<ShelfCount>, current: LibraryShelf, edit: () -> Unit, open: (LibraryShelf) -> Unit, pick: (ShelfCount) -> Unit) {
    val app = app
    var renamed by remember { mutableStateOf<String?>(null) }
    fun change(work: Vendetta.() -> Unit) {
        app.core.showErrors(work)
        AppSettings.reload()
    }
    val lastOwn = all.indexOfLast { it.shelf is LibraryShelf.Category || it.shelf is LibraryShelf.SavedFilter }
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Sizes.margin).padding(top = 4.dp, bottom = 12.dp),
        Arrangement.spacedBy(Sizes.chipGap), Alignment.CenterVertically,
    ) {
        all.forEachIndexed { index, item ->
            val on = item.shelf == current
            val own = item.shelf as? LibraryShelf.SavedFilter
            LongPressMenu(menu = {
                // parity: library.shelf-choice
                Item(T.library.editShelves, R.drawable.ic_tune, onClick = edit)
                if (own != null) {
                    Item(T.library.renameThisShelf, R.drawable.ic_edit) { renamed = own.name }
                    Item(T.library.deleteThisShelf, R.drawable.ic_delete, destructive = true) { change { removeLibraryFilter(tracker.id, own.name) } }
                }
            }, modifier = Modifier.scrollsIntoView(on)) { hold ->
                ChipBox(on, onHold = hold, onClick = { pick(item) }) {
                    Text(item.title)
                    // parity: library.hidden-categories
                    if (item.isLocked && !on) Symbol(R.drawable.ic_lock_fill, T.lock.unlock, size = 14.dp, tint = palette.muted)
                    else Text("${item.count}", style = Fonts.footnote.semibold.digits, color = if (on) palette.onSelected.faded(0.8f) else palette.muted)
                }
            }
            // The user's own are apart from the tracker's.
            if (index == lastOwn) Box(Modifier.size(1.dp, 20.dp).background(palette.border))
        }
    }
    SelectionFeedback(current)
    renamed?.let { old ->
        TextPromptDialog(T.library.renameThisShelf, button = T.common.save, initial = old, placeholder = T.categories.name, onClosed = { renamed = null }) { entered ->
            val new = entered.trim()
            change { renameLibraryFilter(tracker.id, old, new) }
            if (current == LibraryShelf.SavedFilter(old)) open(LibraryShelf.SavedFilter(new))
        }
    }
}
