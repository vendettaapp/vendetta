package party.cleo.vendetta.reader

import android.app.ActivityManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrixColorFilter
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.AnimatedImageDrawable
import android.media.ExifInterface
import android.os.Build
import android.os.Process
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.IntSize
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.core.ColorLevels
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PageCropPurpose
import party.cleo.vendetta.core.PageRegion
import party.cleo.vendetta.core.checkImageSize
import party.cleo.vendetta.core.pageCropRows
import party.cleo.vendetta.design.color

/** Limits for the memory of images. */
object MemoryLimits {
    /** 3 GB of memory or less, or a 32-bit app. */
    val isLowMemoryDevice = !Process.is64Bit() || VendettaApp.context.getSystemService(ActivityManager::class.java).let { manager ->
        manager.isLowRamDevice || ActivityManager.MemoryInfo().also(manager::getMemoryInfo).totalMem < 3_300L shl 20
    }
    val DECODED_PAGE_CACHE_BYTES = (if (isLowMemoryDevice) 96 else 160) shl 20
    val THUMBNAIL_CACHE_BYTES = (if (isLowMemoryDevice) 16 else 32) shl 20
    /** For a single page. A pixel takes 4 bytes. Longer strips are decoded at a lower resolution. */
    val MAX_PAGE_PIXELS = (if (isLowMemoryDevice) 16 else 32) shl 20
    /** The widest texture that all GPUs support. */
    const val MAX_TEXTURE_WIDTH = 4096
}

val outOfMemoryError get() = CoreException.Plugin(T.android.thereIsntEnoughMemory)
val notAnImageError get() = CoreException.Plugin(T.downloads.theSourceSentSomethingThat)

/** Only reads the start of the file. */
fun imageSize(file: File): IntSize? {
    val info = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, info)
    if (info.outWidth <= 0 || info.outHeight <= 0) return null
    return if (exifOrientation(file) in sidewaysOrientations) IntSize(info.outHeight, info.outWidth) else IntSize(info.outWidth, info.outHeight)
}

/** The orientation from the EXIF data, from 1 to 8. */
private fun exifOrientation(file: File) =
    try { ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) } catch (_: IOException) { 1 }

private val sidewaysOrientations = 5..8

private fun Bitmap.rotated(orientation: Int): Bitmap {
    if (orientation !in 2..8) return this
    val matrix = Matrix()
    if (orientation in listOf(2, 4, 5, 7)) matrix.postScale(-1f, 1f)
    matrix.postRotate(when (orientation) { 3, 4 -> 180f; 5, 8 -> 270f; 6, 7 -> 90f; else -> 0f })
    return Bitmap.createBitmap(this, 0, 0, width, height, matrix, true)
}

/** The largest width up to [width] at which an image has at most this many [pixels]. */
fun IntSize.fittingWidth(width: Int, pixels: Int = MemoryLimits.MAX_PAGE_PIXELS) =
    minOf(this.width, width, MemoryLimits.MAX_TEXTURE_WIDTH, sqrt(pixels.toDouble() * this.width / height).toInt()).coerceAtLeast(1)

/** Fails if the image has so many pixels that decoding it could end the app. */
private fun IntSize.check() = checkImageSize(width.toUInt(), height.toUInt())

/** Scales the image to [targetWidth] while decoding, so that a large file never takes its full size in memory. Fails if it is too large even for that. */
fun decode(file: File, size: IntSize, targetWidth: Int): Bitmap {
    size.check()
    val width = targetWidth.coerceAtLeast(1)
    var sampleSize = 1
    // Android first decodes the image at a power of 2, which has to fit into memory, too.
    while (size.width / (sampleSize * 2) >= width || size.width.toLong() / sampleSize * (size.height / sampleSize) > MemoryLimits.MAX_PAGE_PIXELS * 2L) sampleSize *= 2
    val image = BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sampleSize }) ?: throw notAnImageError
    val orientation = exifOrientation(file)
    return image.replacingWith { shrunk(if (orientation in sidewaysOrientations) width * image.width / image.height else width) }.replacingWith { rotated(orientation) }
}

