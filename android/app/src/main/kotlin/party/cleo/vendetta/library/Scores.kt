package party.cleo.vendetta.library

import androidx.compose.runtime.Composable
import java.text.DecimalFormat
import java.text.DecimalFormatSymbols
import kotlin.math.roundToInt
import party.cleo.vendetta.R
import party.cleo.vendetta.app.Texts
import party.cleo.vendetta.core.ScoreScale
import party.cleo.vendetta.core.TrackingStatus
import party.cleo.vendetta.design.palette

val TrackingStatus.symbol: Int
    get() = when (this) {
        TrackingStatus.READING -> R.drawable.ic_book_fill
        TrackingStatus.REREADING -> R.drawable.ic_sync
        TrackingStatus.COMPLETED -> R.drawable.ic_check
        TrackingStatus.ON_HOLD -> R.drawable.ic_pause_fill
        TrackingStatus.DROPPED -> R.drawable.ic_close
        TrackingStatus.PLANNED -> R.drawable.ic_bookmark_fill
    }

@Composable
fun TrackingStatus.color() = palette.of(this)

fun score(value: Double): String = DecimalFormat("0.#", DecimalFormatSymbols.getInstance(Texts.locale)).format(value)

/** Highest first, with `current` in its place even when it is off the scale. */
fun ScoreScale.options(current: Double?): List<Double> {
    val all = (0..((max - min) / step).roundToInt()).map { min + it * step }
    return (all + listOfNotNull(current)).distinct().sortedDescending()
}
