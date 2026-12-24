package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.AnimatedImageDrawable
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.unit.IntSize
import party.cleo.vendetta.core.LeafPart

/** What is done to a picture before it is drawn. */
data class Treatment(val part: LeafPart = LeafPart.WHOLE, val crops: Boolean = false, val sharpens: Boolean = false, val fullSize: Boolean = false, /** Shortens empty stretches. */ val cuts: Boolean = false, val findsPaper: Boolean = false)

class Picture(
    /** From top to bottom, because the GPU can't take a webtoon strip in one piece. */
    val slices: List<ImageBitmap>,
    val size: IntSize,
    /** Of the whole page, even when this is only half of it. */
    val page: IntSize = size,
    /** Set when it moves. */
    val animation: AnimatedImageDrawable? = null,
    /** The colour along its edges, when that was asked for. */
    val paper: androidx.compose.ui.graphics.Color? = null,
) {
    val bytes get() = size.width * size.height * 4

    companion object {
        const val SLICE = 1024
    }
}

/** Sent there now, because sending a long strip while it scrolls would hold up frames. Then it also doesn't take memory twice. */
fun Bitmap.onGpu() = copy(Bitmap.Config.HARDWARE, false)?.also { recycle() } ?: this