private fun Bitmap.shrunk(targetWidth: Int): Bitmap {
    if (width <= targetWidth) return this
    val result = Bitmap.createBitmap(targetWidth, max(height.toLong() * targetWidth / width, 1).toInt(), Bitmap.Config.ARGB_8888)
    val target = RectF(0f, 0f, result.width.toFloat(), result.height.toFloat())
    // Several drawings of a transparent image over each other would be less transparent.
    if (hasAlpha()) Canvas(result).drawBitmap(this, null, target, Paint(Paint.FILTER_BITMAP_FLAG)) else Canvas(result).drawEvenly(this, target)
    result.setHasAlpha(hasAlpha())
    return result
}

/** Scaled down and cropped for a cover. [centerY] is the center of the crop, from 0 to 1. */
fun coverImage(file: File, centerY: Double): ByteArray {
    val size = imageSize(file) ?: throw notAnImageError
    val image = decode(file, size, size.fittingWidth(1000)).replacingWith { onWhiteBackground() }
    return image.replacingWith { cropAround(centerY, PageCropPurpose.COVER) }.run { jpegData(85).also { recycle() } }
}

/** Crops a long page around [centerY]. Other pages stay as they are. */
fun Bitmap.cropAround(centerY: Double, purpose: PageCropPurpose): Bitmap {
    val rows = pageCropRows(width.toUInt(), height.toUInt(), centerY, purpose)
    return cropped(0, rows.start.toInt(), width, (rows.end - rows.start).toInt())
}

// parity: reader.crop, reader.picture
fun decodePage(file: File, options: RenderOptions, maxWidth: Int?, maxPixels: Int): DecodedPage {
    val fileSize = imageSize(file) ?: throw notAnImageError
    // A wide page can fill two screens side by side.
    val decodedWidth = fileSize.fittingWidth(maxWidth?.let { if (fileSize.width > fileSize.height) it * 2 else it } ?: fileSize.width, maxPixels)
    // `trim` deletes the oldest files first.
    file.setLastModified(System.currentTimeMillis())
    if (Build.VERSION.SDK_INT >= 28 && file.isAnimated()) {
        fileSize.check()
        val animation = ImageDecoder.decodeDrawable(ImageDecoder.createSource(file)) { decoder, _, _ -> decoder.setTargetSize(decodedWidth, fileSize.height * decodedWidth / fileSize.width) }
        if (animation is AnimatedImageDrawable) return DecodedPage(emptyList(), IntSize(animation.intrinsicWidth, animation.intrinsicHeight), animation = animation, gaps = emptyList())
    }
    var image = decode(file, fileSize, decodedWidth)
    val analysis = if (options.processing.isEmpty()) null else image.analyze(options.processing)
    analysis?.cropRect?.let { area -> image = image.replacingWith { cropped(area.x.toInt(), area.y.toInt(), area.width.toInt(), area.height.toInt()) } }
    if (analysis != null && analysis.keptRows.isNotEmpty()) image = image.replacingWith { keepingRows(analysis.keptRows) }
    analysis?.levels?.let { levels -> image = image.replacingWith { withLevels(levels) } }
    if (options.sharpensImage) image = image.replacingWith { sharpened() }
    image = image.replacingWith { onWhiteBackground() }
    val pageSize = IntSize(image.width, image.height)
    val halfWidth = image.width / 2
    image = image.replacingWith {
        when (options.region) {
            PageRegion.WHOLE -> this
            PageRegion.LEFT -> cropped(0, 0, halfWidth, height)
            PageRegion.RIGHT -> cropped(halfWidth, 0, width - halfWidth, height)
            PageRegion.STACKED_RIGHT_FIRST, PageRegion.STACKED_LEFT_FIRST -> stacked(options.region == PageRegion.STACKED_RIGHT_FIRST)
            // parity: reader.rotate-side
            PageRegion.ROTATED, PageRegion.ROTATED_LEFT -> {
                val degrees = if (options.region == PageRegion.ROTATED) 90f else -90f
                Bitmap.createBitmap(this, 0, 0, width, height, Matrix().apply { postRotate(degrees) }, false)
            }
        }
    }
    val size = IntSize(image.width, image.height)
    val slices = (0 until size.height step DecodedPage.SLICE_HEIGHT).map { top ->
        image.cropped(0, top, size.width, min(DecodedPage.SLICE_HEIGHT, size.height - top)).toHardwareBitmap().asImageBitmap()
    }
    // The slices are copies.
    if (slices.size > 1) image.recycle()
    return DecodedPage(slices, size, pageSize, paperColor = analysis?.paperColor?.let(::color), gaps = if (options.processing.detectsGaps) analysis?.gaps.orEmpty() else null, panels = analysis?.panels.orEmpty(), isReduced = decodedWidth < fileSize.fittingWidth(fileSize.width, maxPixels))
}

