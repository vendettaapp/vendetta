package party.cleo.vendetta.app

import android.content.Context
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.ui.NavDisplay
import java.util.UUID
import kotlinx.coroutines.flow.MutableSharedFlow
import party.cleo.vendetta.comments.CommentSeriesScreen
import party.cleo.vendetta.core.Action
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.ReaderSettingsPage
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.SettingsScreen
import party.cleo.vendetta.core.TabBarItem
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.MatureContentSettingScreen
import party.cleo.vendetta.settings.MoreTrackersScreen
import party.cleo.vendetta.settings.SettingsDestination
import party.cleo.vendetta.settings.SettingsMenu
import party.cleo.vendetta.sources.SourcesScreen

sealed interface AppSheet {
    data object Settings : AppSheet
    data object Trackers : AppSheet
    data object Sources : AppSheet
    class Own(val content: @Composable () -> Unit) : AppSheet

    companion object {
        /** Those that open again after Android closed the app behind others. */
        val restorable = listOf(Settings, Trackers, Sources)
    }
}

sealed interface Place {
    /** Where a tab starts. */
    data class Tab(val content: TabContent) : Place
    /** `preview` fills the header while the series loads. */
    data class Series(val id: String, val preview: SeriesItem?) : Place
    data class Page(val ref: PageRef) : Place
    data class Search(val query: String, val filters: Map<String, FilterValue>) : Place
    data object History : Place
    data object Releases : Place
    data class Settings(val screen: SettingsScreen, val part: ReaderSettingsPage?, /** To show right away. */ val row: String?) : Place
    /** Something of the app's own. */
    class Own(val content: @Composable () -> Unit) : Place
}

/** A place on the way, with what it loaded. Coming back to it finds everything as it was. */
class Route(val place: Place) {
    val id = UUID.randomUUID().toString()
    private val values = mutableMapOf<String, Any>()
    /** Its tab was tapped while it was open already. */
    val scrollToTopRequests = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    @Suppress("UNCHECKED_CAST")
    fun <T : Any> getOrPut(key: String, make: () -> T) = values.getOrPut(key, make) as T
}

private val LocalRoute = staticCompositionLocalOf<Route> { error("not on a screen") }
val LocalBack = staticCompositionLocalOf<() -> Unit> { {} }
val LocalActionHandler = staticCompositionLocalOf<ActionHandler> { error("not on a screen") }

/** Like `remember`, for as long as the screen can be returned to. */
@Composable
fun <T : Any> kept(key: String, make: () -> T): T {
    val route = LocalRoute.current
    return remember(route, key) { route.getOrPut(key, make) }
}

/** What a tap on the open tab does here. */
@Composable
private fun OnScrollToTop(work: suspend () -> Unit) {
    val route = LocalRoute.current
    LaunchedEffect(route) { route.scrollToTopRequests.collect { work() } }
}

/**
 * A list state that scrolls to the top when the user taps the open tab. [firstItem] identifies the first item: LazyColumn keeps its position
 * by item, so an item that is inserted at the top would otherwise be scrolled out of sight.
 */
@Composable
fun rememberScrollToTopListState(firstItem: Any? = null): LazyListState {
    val list = rememberLazyListState()
    OnScrollToTop { list.animateScrollToItem(0) }
    DisposableEffect(firstItem) {
        if (list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0 && !list.isScrollInProgress) list.requestScrollToItem(0)
        onDispose {}
    }
    return list
}

/** Carries out what plugins describe as data. */
class ActionHandler(private val app: AppModel, private val context: Context, val open: (Place) -> Unit) {
    operator fun invoke(action: Action) = when (action) {
        is Action.OpenSeries -> open(Place.Series(action.id, null))
        is Action.OpenPage -> open(Place.Page(action.page))
        is Action.OpenSearch -> open(Place.Search(action.query, action.filters))
        is Action.OpenUrl -> Browser.open(context, action.url)
        is Action.AddTracker -> app.sheet = AppSheet.Trackers
        is Action.OpenSources -> app.sheet = AppSheet.Sources
        is Action.OpenMatureContentSetting -> app.sheet = AppSheet.Own { MatureContentSettingScreen() }
        // Opens where it was asked for, which can be the sheet over the reader.
        is Action.ChooseCommentSeries -> open(Place.Own { CommentSeriesScreen(action.provider, action.series) })
        is Action.Share -> Browser.share(context, action.url)
    }
    fun series(item: SeriesItem) = open(Place.Series(item.id, item))
}

