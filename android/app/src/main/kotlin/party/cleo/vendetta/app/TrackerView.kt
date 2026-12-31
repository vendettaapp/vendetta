package party.cleo.vendetta.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationItemIconPosition
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.R
import party.cleo.vendetta.browse.PageScreen
import party.cleo.vendetta.browse.ResultsScreen
import party.cleo.vendetta.browse.SearchScreen
import party.cleo.vendetta.core.StartTab
import party.cleo.vendetta.core.TabBarItem
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.LimitTextScale
import party.cleo.vendetta.design.LocalIsBesideTabs
import party.cleo.vendetta.design.SelectionFeedback
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.isShortScreen
import party.cleo.vendetta.design.isWide
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.semibold
import party.cleo.vendetta.design.statusBars
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.downloads.DownloadsTab
import party.cleo.vendetta.library.HistoryScreen
import party.cleo.vendetta.library.LibraryScreen
import party.cleo.vendetta.library.ReleasesScreen
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.series.SeriesScreen
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.SettingsDestination

/** For sentences such as "Your library on AniList". The one that is part of the app is called "Sources", which only works as a title. */
val Tracker.site get() = if (isBuiltIn) "Vendetta" else name

/** The tabs that the core says the bar has. */
// parity: app.tabs, app.start, app.tab-bar
@Composable
fun TrackerView(tracker: Tracker) {
    val app = app
    val tabs = remember(tracker, AppSettings.revision) { app.core.logErrors { tabBar(tracker.id) }?.filter { it.isVisible }.orEmpty().ifEmpty { listOf(TabBarItem("library", T.tabBar.library, "library", TabContent.Library, isVisible = true, isPageTitle = false)) } }
    fun find(content: TabContent) = tabs.firstOrNull { it.content == content } ?: tabs.first()
    var wanted by rememberSaveable {
        mutableStateOf(when (AppSettings.options.startTab) {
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

    LaunchedEffect(app.requestedSeries) {
        // Not for the tracker that is just fading out.
        val series = app.requestedSeries.takeIf { app.tracker.id == tracker.id } ?: return@LaunchedEffect
        val tab = find(TabContent.Library)
        app.requestedSeries = null
        stacks.getOrPut(tab.id) { start(tab) }.apply {
            removeRange(1, size)
            add(Route(Place.Series(series, null)))
        }
        wanted = tab.id
    }
    LaunchedEffect(app.requestedTab) {
        val asked = app.requestedTab.takeIf { app.tracker.id == tracker.id } ?: return@LaunchedEffect
        app.requestedTab = null
        val tab = find(asked)
        wanted = tab.id
        val query = app.requestedQuery ?: return@LaunchedEffect
        if (tab.content == TabContent.Search) {
            // It takes the query itself, but has to be in front.
            stacks[tab.id]?.let { it.removeRange(1, it.size) }
            return@LaunchedEffect
        }
        // Search can be left out of the bar. What it finds still has a place then.
        app.requestedQuery = null
        stacks.getOrPut(tab.id) { start(tab) }.add(Route(Place.Search(query, emptyMap())))
    }
    // Back goes to the first tab before it leaves the app.
    BackHandler(current != tabs.first()) { wanted = tabs.first().id }
    // Tapping the open tab goes back to its start, and there to the top.
    val open = { tab: TabBarItem ->
        val routes = stacks[tab.id]
        if (tab != current || routes == null) wanted = tab.id
        else if (routes.size > 1) routes.removeRange(1, routes.size)
        else routes.first().scrollToTopRequests.tryEmit(Unit)
        Unit
    }
    val icon = @Composable { tab: TabBarItem -> Symbol(symbol(tab.icon) ?: R.drawable.ic_circle) }
    // Smaller before it is cut off. Some languages have long words for them.
    val label = @Composable { tab: TabBarItem -> LimitTextScale { Text(tab.title, autoSize = TextAutoSize.StepBased(9.sp, Fonts.caption.fontSize), style = Fonts.caption.semibold, maxLines = 1, overflow = TextOverflow.Ellipsis) } }
    val isWide = isWide
    // parity: app.wide
    Row { if (isWide) TabRail(tabs, current, !hidesTabs.value, open, icon, label); Scaffold(
        Modifier.weight(1f),
        bottomBar = {
            if (hidesTabs.value || isWide) return@Scaffold
            if (isShortScreen) ShortNavigationBar(containerColor = palette.card) {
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
        val beside = if (isWide) Modifier.consumeWindowInsets(WindowInsets.safeDrawing.only(WindowInsetsSides.Start)) else Modifier
        Box(Modifier.fillMaxSize().padding(bottom).consumeWindowInsets(bottom).then(beside)) {
            CompositionLocalProvider(LocalTabsHidden provides hidesTabs, LocalIsBesideTabs provides isWide) {
                states.SaveableStateProvider(current.id) {
                    val routes = remember(current.id) { stacks.getOrPut(current.id) { start(current) } }
                    Stack(routes) { TrackerDestination(tracker, it, current) }
                }
            }
        }
    } }
    SelectionFeedback(current.id)
}

/** Where there is more room beside the screens than below them. */
@Composable
private fun TabRail(tabs: List<TabBarItem>, current: TabBarItem, enabled: Boolean, open: (TabBarItem) -> Unit, icon: @Composable (TabBarItem) -> Unit, label: @Composable (TabBarItem) -> Unit) {
    val colors = NavigationRailItemDefaults.colors(palette.onPrimary, palette.text, if (enabled) palette.primary else palette.fill, palette.muted, palette.muted)
    Box {
        NavigationRail(containerColor = palette.card, windowInsets = WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical)) {
            // In the middle, and scrolling on a phone that is too low for them.
            Column(Modifier.fillMaxHeight().verticalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                tabs.forEach { NavigationRailItem(it == current, { open(it) }, { icon(it) }, enabled = enabled, label = { label(it) }, colors = colors) }
            }
        }
        // The clock stands here, in the color that can be read on the picture or bar of the screen beside it. So that goes on behind it.
        val back = statusBars.lastOrNull()
        if (back != null && back.isDark != palette.isDark) Box(Modifier.matchParentSize()) {
            // A shade ends softly, as the one on the picture does. A bar goes on as it is.
            val height = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + if (back.isShade) 24.dp else 0.dp
            val colors = if (back.isShade) Brush.verticalGradient(0.4f to back.color, 1f to back.color.copy(alpha = 0f)) else SolidColor(back.color)
            Box(Modifier.fillMaxWidth().height(height).background(colors))
        }
    }
}

private val LocalTabsHidden = staticCompositionLocalOf<MutableState<Boolean>> { error("not in a tab") }

/** For screens of a tracker that don't stand above its tabs. */
@Composable
fun ProvideHiddenTabs(content: @Composable () -> Unit) = CompositionLocalProvider(LocalTabsHidden provides remember { mutableStateOf(false) }, LocalIsBesideTabs provides false, content = content)

/** Leaves the bottom to the screen, while it asks for something that Back ends. */
@Composable
fun HideTabs(isOn: Boolean, end: () -> Unit) {
    val hides = LocalTabsHidden.current
    BackHandler(isOn, end)
    DisposableEffect(isOn) {
        hides.value = isOn
        onDispose { hides.value = false }
    }
}

@Composable
fun TrackerDestination(tracker: Tracker, place: Place, /** The one it is in. */ tab: TabBarItem? = null) = when (place) {
    is Place.Tab -> when (val content = place.content) {
        is TabContent.Page -> PageScreen(tracker, content.page, isRoot = true, name = tab?.takeIf { it.isPageTitle }?.title)
        is TabContent.Library -> LibraryScreen(tracker)
        is TabContent.Search -> SearchScreen(tracker)
        is TabContent.History -> HistoryScreen(tracker, isRoot = true)
        is TabContent.Downloads -> DownloadsTab(tracker)
    }
    is Place.Series -> SeriesScreen(tracker, place.id, place.preview)
    is Place.Page -> PageScreen(tracker, place.ref)
    is Place.Search -> ResultsScreen(tracker, place.query, place.filters)
    is Place.History -> HistoryScreen(tracker)
    is Place.Releases -> ReleasesScreen(tracker)
    is Place.Settings -> SettingsDestination(place.screen, place.part, place.row, LocalBack.current)
    is Place.Own -> place.content()
}
