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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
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
import party.cleo.vendetta.core.BarTab
import party.cleo.vendetta.core.FilterValue
import party.cleo.vendetta.core.PageRef
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.TabContent
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.settings.MoreTrackersScreen
import party.cleo.vendetta.settings.SettingsMenu
import party.cleo.vendetta.sources.SourcesScreen

enum class AppSheet { SETTINGS, TRACKERS, SOURCES }

sealed interface Place {
    /** Where a tab starts. */
    data class Tab(val content: TabContent) : Place
    /** `preview` fills the header while the series loads. */
    data class Series(val id: String, val preview: SeriesItem?) : Place
    data class Page(val ref: PageRef) : Place
    data class Search(val query: String, val filters: Map<String, FilterValue>) : Place
    data object History : Place
    /** Something of the app's own. */
    class Own(val content: @Composable () -> Unit) : Place
}

/** A place on the way, with what it loaded. Coming back to it finds everything as it was. */
class Route(val place: Place) {
    val id = UUID.randomUUID().toString()
    private val kept = mutableMapOf<String, Any>()
    /** Its tab was tapped while it was open already. */
    val toTop = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    @Suppress("UNCHECKED_CAST")
    fun <T : Any> keep(key: String, make: () -> T) = kept.getOrPut(key, make) as T
}

private val LocalRoute = staticCompositionLocalOf<Route> { error("not on a screen") }
val LocalBack = staticCompositionLocalOf<() -> Unit> { {} }
val LocalPerform = staticCompositionLocalOf<Performer> { error("not on a screen") }

/** Like `remember`, for as long as the screen can be returned to. */
@Composable
fun <T : Any> kept(key: String, make: () -> T): T {
    val route = LocalRoute.current
    return remember(route, key) { route.keep(key, make) }
}

/** What a tap on the open tab does here. */
@Composable
private fun OnTop(work: suspend () -> Unit) {
    val route = LocalRoute.current
    LaunchedEffect(route) { route.toTop.collect { work() } }
}

@Composable
fun rememberTopList(): LazyListState = rememberLazyListState().also { list -> OnTop { list.animateScrollToItem(0) } }

/** Carries out what plugins describe as data. */
class Performer(private val app: AppModel, private val context: Context, val open: (Place) -> Unit) {
    operator fun invoke(action: Action) = when (action) {
        is Action.OpenSeries -> open(Place.Series(action.id, null))
        is Action.OpenPage -> open(Place.Page(action.page))
        is Action.OpenSearch -> open(Place.Search(action.query, action.filters))
        is Action.OpenUrl -> Browser.open(context, action.url)
        is Action.AddTracker -> app.sheet = AppSheet.TRACKERS
        is Action.OpenSources -> app.sheet = AppSheet.SOURCES
        // Opens where it was asked for, which can be the sheet over the reader.
        is Action.ChooseCommentSeries -> open(Place.Own { CommentSeriesScreen(action.provider, action.series) })
        is Action.Share -> Browser.share(context, action.url)
    }
    fun series(item: SeriesItem) = open(Place.Series(item.id, item))
}

/** Screens on top of each other. */
@Composable
fun Stack(routes: SnapshotStateList<Route>, onEmpty: () -> Unit = {}, content: @Composable (Place) -> Unit) {
    val app = app
    val context = LocalContext.current
    val back: () -> Unit = { if (routes.size > 1) routes.removeAt(routes.lastIndex) else onEmpty() }
    val perform = remember(routes) { Performer(app, context) { routes.add(Route(it)) } }
    CompositionLocalProvider(LocalBack provides back, LocalPerform provides perform) {
        NavDisplay(
            routes, onBack = back,
            transitionSpec = { moving(1) }, popTransitionSpec = { moving(-1) }, predictivePopTransitionSpec = { uncovering() },
        ) { route -> NavEntry(route, route.id) {
            Box(Modifier.fillMaxSize().background(palette.background)) { CompositionLocalProvider(LocalRoute provides route) { content(route.place) } }
        } }
    }
}

/** Follows the finger: the screen moves away from the one that it was on. */
private fun uncovering() = ContentTransform(slideInHorizontally { -it / 4 }, slideOutHorizontally { it }, targetContentZIndex = -1f)

private fun moving(direction: Int) = ContentTransform(
    slideInHorizontally(tween(300)) { it / 6 * direction } + fadeIn(tween(200, 50)),
    slideOutHorizontally(tween(300)) { -it / 6 * direction } + fadeOut(tween(150)),
)

fun start(tab: BarTab) = mutableStateListOf(Route(Place.Tab(tab.content)))

/** Android may close the app behind others. Then it opens at the same series again. */
fun stackSaver(tabs: List<BarTab>) = Saver<SnapshotStateMap<String, SnapshotStateList<Route>>, HashMap<String, ArrayList<String>>>(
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
    val routes = remember {
        mutableStateListOf(Route(Place.Own {
            when (sheet) {
                AppSheet.SETTINGS -> SettingsMenu(close)
                AppSheet.TRACKERS -> MoreTrackersScreen()
                AppSheet.SOURCES -> SourcesScreen(app.defaultPlace)
            }
        }))
    }
    Surface(Modifier.fillMaxSize()) { Stack(routes, close) { place -> (place as? Place.Own)?.content() } }
}
