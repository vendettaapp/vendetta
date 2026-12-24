package party.cleo.vendetta.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationItemIconPosition
import androidx.compose.material3.Scaffold
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.ShortNavigationBarItemDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import party.cleo.vendetta.R
import party.cleo.vendetta.browse.PageScreen
import party.cleo.vendetta.browse.ResultsScreen
import party.cleo.vendetta.browse.SearchScreen
import party.cleo.vendetta.core.BarTab
import party.cleo.vendetta.core.StartTab
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.isLow
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.downloads.DownloadsTab
import party.cleo.vendetta.library.HistoryScreen
import party.cleo.vendetta.library.LibraryScreen
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.series.SeriesScreen
import party.cleo.vendetta.settings.AppSettings

/** For sentences such as "Your library on AniList". The one that is part of the app is called "Sources", which only works as a title. */
val Tracker.site get() = if (isBuiltIn) "Vendetta" else name

/** The tabs that the core says the bar has. */
// parity: app.tabs, app.start, app.tab-bar
@Composable
fun TrackerView(tracker: Tracker) {
    val app = app
    val tabs = remember(tracker, AppSettings.changes) { app.core.quietly { tabBar(tracker.id) }?.filter { it.isShown }.orEmpty().ifEmpty { listOf(BarTab("library", T.tabBar.library, "library", TabContent.Library, isShown = true, namesPage = false)) } }
    fun find(content: TabContent) = tabs.firstOrNull { it.content == content } ?: tabs.first()
    var wanted by rememberSaveable {
        mutableStateOf(when (AppSettings.options.start) {
            StartTab.SEARCH -> find(TabContent.Search)
            StartTab.LIBRARY -> find(TabContent.Library)
            StartTab.FIRST -> tabs.first()
        }.id)
    }
    // It may have left the bar.
    val current = tabs.firstOrNull { it.id == wanted } ?: tabs.first()
    val stacks = rememberSaveable(saver = stackSaver(tabs)) { mutableStateMapOf() }
    val states = rememberSaveableStateHolder()
    val hidesTabs = remember { mutableStateOf(false) }

    LaunchedEffect(app.asked) {
        // Not for the tracker that is just fading out.
        val series = app.asked.takeIf { app.tracker.id == tracker.id } ?: return@LaunchedEffect
        val tab = find(TabContent.Library)
        app.asked = null
        stacks.getOrPut(tab.id) { start(tab) }.apply {
            removeRange(1, size)
            add(Route(Place.Series(series, null)))
        }
        wanted = tab.id
    }
    LaunchedEffect(app.askedTab) {
        wanted = find(app.askedTab.takeIf { app.tracker.id == tracker.id } ?: return@LaunchedEffect).id
        app.askedTab = null
    }
    // Back goes to the first tab before it leaves the app.
    BackHandler(current != tabs.first()) { wanted = tabs.first().id }
    Scaffold(
        bottomBar = {
            // Tapping the open tab goes back to its start, and there to the top.
            val open = { tab: BarTab ->
                val routes = stacks[tab.id]
                if (tab != current || routes == null) wanted = tab.id
                else if (routes.size > 1) routes.removeRange(1, routes.size)
                else routes.first().toTop.tryEmit(Unit)
                Unit
            }
            val icon = @Composable { tab: BarTab -> Symbol(symbol(tab.icon) ?: R.drawable.ic_circle) }
            val label = @Composable { tab: BarTab -> Text(tab.title, style = Fonts.caption.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            if (hidesTabs.value) return@Scaffold
            if (isLow) ShortNavigationBar(containerColor = palette.card) {
                val colors = ShortNavigationBarItemDefaults.colors(
                    selectedIconColor = palette.onPrimary, selectedTextColorTopIconPosition = palette.text, selectedTextColorStartIconPosition = palette.onPrimary, selectedIndicatorColor = palette.primary,
                    unselectedIconColor = palette.muted, unselectedTextColor = palette.muted,
                )
                tabs.forEach { ShortNavigationBarItem(it == current, { open(it) }, { icon(it) }, { label(it) }, iconPosition = NavigationItemIconPosition.Start, colors = colors) }
            } else NavigationBar(containerColor = palette.card) {
                val colors = NavigationBarItemDefaults.colors(palette.onPrimary, palette.text, palette.primary, palette.muted, palette.muted)
                tabs.forEach { NavigationBarItem(it == current, { open(it) }, { icon(it) }, label = { label(it) }, colors = colors) }
            }
        },
        containerColor = palette.background,
    ) { padding ->
        // The screens inside look after the top themselves.
        val bottom = PaddingValues(bottom = padding.calculateBottomPadding())
        Box(Modifier.fillMaxSize().padding(bottom).consumeWindowInsets(bottom)) {
            CompositionLocalProvider(LocalHidesTabs provides hidesTabs) {
                states.SaveableStateProvider(current.id) {
                    val routes = remember(current.id) { stacks.getOrPut(current.id) { start(current) } }
                    Stack(routes) { TrackerPlace(tracker, it, current) }
                }
            }
        }
    }
    SelectionFeedback(current.id)
}

private val LocalHidesTabs = staticCompositionLocalOf<MutableState<Boolean>> { error("not in a tab") }

/** For screens of a tracker that don't stand above its tabs. */
@Composable
fun WithoutTabs(content: @Composable () -> Unit) = CompositionLocalProvider(LocalHidesTabs provides remember { mutableStateOf(false) }, content = content)

/** Leaves the bottom to the screen, while it asks for something that Back ends. */
@Composable
fun HidesTabs(isOn: Boolean, end: () -> Unit) {
    val hides = LocalHidesTabs.current
    BackHandler(isOn, end)
    DisposableEffect(isOn) {
        hides.value = isOn
        onDispose { hides.value = false }
    }
}

@Composable
fun TrackerPlace(tracker: Tracker, place: Place, /** The one it is in. */ tab: BarTab? = null) = when (place) {
    is Place.Tab -> when (val content = place.content) {
        is TabContent.Page -> PageScreen(tracker, content.page, isRoot = true, name = tab?.takeIf { it.namesPage }?.title)
        is TabContent.Library -> LibraryScreen(tracker)
        is TabContent.Search -> SearchScreen(tracker)
        is TabContent.History -> HistoryScreen(tracker, isRoot = true)
        is TabContent.Downloads -> DownloadsTab(tracker)
    }
    is Place.Series -> SeriesScreen(tracker, place.id, place.preview)
    is Place.Page -> PageScreen(tracker, place.ref)
    is Place.Search -> ResultsScreen(tracker, place.query, place.filters)
    is Place.History -> HistoryScreen(tracker)
    is Place.Own -> place.content()
}
