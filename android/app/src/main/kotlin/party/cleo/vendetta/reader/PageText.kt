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
import party.cleo.vendetta.app.logText
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.design.BarTextButton
import party.cleo.vendetta.design.Fonts
import party.cleo.vendetta.design.Sheet
import party.cleo.vendetta.design.SheetBar
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.Text
import party.cleo.vendetta.design.ZoomFrame
import party.cleo.vendetta.design.edged
import party.cleo.vendetta.design.palette
import party.cleo.vendetta.design.rememberZoom
import party.cleo.vendetta.design.semibold

/** Shows a page with selectable text. */
// parity: reader.text
@Composable
fun PageText(image: Bitmap, onClosed: () -> Unit) = Sheet(onClosed) { close ->
    val lines by produceState<List<RecognizedLine>?>(null, image) { value = RecognizedLine.read(image) }
    val bitmap = remember(image) { image.asImageBitmap() }
    val zoom = rememberZoom()
    SheetBar(T.reader.selectText, trailing = { BarTextButton(T.common.done, onClick = close) })
    BoxWithConstraints(Modifier.fillMaxWidth().fillMaxHeight()) {
        val viewport = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
        remember(viewport, image) { zoom.layOut(viewport, Size(viewport.width, viewport.width * image.height / image.width)) }
        ZoomFrame(zoom, Modifier.fillMaxSize()) {
            Image(bitmap, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
            SelectionContainer { SelectableText(lines.orEmpty(), viewport.width / image.width) }
        }
        if (lines.isNullOrEmpty()) Row(
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 8.dp).background(palette.fill, CircleShape).edged(CircleShape).heightIn(min = Sizes.chip).padding(horizontal = 14.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            if (lines == null) CircularProgressIndicator(Modifier.size(16.dp), palette.text, 2.dp)
            Text(if (lines == null) T.reader.lookingForText else T.reader.noTextWasFoundOn, style = Fonts.footnote.semibold)
        }
    }
}

/** Places invisible text over the recognized lines, so that the system can select it. */
@Composable
private fun SelectableText(lines: List<RecognizedLine>, scale: Float) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    Layout({
        lines.forEach { line ->
            val style = remember(line, scale, density) {
                with(density) {
                    val lineHeight = line.thickness * scale
                    val baseStyle = TextStyle(Color.Transparent, (lineHeight * 0.8f).toSp(), lineHeight = lineHeight.toSp())
                    // Stretches the text to its width on the page.
                    val width = measurer.measure(line.text.trimEnd(), baseStyle, softWrap = false, maxLines = 1).size.width
                    baseStyle.copy(letterSpacing = ((line.length * scale - width) / line.text.trimEnd().length.coerceAtLeast(1)).toSp())
                }
            }
            Text(line.text, style = style, softWrap = false)
        }
    }) { measurables, constraints ->
        val placeables = measurables.mapIndexed { index, text -> text.measure(Constraints.fixed((lines[index].length * scale).roundToInt().coerceAtLeast(1), (lines[index].thickness * scale).roundToInt().coerceAtLeast(1))) }
        layout(constraints.maxWidth, constraints.maxHeight) {
            placeables.forEachIndexed { index, placeable ->
                val line = lines[index]
                placeable.placeWithLayer((line.start.x * scale).roundToInt(), (line.start.y * scale).roundToInt()) {
                    transformOrigin = TransformOrigin(0f, 0f)
                    rotationZ = line.angle
                }
            }
        }
    }
}

/** A line of text on a page. [start] is its top left corner, and [angle] its direction. */
private class RecognizedLine(val text: String, val start: Offset, val length: Float, val thickness: Float, val angle: Float) {
    companion object {
        /** The most likely script comes first. The others also recognize Latin letters. */
        private val scripts = listOf(
            { TextRecognizerOptions.DEFAULT_OPTIONS }, { JapaneseTextRecognizerOptions.Builder().build() },
            { KoreanTextRecognizerOptions.Builder().build() }, { ChineseTextRecognizerOptions.Builder().build() },
        )

        /** Recognizes text on the device, without Google Play services. */
        suspend fun read(image: Bitmap): List<RecognizedLine> {
            var best: FoundText? = null
            var bestScore = 0f
            for (script in scripts) {
                val found = try { read(image, script()) } catch (e: CancellationException) { throw e } catch (e: Exception) {
                    Logbook.add(LogLevel.WARNING, LogArea.READER, "The text of a page couldn't be recognized: ${e.logText}")
                    null
                } ?: continue
                // Counts the letters weighted by confidence. With the wrong script the result is low.
                val lines = found.textBlocks.flatMap { it.lines }
                val letters = lines.sumOf { it.text.length }
                val score = lines.map { it.confidence * it.confidence * it.text.length }.sum()
                if (score > bestScore * 1.1f) {
                    best = found
                    bestScore = score
                }
                if (letters >= 12 && score > letters * 0.7f) break
            }
            return best?.textBlocks.orEmpty().flatMap { block ->
                block.lines.mapIndexedNotNull { index, line ->
                    val corners = line.cornerPoints?.map { Offset(it.x.toFloat(), it.y.toFloat()) } ?: return@mapIndexedNotNull null
                    val topEdge = corners[1] - corners[0]
                    val leftEdge = corners[3] - corners[0]
                    val end = if (index == block.lines.lastIndex) "\n" else if (line.text.last().isIdeographic()) "" else " "
                    RecognizedLine(line.text + end, corners[0], topEdge.getDistance(), leftEdge.getDistance(), Math.toDegrees(kotlin.math.atan2(topEdge.y, topEdge.x).toDouble()).toFloat())
                }
            }
        }
        private fun Char.isIdeographic() = Character.isIdeographic(code) || this in '぀'..'ヿ'

        private suspend fun read(image: Bitmap, options: com.google.mlkit.vision.text.TextRecognizerOptionsInterface): FoundText {
            // Initialized here, as it would slow down the start of the app otherwise.
            if (!isReady) MlKit.initialize(VendettaApp.context)
            isReady = true
            return TextRecognition.getClient(options).use { it.process(InputImage.fromBitmap(image, 0)).result() }
        }
        private var isReady = false

        private suspend fun <T> Task<T>.result(): T = suspendCancellableCoroutine { continuation ->
            addOnSuccessListener { continuation.resume(it) }
            addOnFailureListener { continuation.resumeWithException(it) }
        }
    }
}
