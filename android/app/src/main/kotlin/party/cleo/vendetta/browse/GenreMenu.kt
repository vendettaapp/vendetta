package party.cleo.vendetta.browse

import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.R
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.components.GenreSquare
import party.cleo.vendetta.core.genrePalette
import party.cleo.vendetta.design.MenuScope
import party.cleo.vendetta.design.color
import party.cleo.vendetta.library.color
import party.cleo.vendetta.reader.color
import party.cleo.vendetta.settings.AppSettings
import party.cleo.vendetta.settings.color

private fun setColor(tracker: String, genre: String, hex: String?) = AppSettings.change { options ->
    val colors = options.genreColors[tracker].orEmpty()
    options.copy(genreColors = options.genreColors + (tracker to if (hex == null) colors - genre else colors + (genre to hex)))
}

// parity: series.genre-color
@Composable
private fun MenuScope.GenreColorChoices(tracker: String, genre: String) {
    val chosen = AppSettings.options.genreColors[tracker]?.get(genre)
    Title(T.genres.colourOf(genre))
    Item(T.genres.none, checked = chosen == null) { setColor(tracker, genre, null) }
    genrePalette().forEach { (name, hex) -> Item(name, checked = hex == chosen, picture = { color(hex)?.let { GenreSquare(it, 18.dp) } }) { setColor(tracker, genre, hex) } }
}

// parity: page.hide-genres
fun isHidden(tracker: String, genre: String) = genre in AppSettings.options.hiddenGenres[tracker].orEmpty()

/** What a genre offers wherever it is held. */
@Composable
fun MenuScope.GenreChoices(tracker: String, genre: String) {
    val app = app
    val isHidden = isHidden(tracker, genre)
    Item(if (isHidden) T.genres.showSeries(genre) else T.genres.hideSeries(genre), if (isHidden) R.drawable.ic_visibility else R.drawable.ic_visibility_off) {
        AppSettings.change { options ->
            val hidden = options.hiddenGenres[tracker].orEmpty()
            options.copy(hiddenGenres = options.hiddenGenres + (tracker to if (isHidden) hidden - genre else hidden + genre))
        }
        app.hidingChanged()
    }
    Gap()
    GenreColorChoices(tracker, genre)
}
