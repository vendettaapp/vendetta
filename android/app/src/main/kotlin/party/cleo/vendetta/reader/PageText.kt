package party.cleo.vendetta.reader

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.google.android.gms.tasks.Task
import com.google.mlkit.common.MlKit
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.Text as FoundText
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.chinese.ChineseTextRecognizerOptions
import com.google.mlkit.vision.text.japanese.JapaneseTextRecognizerOptions
import com.google.mlkit.vision.text.korean.KoreanTextRecognizerOptions
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.suspendCancellableCoroutine
import party.cleo.vendetta.app.Logbook
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.design.BarButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.rememberZoom
import party.cleo.vendetta.design.semibold

/** A page whose text can be selected, copied, looked up and translated. */
// parity: reader.text
@Composable
fun PageText(image: Bitmap, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val lines by produceState<List<PageLine>?>(null, image) { value = PageLine.read(image) }
    val picture = remember(image) { image.asImageBitmap() }
    val zoom = rememberZoom()
    SheetBar(T.reader.selectText, trailing = { BarButton(T.common.done, onClick = close) })
    BoxWithConstraints(Modifier.fillMaxWidth().fillMaxHeight()) {
        val frame = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
        remember(frame, image) { zoom.place(frame, Size(frame.width, frame.width * image.height / image.width)) }
        ZoomFrame(zoom, Modifier.fillMaxSize()) {
            Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
            SelectionContainer { Selectable(lines.orEmpty(), frame.width / image.width) }
        }
        if (lines.isNullOrEmpty()) Row(
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 8.dp).background(palette.fill, CircleShape).heightIn(min = Sizes.chip).padding(horizontal = 14.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            if (lines == null) CircularProgressIndicator(Modifier.size(16.dp), palette.text, 2.dp)
            Text(if (lines == null) T.reader.lookingForText else T.reader.noTextWasFoundOn, style = Fonts.footnote.semibold)
        }
    }
}

/** Each line where it stands on the page, unseen, so that the system's own selection does the rest. */
@Composable
private fun Selectable(lines: List<PageLine>, scale: Float) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    Layout({
        lines.forEach { line ->
            val style = remember(line, scale, density) {
                with(density) {
                    val high = line.thick * scale
                    val plain = TextStyle(Color.Transparent, (high * 0.8f).toSp(), lineHeight = high.toSp())
                    // As wide as it is on the page.
                    val width = measurer.measure(line.text.trimEnd(), plain, softWrap = false, maxLines = 1).size.width
                    plain.copy(letterSpacing = ((line.long * scale - width) / line.text.trimEnd().length.coerceAtLeast(1)).toSp())
                }
            }
            Text(line.text, style = style, softWrap = false)
        }
    }) { texts, room ->
        val placed = texts.mapIndexed { index, text -> text.measure(Constraints.fixed((lines[index].long * scale).roundToInt().coerceAtLeast(1), (lines[index].thick * scale).roundToInt().coerceAtLeast(1))) }
        layout(room.maxWidth, room.maxHeight) {
            placed.forEachIndexed { index, text ->
                val line = lines[index]
                text.placeWithLayer((line.start.x * scale).roundToInt(), (line.start.y * scale).roundToInt()) {
                    transformOrigin = TransformOrigin(0f, 0f)
                    rotationZ = line.angle
                }
            }
        }
    }
}

/** A line of text on a page. Its first letter's upper left corner is at [start], and it goes on in the direction of [angle]. */
private class PageLine(val text: String, val start: Offset, val long: Float, val thick: Float, val angle: Float) {
    companion object {
        /** What is likely comes first. Those after Latin know its letters too. */
        private val scripts = listOf(
            { TextRecognizerOptions.DEFAULT_OPTIONS }, { JapaneseTextRecognizerOptions.Builder().build() },
            { KoreanTextRecognizerOptions.Builder().build() }, { ChineseTextRecognizerOptions.Builder().build() },
        )

        /** On the device, without Google's services. */
        suspend fun read(image: Bitmap): List<PageLine> {
            var best: FoundText? = null
            var most = 0f
            for (script in scripts) {
                val found = try { read(image, script()) } catch (e: CancellationException) { throw e } catch (e: Exception) {
                    Logbook.add("no text: ${e.message}")
                    null
                } ?: continue
                // Letters it is sure about. In the wrong script there are few.
                val lines = found.textBlocks.flatMap { it.lines }
                val letters = lines.sumOf { it.text.length }
                val sure = lines.map { it.confidence * it.confidence * it.text.length }.sum()
                if (sure > most * 1.1f) {
                    best = found
                    most = sure
                }
                if (letters >= 12 && sure > letters * 0.7f) break
            }
            return best?.textBlocks.orEmpty().flatMap { block ->
                block.lines.mapIndexedNotNull { index, line ->
                    val corners = line.cornerPoints?.map { Offset(it.x.toFloat(), it.y.toFloat()) } ?: return@mapIndexedNotNull null
                    val across = corners[1] - corners[0]
                    val down = corners[3] - corners[0]
                    val end = if (index == block.lines.lastIndex) "\n" else if (line.text.last().isIdeographic()) "" else " "
                    PageLine(line.text + end, corners[0], across.getDistance(), down.getDistance(), Math.toDegrees(kotlin.math.atan2(across.y, across.x).toDouble()).toFloat())
                }
            }
        }
        private fun Char.isIdeographic() = Character.isIdeographic(code) || this in '぀'..'ヿ'

        private suspend fun read(image: Bitmap, options: com.google.mlkit.vision.text.TextRecognizerOptionsInterface): FoundText {
            // Not when the app starts, as it would by itself.
            if (!isReady) MlKit.initialize(VendettaApp.context)
            isReady = true
            return TextRecognition.getClient(options).use { it.process(InputImage.fromBitmap(image, 0)).result() }
        }
        private var isReady = false

        private suspend fun <T> Task<T>.result(): T = suspendCancellableCoroutine { waiting ->
            addOnSuccessListener { waiting.resume(it) }
            addOnFailureListener { waiting.resumeWithException(it) }
        }
    }
}
