package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import kotlin.math.min
import party.cleo.vendetta.core.PageCopy
import party.cleo.vendetta.core.pageWithoutBorder
import party.cleo.vendetta.core.pageWithoutGaps
import party.cleo.vendetta.core.paperColor
import party.cleo.vendetta.design.color
import party.cleo.vendetta.library.color
import party.cleo.vendetta.settings.color

/** Small and grey, but enough to find edges. */
private fun Bitmap.small(): PageCopy? {
    val scale = min(400f / width, 1f)
    val wide = (width * scale).toInt()
    val high = (height * scale).toInt()
    if (wide <= 20 || high <= 20) return null
    val pixels = IntArray(wide * high)
    val copy = Bitmap.createScaledBitmap(this, wide, high, true)
    copy.getPixels(pixels, 0, wide, 0, 0, wide, high)
    if (copy !== this) copy.recycle()
    val shades = ByteArray(pixels.size) { at -> pixels[at].let { if (Color.alpha(it) < 128) 255 else (Color.red(it) * 77 + Color.green(it) * 150 + Color.blue(it) * 29) shr 8 }.toByte() }
    return PageCopy(shades, wide.toUInt(), width.toUInt(), height.toUInt())
}

/** The colour along the edges. */
// parity: reader.backdrop-page
fun Bitmap.paper(): androidx.compose.ui.graphics.Color? {
    val side = 24
    val pixels = IntArray(side * side)
    val copy = Bitmap.createScaledBitmap(this, side, side, true)
    copy.getPixels(pixels, 0, side, 0, 0, side, side)
    if (copy !== this) copy.recycle()
    val bytes = ByteArray(pixels.size * 4)
    pixels.forEachIndexed { at, pixel ->
        bytes[at * 4] = Color.red(pixel).toByte()
        bytes[at * 4 + 1] = Color.green(pixel).toByte()
        bytes[at * 4 + 2] = Color.blue(pixel).toByte()
        bytes[at * 4 + 3] = -1
    }
    return paperColor(bytes)?.let(::color)
}

/** The picture with only a little left of every long stretch that is all one shade. Null when there is none. */
// parity: reader.cut-gaps
fun Bitmap.shortened(): Bitmap? {
    val parts = pageWithoutGaps(small() ?: return null).map { it.start.toInt()..<it.end.toInt() }
    val high = parts.sumOf { it.count() }
    if (high == 0) return null
    val result = Bitmap.createBitmap(width, high, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(result)
    var y = 0
    for (part in parts) {
        canvas.drawBitmap(this, android.graphics.Rect(0, part.first, width, part.last + 1), android.graphics.Rect(0, y, width, y + part.count()), null)
        y += part.count()
    }
    return result
}

/** The picture without the plain border around it. Null when there is none worth cutting. */
fun Bitmap.inside(): Bitmap? {
    val frame = pageWithoutBorder(small() ?: return null) ?: return null
    return part(frame.x.toInt(), frame.y.toInt(), frame.width.toInt(), frame.height.toInt())
}
