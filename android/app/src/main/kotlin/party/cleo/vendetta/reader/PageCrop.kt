package party.cleo.vendetta.reader

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect as Pixels
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.core.CropRect
import party.cleo.vendetta.core.CropPage
import party.cleo.vendetta.core.CropPlan
import party.cleo.vendetta.core.CropSheet
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.core.planCrop
import party.cleo.vendetta.core.initialCrop
import party.cleo.vendetta.core.layOutPages
import party.cleo.vendetta.design.Pill
import party.cleo.vendetta.design.SharedImage
import party.cleo.vendetta.design.rememberSharing

/** Pages that the user is cropping an area from. [initialBox] is the suggested area. */
class PageCrop(val name: String, val files: List<File>, val pages: List<DecodedPage>, val sizes: List<CropPage>, val isStacked: Boolean, val sheet: CropSheet, val initialBox: Rect)

/** Opens the crop screen, together with the pages next to this one, as drawings can continue there. */
// parity: reader.cut-out
suspend fun ReaderModel.startCrop(page: ReaderPage) {
    val adjacent = viewer?.adjacentPages(page) ?: AdjacentPages(listOf(page), isStacked = true)
    val pages = adjacent.pages.filter { it === page || loader.isCached(it) }
    val loaded = pages.map { loader.loadForErasing(it) }
    if (eraseDraft != null || pageCrop != null || openChapters.none { page in it.allPages }) return
    val sizes = loaded.map { (_, copy, _) -> CropPage(copy.originalWidth, copy.originalHeight) }
    val sheet = layOutPages(sizes, adjacent.isStacked)
    val initialBox = initialCrop(sheet, pages.indexOf(page).toUInt(), visibleCenter(page), adjacent.isStacked).run { Rect(x.toFloat(), y.toFloat(), (x + width).toFloat(), (y + height).toFloat()) }
    switchAutomatic(false)
    pageCrop = PageCrop(fileName(page), loaded.map { it.third }, loaded.map { it.first }, sizes, adjacent.isStacked, sheet, initialBox)
}

@Composable
fun CropScreen(model: ReaderModel, pageCrop: PageCrop) {
    var box by remember { mutableStateOf(pageCrop.initialBox) }
    var isBusy by remember { mutableStateOf(false) }
    val sharing = rememberSharing()
    val canvas = Size(pageCrop.sheet.width.toFloat(), pageCrop.sheet.height.toFloat())
    val pages = remember { pageCrop.pages.zip(pageCrop.sheet.pageRects) { page, rect -> page to Rect(Offset(rect.x.toFloat(), rect.y.toFloat()), Size(rect.width.toFloat(), rect.height.toFloat())) } }
    fun crop(then: suspend (SharedImage) -> Unit) {
        isBusy = true
        model.app.scope.launch {
            sharing.error = failure {
                val plan = planCrop(pageCrop.sizes, pageCrop.isStacked, CropRect(box.left.toDouble(), box.top.toDouble(), box.width.toDouble(), box.height.toDouble()))
                then(SharedImage(model.loader.crop(pageCrop.files, pageCrop.sizes, plan), pageCrop.name, model.item.title))
            }
            isBusy = false
        }
    }
    CropBoxScreen(pages, canvas, T.reader.boxWhatYouWant, box, { box = it }, { model.pageCrop = null }) { cell ->
        Pill(T.common.copy, cell, enabled = !isBusy, height = 48.dp) {
            crop {
                sharing.copy(it)
                model.pageCrop = null
                model.showCopiedNotice()
            }
        }
        Pill(T.common.save, cell, enabled = !isBusy, height = 48.dp) { crop(sharing::save) }
        Pill(T.readerButton.share, cell, prominent = true, enabled = !isBusy, height = 48.dp) { crop(sharing::share) }
    }
}

/** Decodes one page at a time, as all of them may not fit into memory. */
fun cropPages(files: List<File>, sizes: List<CropPage>, plan: CropPlan): ByteArray {
    val result = Bitmap.createBitmap(plan.width.toInt(), plan.height.toInt(), Bitmap.Config.ARGB_8888)
    val canvas = Canvas(result)
    canvas.drawColor(Color.WHITE)
    for (piece in plan.pieces) {
        val file = files[piece.page.toInt()]
        val size = imageSize(file) ?: throw notAnImageError
        val image = decode(file, size, size.fittingWidth(size.width))
        // Very large images are decoded at a lower resolution.
        val scale = image.width.toDouble() / sizes[piece.page.toInt()].width.toDouble()
        canvas.drawBitmap(image, piece.sourceRect.scaled(scale), piece.targetRect.scaled(1.0), Paint(Paint.FILTER_BITMAP_FLAG))
        image.recycle()
    }
    return result.jpegData(95).also { result.recycle() }
}
private fun PixelRect.scaled(scale: Double) =
    Pixels((x.toDouble() * scale).toInt(), (y.toDouble() * scale).toInt(), ((x + width).toDouble() * scale).toInt(), ((y + height).toDouble() * scale).toInt())
