package party.cleo.vendetta.reader

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.floor
import kotlinx.coroutines.launch
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.failure
import party.cleo.vendetta.app.tell
import party.cleo.vendetta.core.PixelRect
import party.cleo.vendetta.design.NoticeDialog
import party.cleo.vendetta.design.Pill

/** Lets the user select the area of a page to hide in all chapters. */
// parity: reader.hide-page
@Composable
fun EraseScreen(model: ReaderModel, eraseDraft: EraseDraft) {
    val canvas = Size(eraseDraft.copy.originalWidth.toFloat(), eraseDraft.copy.originalHeight.toFloat())
    /** In pixels of the page. */
    var box by remember { mutableStateOf(eraseDraft.area.run { Rect(Offset(x.toFloat(), y.toFloat()), Size(width.toFloat(), height.toFloat())) }) }
    var isTooPlain by remember { mutableStateOf(false) }
    var isBusy by remember { mutableStateOf(false) }
    /** Not possible while the area is being hidden. */
    fun cancel() { if (!isBusy) model.eraseDraft = null }
    if (isTooPlain) NoticeDialog(T.reader.thisPageCantBeHidden + "\n" + T.reader.thereIsTooLittleOn) { isTooPlain = false }
    CropBoxScreen(listOf(eraseDraft.page to Rect(Offset.Zero, canvas)), canvas, T.reader.fitTheBox, box, { box = it }, ::cancel) { cell ->
        Pill(T.reader.wholePage, cell, height = 48.dp) { box = Rect(Offset.Zero, canvas) }
        Pill(T.reader.hideItEverywhere, cell, prominent = true, enabled = !isBusy, height = 48.dp) {
            isBusy = true
            val left = floor(box.left).toInt()
            val top = floor(box.top).toInt()
            val area = PixelRect(left.toUInt(), top.toUInt(), (ceil(box.right).toInt() - left).toUInt(), (ceil(box.bottom).toInt() - top).toUInt())
            model.app.scope.launch {
                failure { isTooPlain = !model.hideArea(area, eraseDraft) }?.tell()
                isBusy = false
            }
        }
    }
}
