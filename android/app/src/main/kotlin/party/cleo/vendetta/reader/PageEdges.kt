package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import androidx.compose.ui.unit.IntSize
import kotlin.math.min
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PageAnalysis
import party.cleo.vendetta.core.RowRange
import party.cleo.vendetta.core.PageProcessing
import party.cleo.vendetta.core.analyzePage

/** A small copy, large enough to find edges. Pass [originalSize] if the bitmap was already scaled down. */
fun Bitmap.grayscaleCopy(originalSize: IntSize = IntSize(width, height), maxWidth: Int = 400): GrayscaleImage? {
    val scale = min(maxWidth.toFloat() / width, 1f)
    val copyWidth = (width * scale).toInt()
    val copyHeight = (height * scale).toInt()
    if (copyWidth <= 20 || copyHeight <= 20) return null
    val pixels = IntArray(copyWidth * copyHeight)
    val copy = Bitmap.createScaledBitmap(this, copyWidth, copyHeight, true)
    copy.getPixels(pixels, 0, copyWidth, 0, 0, copyWidth, copyHeight)
    if (copy !== this) copy.recycle()
    val gray = ByteArray(pixels.size) { index -> pixels[index].let { if (Color.alpha(it) < 128) 255 else (Color.red(it) * 77 + Color.green(it) * 150 + Color.blue(it) * 29) shr 8 }.toByte() }
    return GrayscaleImage(gray, copyWidth.toUInt(), originalSize.width.toUInt(), originalSize.height.toUInt())
}

/** Finds the edges, levels, gaps and panels of a page. */
// parity: reader.backdrop-page
fun Bitmap.analyze(processing: PageProcessing): PageAnalysis? {
    val copy = grayscaleCopy(maxWidth = processing.analysisWidth().toInt()) ?: return null
    return analyzePage(copy, if (processing.needsColors()) colorSample() else ByteArray(0), processing)
}

/** The colors of a small copy, with 4 bytes per pixel. */
private fun Bitmap.colorSample(): ByteArray {
    val side = 64
    val pixels = IntArray(side * side)
    val copy = Bitmap.createScaledBitmap(this, side, side, true)
    copy.getPixels(pixels, 0, side, 0, 0, side, side)
    if (copy !== this) copy.recycle()
    val bytes = ByteArray(pixels.size * 4)
    pixels.forEachIndexed { index, pixel ->
        // Transparent pixels count as white.
        val opaquePixel = if (Color.alpha(pixel) < 128) Color.WHITE else pixel
        bytes[index * 4] = Color.red(opaquePixel).toByte()
        bytes[index * 4 + 1] = Color.green(opaquePixel).toByte()
        bytes[index * 4 + 2] = Color.blue(opaquePixel).toByte()
        bytes[index * 4 + 3] = -1
    }
    return bytes
}

/** The page with only these rows, which leaves out long gaps. */
// parity: reader.cut-gaps
fun Bitmap.keepingRows(rows: List<RowRange>): Bitmap {
    val ranges = rows.map { it.start.toInt()..<it.end.toInt() }
    val result = Bitmap.createBitmap(width, ranges.sumOf { it.count() }, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(result)
    var y = 0
    for (range in ranges) {
        canvas.drawBitmap(this, android.graphics.Rect(0, range.first, width, range.last + 1), android.graphics.Rect(0, y, width, y + range.count()), null)
        y += range.count()
    }
    return result
}