/** Recycles the old bitmap immediately. The garbage collector would be too late for several long strips. */
inline fun Bitmap.replacingWith(change: Bitmap.() -> Bitmap): Bitmap = change().also { if (it !== this) recycle() }

/** The halves of a wide page, one below the other. */
private fun Bitmap.stacked(isRightAbove: Boolean) = Bitmap.createBitmap(width / 2, height * 2, Bitmap.Config.ARGB_8888).also { result ->
    val half = result.width
    val canvas = Canvas(result)
    for ((top, isRight) in listOf(0 to isRightAbove, height to !isRightAbove)) {
        val left = if (isRight) width - half else 0
        canvas.drawBitmap(this, Rect(left, 0, left + half, height), Rect(0, top, half, top + height), null)
    }
}

/** Transparent images get a white background. */
fun Bitmap.onWhiteBackground() = if (!hasAlpha()) this else Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
    Canvas(it).run {
        drawColor(Color.WHITE)
        drawBitmap(this@onWhiteBackground, 0f, 0f, null)
    }
}

// parity: reader.clean-scans, reader.dark-pages
private fun Bitmap.withLevels(levels: ColorLevels) = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { result ->
    val matrix = FloatArray(20)
    for (i in 0..2) {
        // Negative if the colors are inverted.
        val scale = 1 / (levels.white[i] - levels.black[i]).let { if (abs(it) < 0.1) 0.1 else it }
        matrix[i * 6] = scale.toFloat()
        matrix[i * 5 + 4] = (-levels.black[i] * scale * 255).toFloat()
    }
    matrix[18] = 1f
    Canvas(result).drawBitmap(this, 0f, 0f, Paint().apply { colorFilter = ColorMatrixColorFilter(matrix) })
}

fun Bitmap.cropped(left: Int, top: Int, width: Int, height: Int) = Bitmap.createBitmap(this, left, top, width, height)
fun Bitmap.jpegData(quality: Int): ByteArray = ByteArrayOutputStream().also { compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray()

/** Whether the file is a GIF or an animated WebP. */
fun File.isAnimated(): Boolean {
    val start = ByteArray(21)
    if (inputStream().use { it.read(start) } < start.size) return false
    fun hasText(at: Int, text: String) = String(start, at, text.length, Charsets.ISO_8859_1) == text
    return hasText(0, "GIF8") || hasText(0, "RIFF") && hasText(8, "WEBPVP8X") && start[20].toInt() and 2 != 0
}

/** An unsharp mask on the brightness. Works row by row, as a long strip has too many pixels for a single array. */
private fun Bitmap.sharpened(): Bitmap {
    val result = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    fun row(y: Int, into: IntArray) = into.also { getPixels(it, 0, width, 0, y.coerceIn(0, height - 1), width, 1) }
    fun brightness(pixel: Int) = Color.red(pixel) * 54 + Color.green(pixel) * 183 + Color.blue(pixel) * 19 shr 8
    var above = row(-1, IntArray(width))
    var current = row(0, IntArray(width))
    var below = row(1, IntArray(width))
    val out = IntArray(width)
    for (y in 0 until height) {
        for (x in 0 until width) {
            val left = max(x - 1, 0)
            val right = min(x + 1, width - 1)
            val blurred = brightness(above[left]) + 2 * brightness(above[x]) + brightness(above[right]) +
                2 * brightness(current[left]) + 4 * brightness(current[x]) + 2 * brightness(current[right]) +
                brightness(below[left]) + 2 * brightness(below[x]) + brightness(below[right])
            val pixel = current[x]
            val difference = brightness(pixel) - blurred / 16
            out[x] = Color.argb(
                Color.alpha(pixel), (Color.red(pixel) + difference).coerceIn(0, 255), (Color.green(pixel) + difference).coerceIn(0, 255), (Color.blue(pixel) + difference).coerceIn(0, 255),
            )
        }
        result.setPixels(out, 0, width, 0, y, width, 1)
        val reused = above
        above = current
        current = below
        below = row(y + 2, reused)
    }
    return result
}
