package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.core.ErasedPage
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.PartialMatch
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PageEraser
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.ImageHash
import party.cleo.vendetta.core.smoothFill

/** Erases the hidden parts from pages. */
// parity: reader.hide-page
object PageCleaner {
    class Result(
        /** The name of the copy without hidden parts. Null if the page stays as it is, or is empty. */
        val name: String?,
        page: ErasedPage,
        /** Set if parts of the page still have to be inpainted. They are visible until then. */
        val pageToInpaint: ErasedPage? = null,
    ) {
        val isEmpty = page.isEmpty
        val found: List<ImageHash> = page.matches
        val partialMatches: List<PartialMatch> = page.partialMatches
    }

    /** One page at a time, as each needs twice the memory of its image. */
    private val worker = Dispatchers.Default.limitedParallelism(1)

    /** Null if nothing on the page is hidden, or the file can't be read. [neighborPartialMatches] are hidden parts that are cut off at the edges of neighboring pages. */
    suspend fun clean(name: String, file: File, eraser: PageEraser, neighborPartialMatches: List<PartialMatch>): Result? = withContext(worker) {
        resultOrNull {
            val copy = grayscaleCopy(file) ?: return@resultOrNull null
            val page = eraser.erase(copy, neighborPartialMatches) ?: return@resultOrNull null
            if (page.isEmpty) return@resultOrNull Result(null, page)
            if (page.inpaintedRects.isNotEmpty()) existingCopy(name, file, page.inpaintedCacheKey)?.let { return@resultOrNull Result(it, page) }
            val pageToInpaint = page.takeIf { it.inpaintedRects.isNotEmpty() }
            if (!page.hasRemovals) return@resultOrNull Result(null, page, pageToInpaint)
            val erasedCopyName = existingCopy(name, file, page.cacheKey) ?: withFullSizeImage(file) { saveCopy(erasedImage(it, page, copy.originalWidth.toInt()), name, file, page.cacheKey) }
            Result(erasedCopyName, page, pageToInpaint)
        }
    }

    /** Inpaints the remaining hidden parts. Null if that failed. */
    suspend fun inpaint(name: String, file: File, page: ErasedPage): Result? = resultOrNull {
        val width = imageSize(file)?.width ?: return@resultOrNull null
        val inputs = mutableListOf<Inpainting.InpaintingInput>()
        try {
            withContext(worker) {
                withFullSizeImage(file) { image ->
                    for (area in page.inpaintedRects) inputs += Inpainting.InpaintingInput(image, image.rect(area, width).also { if (it.isEmpty) throw notAnImageError })
                }
            }
            // Inpainting takes a while, and other pages need the memory. So the image is decoded again afterward.
            for (input in inputs) Inpainting.inpaint(input)
            withContext(worker) { Result(withFullSizeImage(file) { saveCopy(erasedImage(it, page, width, inputs), name, file, page.inpaintedCacheKey) }, page) }
        } finally { inputs.forEach { it.image.recycle() } }
    }

    private inline fun resultOrNull(work: () -> Result?): Result? =
        try { work() } catch (_: CoreException) { null } catch (_: IOException) { null } catch (_: OutOfMemoryError) { null }

    private inline fun <T> withFullSizeImage(file: File, work: (Bitmap) -> T): T {
        val size = imageSize(file) ?: throw notAnImageError
        val image = decode(file, size, size.fittingWidth(size.width))
        return try { work(image) } finally { image.recycle() }
    }

    /** The name includes the file size, as a new download of a chapter can have other pages with the same names. */
    private fun copyName(file: File, erasedCopyName: String) = "$erasedCopyName-${file.length()}"
    /** The name of an existing copy. */
    private fun existingCopy(name: String, file: File, erasedCopyName: String): String? {
        val fullName = copyName(file, erasedCopyName)
        val copy = PageFiles.erasedCopyPath(name, fullName)
        if (!copy.exists()) return null
        // `trim` deletes the oldest files first, and the original counts as used, too.
        for (used in listOf(file, copy)) used.setLastModified(System.currentTimeMillis())
        return fullName
    }
    private fun saveCopy(data: ByteArray, name: String, file: File, erasedCopyName: String): String {
        val fullName = copyName(file, erasedCopyName)
        file.setLastModified(System.currentTimeMillis())
        PageFiles.write(data, PageFiles.erasedCopyPath(name, fullName))
        return fullName
    }

