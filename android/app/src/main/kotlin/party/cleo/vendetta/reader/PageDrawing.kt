package party.cleo.vendetta.reader

import android.app.ActivityManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.drawable.AnimatedImageDrawable
import android.media.ExifInterface
import android.os.Build
import android.os.Process
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.IntSize
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.components.Picture
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LeafPart
import party.cleo.vendetta.core.PageLook
import party.cleo.vendetta.core.pageLook

/** What the device has to spare for pictures. */
object Room {
    /** An app of 32 bits, or 3 GB of memory or less. */
    val isSmall = !Process.is64Bit() || VendettaApp.context.getSystemService(ActivityManager::class.java).let { manager ->
        manager.isLowRamDevice || ActivityManager.MemoryInfo().also(manager::getMemoryInfo).totalMem < 3_300L shl 20
    }
    val PICTURES = (if (isSmall) 96 else 160) shl 20
    val THUMBNAILS = (if (isSmall) 16 else 32) shl 20
    /** Of one page, at 4 bytes each. Longer strips are drawn a little softer. */
    val PIXELS = (if (isSmall) 16 else 32) shl 20
    /** GPUs don't take anything wider. */
    const val WIDTH = 4096
}

val tooLarge get() = CoreException.Plugin(T.android.thereIsntEnoughMemory)
val notAPicture get() = CoreException.Plugin(T.downloads.theSourceSentSomethingThat)

/** Only reads the start of the file. */
fun size(file: File): IntSize? {
    val info = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, info)
    if (info.outWidth <= 0 || info.outHeight <= 0) return null
    return if (turn(file) in sideways) IntSize(info.outHeight, info.outWidth) else IntSize(info.outWidth, info.outHeight)
}

/** How the camera or scanner was held. */
private fun turn(file: File) =
    try { ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) } catch (_: IOException) { 1 }

private val sideways = 5..8

private fun Bitmap.turned(turn: Int): Bitmap {
    if (turn !in 2..8) return this
    val matrix = Matrix()
    if (turn in listOf(2, 4, 5, 7)) matrix.postScale(-1f, 1f)
    matrix.postRotate(when (turn) { 3, 4 -> 180f; 5, 8 -> 270f; 6, 7 -> 90f; else -> 0f })
    return Bitmap.createBitmap(this, 0, 0, width, height, matrix, true)
}

/** How wide it can be drawn, up to this much. */
fun IntSize.within(width: Int, pixels: Int = Room.PIXELS) =
    minOf(this.width, width, Room.WIDTH, sqrt(pixels.toDouble() * this.width / height).toInt()).coerceAtLeast(1)

/** Shrunk while it is read, so that a large file doesn't take its full size in memory. */
fun decode(file: File, size: IntSize, wanted: Int): Bitmap {
    val width = wanted.coerceAtLeast(1)
    var part = 1
    // It is there in whole halves first, and that must fit into memory too.
    while (size.width / (part * 2) >= width || size.width.toLong() / part * (size.height / part) > Room.PIXELS * 2L) part *= 2
    val options = BitmapFactory.Options().apply { inSampleSize = part }
    if (size.width / part > width) {
        options.inDensity = size.width / part
        options.inTargetDensity = width
    }
    return BitmapFactory.decodeFile(file.path, options)?.apply { density = Bitmap.DENSITY_NONE }?.becomes { turned(turn(file)) } ?: throw notAPicture
}

// parity: reader.crop, reader.picture
fun draw(file: File, treatment: Treatment, widest: Int?, pixels: Int): Picture {
    val size = size(file) ?: throw notAPicture
    // Pages of a spread are each as wide as the screen.
    val limit = size.within(widest?.let { if (size.width > size.height) it * 2 else it } ?: size.width, pixels)
    // Used pages stay longest.
    file.setLastModified(System.currentTimeMillis())
    if (Build.VERSION.SDK_INT >= 28 && file.moves()) {
        val moving = ImageDecoder.decodeDrawable(ImageDecoder.createSource(file)) { decoder, _, _ -> decoder.setTargetSize(limit, size.height * limit / size.width) }
        if (moving is AnimatedImageDrawable) return Picture(emptyList(), IntSize(moving.intrinsicWidth, moving.intrinsicHeight), animation = moving)
    }
    var image = decode(file, size, limit)
    if (treatment.crops) image = image.becomes { inside() ?: this }
    if (treatment.cuts) image = image.becomes { shortened() ?: this }
    if (treatment.sharpens) image = image.becomes { sharpened() }
    image = image.becomes { onPaper() }
    val paper = if (treatment.findsPaper) image.paper() else null
    val page = IntSize(image.width, image.height)
    val half = image.width / 2
    image = image.becomes {
        when (treatment.part) {
            LeafPart.WHOLE -> this
            LeafPart.LEFT -> part(0, 0, half, height)
            LeafPart.RIGHT -> part(half, 0, width - half, height)
            LeafPart.ROTATED -> Bitmap.createBitmap(this, 0, 0, width, height, Matrix().apply { postRotate(90f) }, false)
        }
    }
    val whole = IntSize(image.width, image.height)
    val slices = (0 until whole.height step Picture.SLICE).map { top ->
        image.part(0, top, whole.width, min(Picture.SLICE, whole.height - top)).onGpu().asImageBitmap()
    }
    // The slices are copies.
    if (slices.size > 1) image.recycle()
    return Picture(slices, whole, page, paper = paper)
}

