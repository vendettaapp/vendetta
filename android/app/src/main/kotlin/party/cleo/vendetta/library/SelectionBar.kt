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
import party.cleo.vendetta.app.LocalPerform
import party.cleo.vendetta.app.Place
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.Tracking
import party.cleo.vendetta.core.TrackingOptions
import party.cleo.vendetta.design.BarCell
import party.cleo.vendetta.design.BottomBar
import party.cleo.vendetta.design.Confirm
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.TrackerIcon

/** What can be done with the series that are selected, at the bottom of the screen. */
// parity: library.select
@Composable
fun SelectionBar(tracker: Tracker, library: LibraryModel, options: TrackingOptions, selected: Set<String>, done: () -> Unit) {
    val app = app
    val perform = LocalPerform.current
    val entries = selected.mapNotNull(library.entries::get)
    val others = app.others(tracker)
    var isSorting by remember { mutableStateOf(false) }
    var isRemoving by remember { mutableStateOf(false) }
    fun change(edit: (Tracking) -> Tracking) {
        library.set(entries.map { it.item to edit(it.tracking) })
        done()
    }
    BottomBar {
        val cell = Modifier.weight(1f)
        Menu({ StatusChoices(options, null) { status -> change { it.copy(status = status) } } }, cell) { open -> BarCell(T.categories.status, R.drawable.ic_book, entries.isNotEmpty(), onClick = open) }
        options.score?.let { scale ->
            Menu({
                Item(T.categories.noScore) { change { it.copy(score = null) } }
                scale.options(null).forEach { value -> Item(score(value)) { change { it.copy(score = value) } } }
            }, cell) { open -> BarCell(T.categories.score, R.drawable.ic_star, entries.isNotEmpty(), onClick = open) }
        }
        BarCell(T.categories.categories, R.drawable.ic_folder, entries.isNotEmpty(), cell) { isSorting = true }
        // parity: library.link
        if (others.isNotEmpty()) Menu({
            others.forEach { other ->
                Item(other.name, picture = { TrackerIcon(other.iconPath, 24.dp) }) {
                    perform.open(Place.Own { LinkReview(tracker, other, entries) })
                    done()
                }
            }
        }, cell) { open -> BarCell(T.trackers.link, R.drawable.ic_link, entries.isNotEmpty(), onClick = open) }
        BarCell(T.common.remove, R.drawable.ic_delete, entries.isNotEmpty(), cell) { isRemoving = true }
    }
    if (isSorting) CategoryPicker(library, entries.map { it.item.id }) {
        isSorting = false
        done()
    }
    if (isRemoving) {
        Confirm(
            T.categories.removeQuestion(entries.size), T.categories.thisAlsoDeletesYourProgress, T.common.remove,
            onClosed = { isRemoving = false },
        ) {
            library.set(entries.map { it.item to null })
            done()
        }
    }
}
