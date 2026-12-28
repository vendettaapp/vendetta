package party.cleo.vendetta.library

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.LocalActionHandler
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.AutoDownload
import party.cleo.vendetta.core.SeriesItem
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.core.caughtUpTracking
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.BottomBarButton
import party.cleo.vendetta.design.ConfirmDialog
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.TrackerIcon
import party.cleo.vendetta.series.MigrateSeriesScreen

/** What can be done with the series that are selected, at the bottom of the screen. */
// parity: library.select
@Composable
fun SelectionBar(tracker: Tracker, library: LibraryModel, options: TrackingOptions, selected: Set<String>, done: () -> Unit) {
    val app = app
    val perform = LocalActionHandler.current
    val entries = selected.mapNotNull(library.entries::get)
    val others = app.linkedTrackers(tracker)
    var isSorting by remember { mutableStateOf(false) }
    var isRemoving by remember { mutableStateOf(false) }
    fun change(edit: (Tracking, SeriesItem) -> Tracking) {
        library.set(entries.map { it.item to edit(it.tracking, it.item) })
        done()
    }
    BottomBar {
        val cell = Modifier.weight(1f)
        Menu({ StatusChoices(options, null) { status -> change { tracking, item -> tracking.withStatus(status, item) } } }, cell) { open -> BottomBarButton(T.categories.status, R.drawable.ic_book, entries.isNotEmpty(), onClick = open) }
        options.score?.let { scale ->
            Menu({
                Item(T.categories.noScore) { change { tracking, _ -> tracking.copy(score = null) } }
                scale.options(null).forEach { value -> Item(score(value)) { change { tracking, _ -> tracking.copy(score = value) } } }
            }, cell) { open -> BottomBarButton(T.categories.score, R.drawable.ic_star, entries.isNotEmpty(), onClick = open) }
        }
        BottomBarButton(T.categories.categories, R.drawable.ic_folder, entries.isNotEmpty(), cell) { isSorting = true }
        Menu({
            // parity: library.read-many
            val behind = entries.mapNotNull { entry -> caughtUpTracking(entry)?.let { entry.item to it } }
            Item(T.library.markAllRead, R.drawable.ic_check, enabled = behind.isNotEmpty()) {
                library.set(behind)
                done()
            }
            val linked = entries.map { it.item.id }.filter(app::isLinked)
            if (linked.isNotEmpty()) {
                // parity: library.download-many
                Submenu(T.chapters.downloadIt, R.drawable.ic_download_for_offline) {
                    listOf(AutoDownload.NEXT3, AutoDownload.NEXT5, AutoDownload.NEXT10, AutoDownload.ALL).forEach { count ->
                        Item(Texts.observed(count.label())) {
                            app.downloads.add(linked, count, tracker.id)
                            done()
                        }
                    }
                }
                // parity: library.move-many
                Item(T.sources.moveSeries, R.drawable.ic_swap_horiz) {
                    perform.open(Place.Own { MigrateSeriesScreen(emptyList(), tracker, candidateSeries = linked) })
                    done()
                }
            }
            // parity: library.link
            if (others.isNotEmpty()) Submenu(T.trackers.link, R.drawable.ic_link) {
                others.forEach { other ->
                    Item(other.name, picture = { TrackerIcon(other.iconPath, 24.dp) }) {
                        perform.open(Place.Own { TrackerMatchReview(tracker, other, entries) })
                        done()
                    }
                }
            }
        }, cell) { open -> BottomBarButton(T.common.more, R.drawable.ic_more_vert, entries.isNotEmpty(), onClick = open) }
        BottomBarButton(T.common.remove, R.drawable.ic_delete, entries.isNotEmpty(), cell) { isRemoving = true }
    }
    if (isSorting) CategoryPicker(library, entries.map { it.item.id }) {
        isSorting = false
        done()
    }
    if (isRemoving) {
        ConfirmRemoval(T.categories.removeQuestion(entries.size), T.categories.thisAlsoDeletesYourProgress, tracker.id, entries.map { it.item.id }, { isRemoving = false }) {
            library.set(entries.map { it.item to null })
            done()
        }
    }
}

/** Whether series should leave the library, and what was downloaded of them. */
@Composable
fun ConfirmRemoval(title: String, message: String, tracker: String, series: List<String>, onClosed: () -> Unit, remove: () -> Unit) {
    val app = app
    val count = remember { app.core.logErrors { countDownloads(tracker, series) } ?: 0u }.toInt()
    val both = { app.removeDownloads(tracker, series, remove) }
    ConfirmDialog(title, message, T.common.remove, onClosed = onClosed, other = (T.library.removeWithDownloads(count) to both).takeIf { count > 0 }, onConfirm = remove)
}