/** The one before goes at once. Until Android notices that nobody needs it, several long strips would pile up. */
inline fun Bitmap.becomes(change: Bitmap.() -> Bitmap): Bitmap = change().also { if (it !== this) recycle() }

/** For pictures that leave the paper out. */
fun Bitmap.onPaper() = if (!hasAlpha()) this else Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
    Canvas(it).run {
        drawColor(Color.WHITE)
        drawBitmap(this@onPaper, 0f, 0f, null)
    }
}

fun Bitmap.part(left: Int, top: Int, width: Int, height: Int) = Bitmap.createBitmap(this, left, top, width, height)
fun Bitmap.jpeg(quality: Int): ByteArray = ByteArrayOutputStream().also { compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray()

/** At 17 by 16 pixels, in grey, each the mean of all that it stands for. */
fun look(file: File): PageLook? {
    val size = size(file) ?: return null
    val image = decode(file, size, if (max(size.width, size.height) <= 1024) size.width else size.width * 1024 / max(size.width, size.height)).becomes { onPaper() }
    val wide = 17
    val high = 16
    val sums = DoubleArray(wide * high)
    val parts = DoubleArray(wide * high)
    /** Which cells a pixel falls into, and how much of it into the first. */
    fun cells(count: Int, into: Int) = Array(count) { at ->
        val start = at.toDouble() * into / count
        val end = (at + 1.0) * into / count
        val border = min(start.toInt() + 1.0, end)
        doubleArrayOf(start.toInt().toDouble(), (border - start) / (end - start))
    }
    val source = if (image.width >= wide && image.height >= high) image else Bitmap.createScaledBitmap(image, max(image.width, wide), max(image.height, high), true)
    val columns = cells(source.width, wide)
    val rows = cells(source.height, high)
    val line = IntArray(source.width)
    for (y in 0 until source.height) {
        source.getPixels(line, 0, source.width, 0, y, source.width, 1)
        val row = rows[y]
        for (x in line.indices) {
            val grey = Color.red(line[x]) * 0.299 + Color.green(line[x]) * 0.587 + Color.blue(line[x]) * 0.114
            val column = columns[x]
            for (down in 0..1) for (across in 0..1) {
                val part = (if (down == 0) row[1] else 1 - row[1]) * (if (across == 0) column[1] else 1 - column[1])
                if (part <= 0) continue
                val cell = min(row[0].toInt() + down, high - 1) * wide + min(column[0].toInt() + across, wide - 1)
                sums[cell] += grey * part
                parts[cell] += part
            }
        }
    }
    val shape = image.width.toDouble() / max(image.height, 1)
    if (source !== image) source.recycle()
    image.recycle()
    return pageLook(ByteArray(wide * high) { (sums[it] / parts[it]).roundToInt().coerceIn(0, 255).toByte() }, shape)
}

/** Whether it is a GIF, or a WebP file that says it moves. */
private fun File.moves(): Boolean {
    val start = ByteArray(21)
    if (inputStream().use { it.read(start) } < start.size) return false
    fun says(at: Int, text: String) = String(start, at, text.length, Charsets.ISO_8859_1) == text
    return says(0, "GIF8") || says(0, "RIFF") && says(8, "WEBPVP8X") && start[20].toInt() and 2 != 0
}

/** Each pixel is moved away from the mean brightness around it. Goes row by row, because a strip can be very long. */
private fun Bitmap.sharpened(): Bitmap {
    val result = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    fun row(y: Int, into: IntArray) = into.also { getPixels(it, 0, width, 0, y.coerceIn(0, height - 1), width, 1) }
    fun light(pixel: Int) = Color.red(pixel) * 54 + Color.green(pixel) * 183 + Color.blue(pixel) * 19 shr 8
    var above = row(-1, IntArray(width))
    var here = row(0, IntArray(width))
    var below = row(1, IntArray(width))
    val out = IntArray(width)
    for (y in 0 until height) {
        for (x in 0 until width) {
            val left = max(x - 1, 0)
            val right = min(x + 1, width - 1)
            val around = light(above[left]) + 2 * light(above[x]) + light(above[right]) +
                2 * light(here[left]) + 4 * light(here[x]) + 2 * light(here[right]) +
                light(below[left]) + 2 * light(below[x]) + light(below[right])
            val pixel = here[x]
            val more = light(pixel) - around / 16
            out[x] = Color.argb(
                Color.alpha(pixel), (Color.red(pixel) + more).coerceIn(0, 255), (Color.green(pixel) + more).coerceIn(0, 255), (Color.blue(pixel) + more).coerceIn(0, 255),
            )
        }
        result.setPixels(out, 0, width, 0, y, width, 1)
        val free = above
        above = here
        here = below
        below = row(y + 2, free)
    }
    return result
}
