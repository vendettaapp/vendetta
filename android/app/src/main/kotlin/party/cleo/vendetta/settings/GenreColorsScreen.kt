package party.cleo.vendetta.settings

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.browse.GenreChoices
import party.cleo.vendetta.browse.isHidden
import party.cleo.vendetta.components.GenreSquare
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Filter
import party.cleo.vendetta.core.FilterOption
import party.cleo.vendetta.core.Tracker
import party.cleo.vendetta.core.genrePalette
import party.cleo.vendetta.design.ButtonRow
import party.cleo.vendetta.design.ErrorView
import party.cleo.vendetta.design.FormLine
import party.cleo.vendetta.design.Menu
import party.cleo.vendetta.design.Screen
import party.cleo.vendetta.design.SearchField
import party.cleo.vendetta.design.Spinner
import party.cleo.vendetta.design.SwitchRow
import party.cleo.vendetta.design.Symbol
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.color
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.palette

/** Gives genres their colours, or hides them. */
@Composable
fun GenreColorsScreen(tracker: Tracker) {
    var genres by remember { mutableStateOf<List<FilterOption>?>(null) }
    var error by remember { mutableStateOf<CoreException?>(null) }
    var query by remember { mutableStateOf("") }
    val chosen = AppSettings.options.genreColors[tracker.id].orEmpty()
    val app = app
    val load = suspend {
        error = failure {
            val filters = app.ask { searchFilters(tracker.id, emptyMap()) }
            genres = filters.firstNotNullOfOrNull { (it as? Filter.MultiSelect)?.takeIf { it.id == "genres" }?.options }.orEmpty().sortedBy { it.title.lowercase() }
        }
    }
    LaunchedEffect(Unit) { load() }
    Screen(T.genres.genres, below = { SearchField(query, { query = it }, T.genres.searchGenres) }) { padding ->
        LazyColumn(contentPadding = padding) {
            group(footer = T.genres.aGenreWithAColour) {
                row { SwitchRow(T.genres.coloursOnCovers, AppSettings.options.showsGenreColors) { on -> AppSettings.change { it.copy(showsGenreColors = on) } } }
            }
            val all = genres
            val problem = error
            if (all != null) {
                val found = all.filter { it.title.contains(query, ignoreCase = true) }
                val (hidden, visible) = found.partition { isHidden(tracker.id, it.title) }
                val (colored, others) = visible.partition { it.title in chosen }
                if (hidden.isNotEmpty()) group(T.genres.hidden) { hidden.forEach { row { GenreRow(tracker.id, it.title, chosen[it.title]) } } }
                if (colored.isNotEmpty()) group(T.genres.withAColour) { colored.forEach { row { GenreRow(tracker.id, it.title, chosen[it.title]) } } }
                if (others.isNotEmpty()) group(if (colored.isEmpty() && hidden.isEmpty()) T.genres.genres else T.genres.others) { others.forEach { row { GenreRow(tracker.id, it.title, null) } } }
                if (chosen.isNotEmpty()) {
                    group { row { ButtonRow(T.genres.removeAllColours, destructive = true) { AppSettings.change { it.copy(genreColors = it.genreColors - tracker.id) } } } }
                }
            } else if (problem != null) {
                item { ErrorView(problem, compact = true, retry = load) }
            } else {
                item { Spinner() }
            }
        }
    }
}

@Composable
private fun GenreRow(tracker: String, genre: String, hex: String?) {
    val isHidden = isHidden(tracker, genre)
    Menu({ GenreChoices(tracker, genre) }) { open ->
        FormLine(Modifier.semantics { stateDescription = if (isHidden) T.genres.isHidden else genrePalette().firstOrNull { it.hex == hex }?.name ?: T.genres.noColour }, onClick = open) {
            Text(genre, Modifier.weight(1f))
            val color = hex?.let(::color)
            if (isHidden) Symbol(R.drawable.ic_visibility_off, size = 20.dp, tint = palette.muted)
            else if (color != null) GenreSquare(color, 20.dp) else Box(Modifier.size(20.dp).border(1.dp, palette.border, RoundedCornerShape(6.dp)), Alignment.Center) {}
        }
    }
}
