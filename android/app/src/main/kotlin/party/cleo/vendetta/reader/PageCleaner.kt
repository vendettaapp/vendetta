package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import party.cleo.vendetta.core.ErasedPage
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.FilledArea
import party.cleo.vendetta.core.PartialMatch
import party.cleo.vendetta.core.GrayscaleImage
import party.cleo.vendetta.core.PageEraser
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.ImageHash
import party.cleo.vendetta.core.erasedCopyName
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
                    for (area in page.layout(image, width).inpaintedRects) inputs += Inpainting.InpaintingInput(image, area.rect())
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

    private fun copyName(file: File, key: String) = erasedCopyName(key, file.length().toULong())
    /** The name of an existing copy. */
    private fun existingCopy(name: String, file: File, key: String): String? {
        val fullName = copyName(file, key)
        val copy = PageFiles.erasedCopyPath(name, fullName)
        if (!copy.exists()) return null
        // `trim` deletes the oldest files first, and the original counts as used, too.
        for (used in listOf(file, copy)) used.setLastModified(System.currentTimeMillis())
        return fullName
    }
    private fun saveCopy(data: ByteArray, name: String, file: File, key: String): String {
        val fullName = copyName(file, key)
        file.setLastModified(System.currentTimeMillis())
        PageFiles.write(data, PageFiles.erasedCopyPath(name, fullName))
        return fullName
    }

    /** [width] is the width of the file. */
    private fun ErasedPage.layout(image: Bitmap, width: Int) = layout(image.width.toUInt(), image.height.toUInt(), width.toUInt()) ?: throw notAnImageError

    /** The page without its hidden parts, as JPEG data. [patches] are the inpainted areas. */
    private fun erasedImage(image: Bitmap, page: ErasedPage, width: Int, patches: List<Inpainting.InpaintingInput> = emptyList()): ByteArray {
        val layout = page.layout(image, width)
        val result = Bitmap.createBitmap(image.width, layout.height.toInt(), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(result)
        canvas.drawColor(Color.WHITE)
        var y = 0
        for (row in layout.keptRows) {
            val (top, bottom) = row.start.toInt() to row.end.toInt()
            canvas.save()
            canvas.clipRect(0, y, image.width, y + bottom - top)
            canvas.translate(0f, (y - top).toFloat())
            canvas.drawBitmap(image, 0f, 0f, null)
            for (input in patches) canvas.drawBitmap(input.image, input.areaInWindow, input.area, null)
            for (filled in layout.filledAreas) fillArea(canvas, image, filled)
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
private fun fillArea(canvas: Canvas, image: Bitmap, area: FilledArea) {
    val around = area.surroundings.rect()
    val patch = image.copyOnWhite(around)
    patch.editPixels { smoothFill(it, patch.width.toUInt(), area.inside) }
    canvas.drawBitmap(patch, around.left.toFloat(), around.top.toFloat(), null)
    patch.recycle()
}

private fun PixelRect.rect() = Rect(x.toInt(), y.toInt(), (x + width).toInt(), (y + height).toInt())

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

/** Null for animated images and for files that can't be decoded. */
fun grayscaleCopy(file: File): GrayscaleImage? {
    if (file.isAnimated()) return null
    val size = imageSize(file) ?: return null
    val image = try { decode(file, size, min(size.width, 400)) } catch (_: CoreException) { return null }
    return image.replacingWith { onWhiteBackground() }.run { grayscaleCopy(size).also { recycle() } }
}