    /** [value] is in pixels of the file, which has this [width]. Very large images are decoded at a lower resolution. */
    private fun Bitmap.pixel(value: UInt, width: Int, limit: Int) = min((value.toInt() * this.width.toDouble() / width).roundToInt(), limit)
    private fun Bitmap.rect(area: PixelRect, width: Int) =
        Rect(pixel(area.x, width, this.width), pixel(area.y, width, height), pixel(area.x + area.width, width, this.width), pixel(area.y + area.height, width, height))

    /** The page without its hidden parts, as JPEG data. [patches] are the inpainted areas. */
    private fun erasedImage(image: Bitmap, page: ErasedPage, width: Int, patches: List<Inpainting.InpaintingInput> = emptyList()): ByteArray {
        val rows = page.keptRows.map { image.pixel(it.start, width, image.height) to image.pixel(it.end, width, image.height) }.filter { (top, bottom) -> bottom > top }
        val result = Bitmap.createBitmap(image.width, max(rows.sumOf { (top, bottom) -> bottom - top }, 1), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(result)
        canvas.drawColor(Color.WHITE)
        var y = 0
        for ((top, bottom) in rows) {
            canvas.save()
            canvas.clipRect(0, y, image.width, y + bottom - top)
            canvas.translate(0f, (y - top).toFloat())
            canvas.drawBitmap(image, 0f, 0f, null)
            for (input in patches) canvas.drawBitmap(input.image, input.areaInWindow, input.area, null)
            for (filled in page.filledRects) {
                val area = image.rect(filled, width)
                if (!area.isEmpty) fillArea(canvas, image, area)
            }
            canvas.restore()
            y += bottom - top
        }
        val data = result.jpegData(95)
        result.recycle()
        // Very long images don't fit into a JPEG file.
        return data.takeIf { it.isNotEmpty() } ?: throw notAnImageError
    }
}

/** Fills an area with the colors around it. */
private fun fillArea(canvas: Canvas, image: Bitmap, area: Rect) {
    val around = Rect(max(area.left - 1, 0), max(area.top - 1, 0), min(area.right + 1, image.width), min(area.bottom + 1, image.height))
    val patch = image.copyOnWhite(around)
    val frame = PixelRect((area.left - around.left).toUInt(), (area.top - around.top).toUInt(), area.width().toUInt(), area.height().toUInt())
    patch.editPixels { smoothFill(it, patch.width.toUInt(), frame) }
    canvas.drawBitmap(patch, around.left.toFloat(), around.top.toFloat(), null)
    patch.recycle()
}

/** A copy of an area on white, as the core would treat transparent pixels as black. */
fun Bitmap.copyOnWhite(rect: Rect): Bitmap = Bitmap.createBitmap(rect.width(), rect.height(), Bitmap.Config.ARGB_8888).also {
    Canvas(it).run {
        drawColor(Color.WHITE)
        drawBitmap(this@copyOnWhite, -rect.left.toFloat(), -rect.top.toFloat(), null)
    }
}
/** Changes the pixels in memory. They have 4 bytes each, as the core expects. */
fun Bitmap.editPixels(work: (ByteArray) -> ByteArray) {
    val pixels = ByteBuffer.allocate(byteCount)
    copyPixelsToBuffer(pixels)
    copyPixelsFromBuffer(ByteBuffer.wrap(work(pixels.array())))
}

/** Null for animated images, too. */
fun grayscaleCopy(file: File): GrayscaleImage? {
    if (file.isAnimated()) return null
    val size = imageSize(file) ?: return null
    return decode(file, size, min(size.width, 400)).replacingWith { onWhiteBackground() }.run { grayscaleCopy(size).also { recycle() } }
}
