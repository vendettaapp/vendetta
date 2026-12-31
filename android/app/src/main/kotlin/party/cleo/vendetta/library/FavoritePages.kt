package party.cleo.vendetta.library

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.plus
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.TouchIndicators
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.FavoritePage
import party.cleo.vendetta.core.FavoriteSeries
import party.cleo.vendetta.core.SeriesCover
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BarIconButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.BehindPicture
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.BottomBarButton
import party.cleo.vendetta.design.DialogSystemBars
import party.cleo.vendetta.design.EmptyView
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LongPressMenu
import party.cleo.vendetta.design.NoResults
import party.cleo.vendetta.design.Palette
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.RemoteImage
import party.cleo.vendetta.design.SelectionMark
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.Sharing
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.Themed
import party.cleo.vendetta.design.download
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.pressable
import party.cleo.vendetta.design.rememberSharing
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.series.LargeCover

/** Pages to see again, by series. They stay here, also when their source is gone. */
// parity: reader.favorite-pages
class FavoritePagesState(private val app: AppModel, private val sharing: Sharing) {
    var loadedPages by mutableStateOf<List<FavoriteSeries>?>(null)
        private set
    val all get() = loadedPages.orEmpty().flatMap { it.pages }
    var query by mutableStateOf("")
        private set
    /** The one that is large. */
    var viewedPage by mutableStateOf<FavoritePage?>(null)
    /** Set while several are being picked. */
    var selected by mutableStateOf<Set<String>?>(null)

    suspend fun load(tracker: String, query: String) {
        this.query = query
        loadedPages = app.runInBackground { logErrors { favoritePages(tracker, null, query) } }.orEmpty()
    }
    fun open(page: FavoritePage) {
        viewedPage = null
        app.scope.launch { app.open(page) }
    }
    fun remove(pages: List<FavoritePage>) {
        app.offerUndo(app.core.showErrors { removeFavoritePages(pages.map { it.id }) })
        viewedPage = null
        selected = null
        app.historyChanged()
    }
    fun share(pages: List<FavoritePage>) {
        app.scope.launch {
            failure { sharing.share(pages) { page -> page.imageUrl?.let { SharedImage(download(it), "${page.item.title} ${page.label}", page.item.title) } } }?.let { sharing.error = it }
        }
    }

    @Composable
    fun SortOptions() = BarMenuButton(T.common.options, R.drawable.ic_more_vert) { Item(T.library.select, R.drawable.ic_check_circle) { selected = emptySet() } }

    @Composable
    fun SelectionActions() {
        val picked = selected?.let { ids -> all.filter { it.id in ids } } ?: return
        BottomBar {
            BottomBarButton(T.readerButton.share, R.drawable.ic_share, picked.isNotEmpty(), Modifier.weight(1f)) { share(picked) }
            BottomBarButton(T.common.remove, R.drawable.ic_delete, picked.isNotEmpty(), Modifier.weight(1f)) { remove(picked) }
            BottomBarButton(T.common.done, R.drawable.ic_check, true, Modifier.weight(1f)) { selected = null }
        }
    }
}

private val FavoritePage.label get() = T.history.atPage(chapter = chapterName, page = page + 1u)

@Composable
fun rememberFavoritePages(tracker: Tracker, query: String): FavoritePagesState {
    val app = app
    val sharing = rememberSharing()
    val state = remember { FavoritePagesState(app, sharing) }
    LaunchedEffect(app.historyRevision, query) { state.load(tracker.id, query) }
    return state
}

@Composable
fun FavoritePagesList(state: FavoritePagesState, padding: PaddingValues) {
    val perform = LocalActionHandler.current
    val found = state.loadedPages ?: return
    if (found.isEmpty()) return Box(Modifier.padding(padding)) {
        if (state.query.isEmpty()) EmptyView(T.reader.noFavoritePages, R.drawable.ic_favorite, T.reader.holdAPageToAddIt, Modifier.padding(top = 60.dp)) else NoResults(state.query)
    }
    LazyVerticalGrid(
        GridCells.Adaptive(100.dp), Modifier.fillMaxSize(), contentPadding = padding + PaddingValues(Sizes.margin, 4.dp, Sizes.margin, 24.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        found.forEach { series ->
            item("series ${series.item.id}", { GridItemSpan(maxLineSpan) }) {
                Row(Modifier.pressable { perform.open(Place.Series(series.item.id, null)) }.heightIn(min = 40.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Text(series.item.title, Modifier.weight(1f, fill = false), style = Fonts.subheadline.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = palette.muted)
                }
            }
            items(series.pages, { it.id }) { FavoritePageCell(state, it) }
        }
    }
    state.viewedPage?.let { FavoritePagesViewer(state, it) }
}

@Composable
private fun FavoritePageCell(state: FavoritePagesState, page: FavoritePage) {
    val selected = state.selected
    LongPressMenu(enabled = selected == null, menu = {
        Item(T.reader.openChapter, R.drawable.ic_book) { state.open(page) }
        Item(T.readerButton.share, R.drawable.ic_share) { state.share(listOf(page)) }
        Gap()
        Item(T.common.remove, R.drawable.ic_delete, destructive = true) { state.remove(listOf(page)) }
    }) { hold ->
        Column(
            Modifier.combinedClickable(onLongClick = hold) { if (selected == null) state.viewedPage = page else state.selected = if (page.id in selected) selected - page.id else selected + page.id }
                .semantics(mergeDescendants = true) { contentDescription = page.label },
            Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
        ) {
            Box {
                RemoteImage(page.imageUrl, Modifier.fillMaxWidth().aspectRatio(0.7f).clip(RoundedCornerShape(6.dp)), icon = R.drawable.ic_image, isMature = page.item.mature)
                if (selected != null) SelectionMark(page.id in selected)
            }
            Text(page.chapterName, Modifier.clearAndSetSemantics {}, style = Fonts.caption, color = palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** One of them large, with the others to its sides. */
@Composable
private fun FavoritePagesViewer(state: FavoritePagesState, first: FavoritePage) {
    val pages = state.all
    val close = { state.viewedPage = null }
    Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        TouchIndicators.ShowInDialog()
        DialogSystemBars(isDark = !isEink)
        val pager = rememberPagerState(pages.indexOfFirst { it.id == first.id }.coerceAtLeast(0)) { pages.size }
        val shown = pages.getOrNull(pager.currentPage)
        Themed(Palette.plain(isDark = true)) {
            Surface(color = BehindPicture) {
                Column(Modifier.fillMaxSize().systemBarsPadding()) {
                    SheetBar(shown?.label.orEmpty(), leading = { BarIconButton(T.common.close, R.drawable.ic_close, onClick = close) }, trailing = {
                        if (shown != null) Row {
                            BarIconButton(T.readerButton.share, R.drawable.ic_share) { state.share(listOf(shown)) }
                            BarIconButton(T.common.remove, R.drawable.ic_delete) { state.remove(listOf(shown)) }
                        }
                    })
                    HorizontalPager(pager, Modifier.weight(1f), beyondViewportPageCount = 1, key = { pages[it].id }) { index ->
                        LargeCover(SeriesCover(pages[index].imageUrl.orEmpty(), null, pages[index].label), isShown = index == pager.settledPage)
                    }
                    if (shown != null) Pill(T.reader.openChapter, Modifier.fillMaxWidth().padding(horizontal = Sizes.margin, vertical = 12.dp), height = 44.dp) { state.open(shown) }
                }
            }
        }
    }
}
