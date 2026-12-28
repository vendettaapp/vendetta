package party.cleo.vendetta.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.app.T
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.core.ReaderScope
import party.cleo.vendetta.core.SettingsPage
import party.cleo.vendetta.design.Sizes
import party.cleo.vendetta.design.group
import party.cleo.vendetta.design.isEink
import party.cleo.vendetta.reader.colorFilters

/** How the app looks on the screen of an e-reader, with a page to see what the settings do on this one. */
// parity: app.eink
@Composable
fun EinkScreen() = FormScreen(T.settings.eink, FormKind.Page(SettingsPage.EINK), null) {
    if (isEink) group(T.settings.samplePage) { row { SamplePage() } }
}

/** A light, a usual and a dark drawing, with small letters in each. */
@Composable
private fun SamplePage() {
    val measurer = rememberTextMeasurer()
    val words = T.settings.sampleWords
    val core = app.core
    val options = remember(AppSettings.revision, ReaderSettings.revision) { core.logErrors { readerOptions(ReaderScope.All) }?.onEink(AppSettings.options.pageContrast) } ?: return
    Box(Modifier.fillMaxWidth().padding(Sizes.margin).border(1.dp, Color.Black).aspectRatio(0.8f).colorFilters(options)) {
        Canvas(Modifier.fillMaxSize()) {
            drawRect(Color.White)
            val gap = 10.dp.toPx()
            val high = (size.height - 4 * gap) / 3
            listOf(LIGHT, USUAL, DARK).forEachIndexed { index, shades ->
                panel(Rect(Offset(gap, gap + index * (high + gap)), Size(size.width - 2 * gap, high)), shades, words, measurer)
            }
        }
    }
}

/** The sky, the moon, hills from far to near, and the lines. */
private val LIGHT = listOf(0xffffffff, 0xfff2f2f2, 0xffe6e6e6, 0xffd6d6d6, 0xffc4c4c4, 0xff8c8c8c)
private val USUAL = listOf(0xffe0e0e0, 0xffffffff, 0xffb4b4b4, 0xff848484, 0xff505050, 0xff101010)
private val DARK = listOf(0xff262626, 0xffb0b0b0, 0xff383838, 0xff1e1e1e, 0xff0c0c0c, 0xff585858)

private fun DrawScope.panel(at: Rect, shades: List<Long>, words: String, measurer: TextMeasurer) = clipRect(at.left, at.top, at.right, at.bottom) {
    val colors = shades.map(::Color)
    drawRect(colors[0], at.topLeft, at.size)
    drawCircle(colors[1], at.height * 0.2f, Offset(at.left + at.width * 0.78f, at.top + at.height * 0.3f))
    for (hill in 0..2) {
        val top = at.top + at.height * (0.5f + 0.16f * hill)
        val path = Path().apply {
            moveTo(at.left, top + at.height * 0.1f)
            cubicTo(at.left + at.width * (0.2f + 0.1f * hill), top - at.height * 0.25f, at.left + at.width * (0.45f + 0.1f * hill), top + at.height * 0.3f, at.right, top - at.height * 0.05f)
            lineTo(at.right, at.bottom)
            lineTo(at.left, at.bottom)
            close()
        }
        drawPath(path, colors[2 + hill])
        drawPath(path, colors[5], style = Stroke(1.dp.toPx()))
    }
    val text = measurer.measure(words, TextStyle(color = Color.Black, fontSize = 11.sp, fontWeight = FontWeight.Medium))
    val room = 10.dp.toPx()
    val bubble = Size(text.size.width + 2 * room, text.size.height + 1.2f * room)
    val corner = Offset(at.left + at.width * 0.06f, at.top + at.height * 0.12f)
    drawRoundRect(Color.White, corner, bubble, CornerRadius(bubble.height / 2))
    drawRoundRect(Color.Black, corner, bubble, CornerRadius(bubble.height / 2), Stroke(1.dp.toPx()))
    drawText(text, topLeft = corner + Offset(room, 0.6f * room))
    drawRect(Color.Black, at.topLeft, at.size, style = Stroke(3.dp.toPx()))
}
