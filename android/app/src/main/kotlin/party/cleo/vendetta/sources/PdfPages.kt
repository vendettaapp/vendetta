package party.cleo.vendetta.sources

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import java.io.File
import java.io.IOException
import party.cleo.vendetta.app.T
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.pdfLimits
import party.cleo.vendetta.core.pdfPageSize

/** Draws the pages of a PDF, which the core can't read, as pictures in a folder. */
fun drawPdf(file: File, folder: File) {
    folder.mkdirs()
    try {
        PdfRenderer(ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)).use { book ->
            val limits = pdfLimits()
            val tooLarge = CoreException.Plugin(T.sources.theFileIsTooLarge)
            if (book.pageCount > limits.maxPageCount.toInt()) throw tooLarge
            var left = limits.maxByteCount.toLong()
            repeat(book.pageCount) { index ->
                val picture = book.openPage(index).use { page ->
                    // Android itself refuses pages without an area.
                    val size = pdfPageSize(page.width.toDouble(), page.height.toDouble()) ?: throw tooLarge
                    Bitmap.createBitmap(size.width.toInt(), size.height.toInt(), Bitmap.Config.ARGB_8888).also {
                        it.eraseColor(Color.WHITE)
                        page.render(it, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    }
                }
                val drawn = File(folder, "%05d.jpg".format(java.util.Locale.ROOT, index + 1))
                drawn.outputStream().use { picture.compress(Bitmap.CompressFormat.JPEG, 85, it) }
                picture.recycle()
                left -= drawn.length()
                if (left < 0) throw tooLarge
            }
        }
    } catch (_: SecurityException) {
        throw CoreException.Plugin(T.files.locked)
    } catch (e: IOException) {
        // Android says this both of broken ones and of a full disk.
        throw if (file.usableSpace < 1 shl 20) e else CoreException.Plugin(T.files.damaged(e.message.orEmpty()))
    }
}
