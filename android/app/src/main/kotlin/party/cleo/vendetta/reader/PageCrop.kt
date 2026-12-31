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
import kotlin.math.abs
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.showErrors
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
import party.cleo.vendetta.settings.AppSettings

/** Pages that the user is cropping an area from. [initialBox] is the suggested area. */
class PageCrop(
    val name: String, val files: List<File>, val pages: List<DecodedPage>, val sizes: List<CropPage>, val isStacked: Boolean, val sheet: CropSheet, val initialBox: Rect,
    val purpose: Purpose = Purpose.Picture,
) {
    sealed interface Purpose {
        /** The area is copied, saved or shared. */
        data object Picture : Purpose
        /** The area is what stays of every page of the series. */
        data object Series : Purpose
        /** The area is a page of its own from now on. */
        class Split(val page: ReaderPage) : Purpose
    }
}
private fun CropRect.toRect() = Rect(x.toFloat(), y.toFloat(), (x + width).toFloat(), (y + height).toFloat())
private fun Rect.toCropRect() = CropRect(left.toDouble(), top.toDouble(), width.toDouble(), height.toDouble())

/** Opens the crop screen, together with the pages next to this one, as drawings can continue there. */
// parity: reader.cut-out
suspend fun ReaderModel.startCrop(page: ReaderPage) {
    val adjacent = viewer?.adjacentPages(page) ?: AdjacentPages(listOf(page), isStacked = true)
    val pages = adjacent.pages.filter { it === page || loader.isCached(it) }
    val loaded = pages.map { loader.loadForErasing(it) }
    if (eraseDraft != null || pageCrop != null || openChapters.none { page in it.allPages }) return
    val sizes = loaded.map { (_, copy, _) -> CropPage(copy.originalWidth, copy.originalHeight) }
    val sheet = layOutPages(sizes, adjacent.isStacked)
    val initialBox = initialCrop(sheet, pages.indexOf(page).toUInt(), visibleCenter(page), adjacent.isStacked).toRect()
    switchAutomatic(false)
    pageCrop = PageCrop(fileName(page), loaded.map { it.third }, loaded.map { it.first }, sizes, adjacent.isStacked, sheet, initialBox)
}

// parity: reader.crop-by-hand
/** Whether the other pages can be cropped like this one. A page with two pages in one image has other borders. */
private fun canCropSeries(page: ReaderPage) = (page.heightRatio ?: 0f) > 1
/** Opens the nearest page that fits, with a box around the part that stays. */
suspend fun ReaderModel.startSeriesCrop() {
    val pages = current.pages.withIndex().sortedBy { abs(it.index - this.page) }.map { it.value }
    val page = pages.firstOrNull(::canCropSeries) ?: pages.firstOrNull() ?: return
    val (decodedPage, copy, file) = loader.loadForErasing(page)
    if (eraseDraft != null || pageCrop != null || openChapters.none { page in it.allPages }) return
    val sizes = listOf(CropPage(copy.originalWidth, copy.originalHeight))
    switchAutomatic(false)
    pageCrop = PageCrop(fileName(page), listOf(file), listOf(decodedPage), sizes, isStacked = false, layOutPages(sizes, isStacked = false), options.cropToAdjust(copy).toRect(), purpose = PageCrop.Purpose.Series)
}
// parity: reader.pages-by-hand
/** Opens the page with a line where it will be split. */
suspend fun ReaderModel.startSplit(page: ReaderPage) {
    val (decodedPage, copy, file) = loader.loadForErasing(page)
    if (eraseDraft != null || pageCrop != null || openChapters.none { page in it.allPages }) return
    val sizes = listOf(CropPage(copy.originalWidth, copy.originalHeight))
    val sheet = layOutPages(sizes, isStacked = false)
    val below = Rect(0f, (sheet.height / 2).toFloat(), sheet.width.toFloat(), sheet.height.toFloat())
    switchAutomatic(false)
    pageCrop = PageCrop(fileName(page), listOf(file), listOf(decodedPage), sizes, isStacked = false, sheet, below, PageCrop.Purpose.Split(page))
}
/** Crops all pages of the series to the same area as this one. */
private fun ReaderModel.cropSeries(pageCrop: PageCrop, box: Rect) {
    app.core.showErrors { cropByHand(scope, box.toCropRect(), pageCrop.sheet.width, pageCrop.sheet.height) } ?: return
    AppSettings.reload()
    this.pageCrop = null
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
                val plan = planCrop(pageCrop.sizes, pageCrop.isStacked, box.toCropRect())
                then(SharedImage(model.loader.crop(pageCrop.files, pageCrop.sizes, plan), pageCrop.name, model.item.title))
            }
            isBusy = false
        }
    }
    val purpose = pageCrop.purpose
    val hint = when (purpose) {
        PageCrop.Purpose.Picture -> T.reader.boxWhatYouWant
        PageCrop.Purpose.Series -> T.reader.boxWhatStays
        is PageCrop.Purpose.Split -> T.reader.dragTheLine
    }
    CropBoxScreen(pages, canvas, hint, box, { box = it }, { model.pageCrop = null }, onlyMovesTop = purpose is PageCrop.Purpose.Split) { cell ->
        when (purpose) {
            PageCrop.Purpose.Series -> return@CropBoxScreen Pill(T.reader.cropThisSeries, cell, prominent = true, height = 48.dp) { model.cropSeries(pageCrop, box) }
            is PageCrop.Purpose.Split -> return@CropBoxScreen Pill(T.reader.splitHere, cell, prominent = true, height = 48.dp) {
                model.pageCrop = null
                model.readerScope.launch { model.split(purpose.page, (box.top / canvas.height).toDouble()) }
            }
            PageCrop.Purpose.Picture -> {}
        }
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