/** For what isn't on a stack of screens, such as the reader and what is asked on top of everything: opens the app's own screens over it. */
@Composable
fun rememberSheetPerformer(): ActionHandler {
    val app = app
    val context = LocalContext.current
    return remember { ActionHandler(app, context) { place -> if (place is Place.Own) app.sheet = AppSheet.Own(place.content) } }
}

/** Screens on top of each other. */
@Composable
fun Stack(routes: SnapshotStateList<Route>, onEmpty: () -> Unit = {}, content: @Composable (Place) -> Unit) {
    val app = app
    val context = LocalContext.current
    val back: () -> Unit = { if (routes.size > 1) routes.removeAt(routes.lastIndex) else onEmpty() }
    val perform = remember(routes) { ActionHandler(app, context) { routes.add(Route(it)) } }
    CompositionLocalProvider(LocalBack provides back, LocalActionHandler provides perform) {
        NavDisplay(
            routes, onBack = back,
            transitionSpec = { slideTransition(1) }, popTransitionSpec = { slideTransition(-1) }, predictivePopTransitionSpec = { popTransition() },
        ) { route -> NavEntry(route, route.id) {
            Box(Modifier.fillMaxSize().background(palette.background)) { CompositionLocalProvider(LocalRoute provides route) { content(route.place) } }
        } }
    }
}

/** Follows the finger: the screen moves away from the one that it was on. */
private fun popTransition() = ContentTransform(slideInHorizontally { -it / 4 }, slideOutHorizontally { it }, targetContentZIndex = -1f)

private fun slideTransition(direction: Int) = ContentTransform(
    slideInHorizontally(tween(300)) { it / 6 * direction } + fadeIn(tween(200, 50)),
    slideOutHorizontally(tween(300)) { -it / 6 * direction } + fadeOut(tween(150)),
)

fun start(tab: TabBarItem) = mutableStateListOf(Route(Place.Tab(tab.content)))

/** Android may close the app behind others. Then it opens at the same series again. */
fun stackSaver(tabs: List<TabBarItem>) = Saver<SnapshotStateMap<String, SnapshotStateList<Route>>, HashMap<String, ArrayList<String>>>(
    save = { stacks -> stacks.mapValuesTo(HashMap()) { (_, routes) -> routes.mapNotNullTo(ArrayList()) { (it.place as? Place.Series)?.id } } },
    restore = { kept ->
        mutableStateMapOf<String, SnapshotStateList<Route>>().apply {
            for (tab in tabs) kept[tab.id]?.let { series -> put(tab.id, start(tab).apply { addAll(series.map { Route(Place.Series(it, null)) }) }) }
        }
    },
)

/** The settings, or the part of them that the first page of the app offers while there is nothing to show. */
// parity: app.welcome
@Composable
fun SheetView(sheet: AppSheet, close: () -> Unit) {
    val first = {
        mutableStateListOf(Route(Place.Own {
            when (sheet) {
                AppSheet.Settings -> SettingsMenu(close)
                AppSheet.Trackers -> MoreTrackersScreen()
                AppSheet.Sources -> SourcesScreen()
                is AppSheet.Own -> sheet.content()
            }
        }))
    }
    val routes = rememberSaveable(saver = settingsSaver(first), init = first)
    Surface(Modifier.fillMaxSize()) {
        Stack(routes, close) { place ->
            when (place) {
                is Place.Settings -> SettingsDestination(place.screen, place.part, place.row, close)
                is Place.Own -> place.content()
                is Place.Tab, is Place.Series, is Place.Page, is Place.Search, is Place.History, is Place.Releases -> {}
            }
        }
    }
}

/** Android may close the app behind others. Then the settings open at the same screen again. */
private fun settingsSaver(first: () -> SnapshotStateList<Route>) = Saver<SnapshotStateList<Route>, ArrayList<String>>(
    save = { routes -> routes.mapNotNullTo(ArrayList()) { route -> (route.place as? Place.Settings)?.let { "${it.screen.name} ${it.part?.name.orEmpty()}" } } },
    restore = { kept ->
        first().apply {
            for (names in kept) {
                val (screen, part) = names.split(' ')
                add(Route(Place.Settings(SettingsScreen.entries.firstOrNull { it.name == screen } ?: continue, ReaderSettingsPage.entries.firstOrNull { it.name == part }, null)))
            }
        }
    },
)
