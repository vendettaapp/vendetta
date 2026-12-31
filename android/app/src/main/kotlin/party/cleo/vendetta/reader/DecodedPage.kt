package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.AnimatedImageDrawable
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.unit.IntSize
import party.cleo.vendetta.core.CropStrength
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.PageGap
import party.cleo.vendetta.core.PagePanel
import party.cleo.vendetta.core.PageProcessing

/** How a page is decoded and processed. */
data class RenderOptions(
    val region: PageRegion = PageRegion.WHOLE,
    val processing: PageProcessing = PageProcessing(crops = false, cropsSidesOnly = false, cropStrength = CropStrength.MEDIUM, margins = null, matchesChapter = false, shortensGaps = false, whitensPaper = false, darkensPaper = false, detectsPaperColor = false, detectsGaps = false, detectsPanels = false, isRightToLeft = false),
    val sharpensImage: Boolean = false,
    val fullSize: Boolean = false,
    /** The index of the page next to it, if both are cropped alike. */
    val neighbor: UInt? = null,
)

class DecodedPage(
    /** From top to bottom. A long strip is too tall for a single texture. */
    val slices: List<ImageBitmap>,
    val size: IntSize,
    /** The size of the whole page, even if this is only a region of it. */
    val pageSize: IntSize = size,
    /** Only for animated images. */
    val animation: AnimatedImageDrawable? = null,
    /** The color at the edges, if it was requested. */
    val paperColor: androidx.compose.ui.graphics.Color? = null,
    /** The empty rows between panels. Null if they weren't requested. */
    val gaps: List<PageGap>? = null,
    /** In reading order, for the whole page. */
    val panels: List<PagePanel> = emptyList(),
    /** The file has a higher resolution, which is visible when zoomed in. */
    val isReduced: Boolean = false,
) {
    val bytes get() = size.width * size.height * 4

    companion object {
        const val SLICE_HEIGHT = 1024
    }
}

/** Uploads the bitmap to the GPU. Uploading a long strip while scrolling would drop frames, and the bitmap would be in memory twice. */
fun Bitmap.toHardwareBitmap() = copy(Bitmap.Config.HARDWARE, false)?.also { recycle() } ?: this
