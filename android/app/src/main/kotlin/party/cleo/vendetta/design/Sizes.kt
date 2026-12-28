package party.cleo.vendetta.design

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** From spec/design.json. */
object Sizes {
    val margin = 16.dp
    val sectionGap = 28.dp
    /** The cover in a row, and the larger one on the home page and in rows that also describe the series. */
    val cover = 64.dp
    val card = 112.dp
    val gridMinimum = 104.dp
    val gap = 12.dp
    val row = 10.dp
    val lines = 4.dp
    val chip = 34.dp
    val chipGap = 8.dp
    /** The colored square behind a symbol. */
    val tile = 29.dp
    /** The widest that lines of text and forms get, on tablets. */
    val readable = 640.dp
    /** From this on, a second row of a list stands beside the first. */
    val rowMinimum = 380.dp

    /** Where a row's text starts, and with it the line below. */
    fun text(cover: Dp = Sizes.cover) = margin + cover + gap
}
