package party.cleo.vendetta.series

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Dates
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.LocalBack
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.components.HideItem
import party.cleo.vendetta.core.NotificationStatus
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.design.BackButton
import party.cleo.vendetta.design.BarMenuButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.StatusBar
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.page
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.symbol
import party.cleo.vendetta.downloads.DownloadMenu
import party.cleo.vendetta.library.CategoryPicker
import party.cleo.vendetta.library.LinkedTrackersScreen
import party.cleo.vendetta.library.SeriesReadingScreen
import party.cleo.vendetta.library.symbol
import party.cleo.vendetta.settings.AppSettings

/** Shows the title once the header has scrolled away. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SeriesBar(tracker: Tracker, model: SeriesModel, list: LazyListState, /** Beside it, on a wide screen. */ aside: LazyListState?, hasArt: Boolean, note: () -> Unit, name: () -> Unit) {
    val app = app
    val library = app.library
    val info = model.info
    val id = info?.id ?: model.preview?.id
    val entry = id?.let { library?.entry(it) }
    val isTracked = entry != null
    val far = with(LocalDensity.current) { 150.dp.roundToPx() }
    val showsTitle by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > far } }
    val isMoved by remember(aside) { derivedStateOf { list.canScrollBackward || aside?.canScrollBackward == true } }
    // White on the picture, as the words of the header.
    val isOnArt = hasArt && !showsTitle
    if (isOnArt) StatusBar(Color.Black.copy(alpha = 0.55f), isDark = true, isShade = true)
    val front = if (isOnArt) Color.White else palette.text
    val options = model.options
    var isCategorizing by remember { mutableStateOf(false) }
    var silence by remember { mutableStateOf<NotificationStatus?>(null) }
    val back = LocalBack.current
    Box {
        // Where the name stands right below the bar, it would go under the buttons.
        AnimatedVisibility(showsTitle || isMoved && !hasArt, Modifier.matchParentSize(), fadeIn(), fadeOut()) { Box(Modifier.fillMaxSize().page(palette)) }
        TopAppBar(
            { AnimatedVisibility(showsTitle, enter = fadeIn(), exit = fadeOut()) { Text(info?.title ?: model.preview?.title.orEmpty(), style = Fonts.headline, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
            navigationIcon = { BackButton() },
            actions = {
                val perform = LocalActionHandler.current
                val buttons = model.buttons
                val item = model.item
                if (item != null) BarMenuButton(T.common.more, R.drawable.ic_more_vert) {
                    val chapters = model.chapters
                    if (chapters != null && chapters.links.isNotEmpty()) DownloadMenu(chapters, options.autoDownload) { model.updateOptions(options.copy(autoDownload = it)) }
                    if (isTracked) Item(T.series.categories, R.drawable.ic_folder) { isCategorizing = true }
                    if (model.linkedTrackers.isNotEmpty()) Item(if (tracker.isBuiltIn) T.series.linkToATracker else T.series.otherTrackers, R.drawable.ic_sync) { perform.open(Place.Own { LinkedTrackersScreen(tracker, item) }) }
                    // One that is there opens from the page.
                    if (options.note.isEmpty()) Item(T.series.addANote, R.drawable.ic_sticky_note_2, onClick = note)
                    val reading = remember(app.historyRevision, id) { id?.let { app.core.logErrors { seriesReadingStatistics(tracker.id, it, Dates.clock) } } }
                    if (reading != null) Item(T.statistics.yourReading, R.drawable.ic_bar_chart) { perform.open(Place.Own { SeriesReadingScreen(reading) }) }
                    // parity: series.reread
                    if (entry?.previousTracking != null) Item(T.library.stopRereading, R.drawable.ic_undo) { model.cancelReread() }
                    // parity: series.private, series.quiet
                    Gap()
                    if (isTracked && AppSettings.options.notifiesNewChapters) {
                        // Its categories can turn them off.
                        val choices = remember(library?.revision, AppSettings.revision, model.key) { app.core.logErrors { notificationChoices(tracker.id, model.key) } }.orEmpty()
                        val chosen = options.notificationRule()
                        Submenu(T.series.notifications, if (options.isMuted) R.drawable.ic_notifications_off else R.drawable.ic_notifications, choices.firstOrNull { it.rule == chosen }?.label) {
                            Choices(choices.map { it.rule to it.label }, chosen) { model.updateOptions(options.withNotificationRule(it)) }
                            Gap()
                            // parity: series.why-silent
                            Item(T.activity.why, R.drawable.ic_help) { app.scope.launch { silence = app.runInBackground { logErrors { notificationStatus(tracker.id, model.key) } } } }
                        }
                    }
                    Item(T.series.readPrivately, R.drawable.ic_visibility_off, checked = options.isPrivate) { model.updateOptions(options.copy(isPrivate = !options.isPrivate)) }
                    if (buttons.isNotEmpty()) Gap()
                    buttons.forEach { Item(it.title, symbol(it.icon) ?: R.drawable.ic_arrow_outward) { perform(it.action) } }
                    Gap()
                    Submenu(T.series.customize, R.drawable.ic_tune) {
                        Item(T.series.ownTitle, R.drawable.ic_edit, onClick = name)
                        Item(T.pageEditor.editPage, R.drawable.ic_stacks) { perform.open(Place.Own { SeriesPartsScreen(tracker, model.id) }) }
                    }
                    if (!isTracked) HideItem(item, back)
                }
                info?.let { SourcesButton(model.sources, tracker.id, it) }
            },
            colors = TopAppBarDefaults.topAppBarColors(Color.Transparent, Color.Transparent, front, palette.text, front),
        )
    }
    silence?.let { status ->
        val checked = status.checkedAt?.let { T.activity.updated(Dates.age(it * 1000)) }
        NoticeDialog(listOfNotNull(T.activity.why, status.text, checked).joinToString("\n")) { silence = null }
    }
    if (isCategorizing && library != null && id != null) CategoryPicker(library, listOf(id)) { isCategorizing = false }
}
