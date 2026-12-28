package party.cleo.vendetta.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import party.cleo.vendetta.design.faded
import party.cleo.vendetta.design.palette

/** A small colored square for every genre that has a color, always in the same corner of a cover. */
// parity: page.genre-squares
@Composable
fun GenreSquares(genres: List<String>, modifier: Modifier = Modifier, /** As many as fit next to each other. */ limit: Int = 6) {
    val shown = genres.mapNotNull { palette.genres[it] }
    if (shown.isNotEmpty()) Row(modifier.padding(5.dp), Arrangement.spacedBy(3.dp)) { shown.take(limit).forEach { GenreSquare(it) } }
}

@Composable
fun GenreSquare(color: Color, size: Dp = 10.dp) {
    val shape = RoundedCornerShape(size * 0.3f)
    Box(Modifier.size(size).background(color, shape).border(0.5.dp, Color.Black.faded(0.35f), shape))
}

/** The genres of the series on this screen, whose chips can get a color. */
val LocalGenres = staticCompositionLocalOf { emptyList<String>() }
