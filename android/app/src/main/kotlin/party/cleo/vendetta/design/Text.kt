package party.cleo.vendetta.design

import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text as MaterialText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import party.cleo.vendetta.settings.AppSettings

/** Words, or bars as long as they are while they only stand for others. Used everywhere instead of Material's. */
@Composable
fun Text(
    text: String, modifier: Modifier = Modifier, color: Color = Color.Unspecified, autoSize: TextAutoSize? = null, fontSize: TextUnit = TextUnit.Unspecified, fontWeight: FontWeight? = null, textDecoration: TextDecoration? = null,
    textAlign: TextAlign? = null, overflow: TextOverflow = TextOverflow.Clip, softWrap: Boolean = true, maxLines: Int = Int.MAX_VALUE, minLines: Int = 1, style: TextStyle = LocalTextStyle.current,
) {
    val style = style.readable()
    if (!LocalIsLoading.current) return MaterialText(
        text, modifier, color, autoSize, fontSize, fontWeight = fontWeight, textDecoration = textDecoration, textAlign = textAlign, overflow = overflow, softWrap = softWrap, maxLines = maxLines, minLines = minLines, style = style,
    )
    val lines = remember { mutableStateOf<TextLayoutResult?>(null) }
    MaterialText(
        text, modifier.bars(lines, palette.placeholderColor), color, autoSize, fontSize, fontWeight = fontWeight, textDecoration = textDecoration, textAlign = textAlign, overflow = overflow, softWrap = softWrap, maxLines = maxLines, minLines = minLines, style = style,
        onTextLayout = { lines.value = it },
    )
}

/** With what is bold or slanted in it. */
@Composable
fun Text(
    text: AnnotatedString, modifier: Modifier = Modifier, color: Color = Color.Unspecified, overflow: TextOverflow = TextOverflow.Clip, maxLines: Int = Int.MAX_VALUE,
    onTextLayout: (TextLayoutResult) -> Unit = {}, style: TextStyle = LocalTextStyle.current,
) {
    val style = style.readable()
    val isLoading = LocalIsLoading.current
    val lines = remember { mutableStateOf<TextLayoutResult?>(null) }
    MaterialText(text, if (isLoading) modifier.bars(lines, palette.placeholderColor) else modifier, color, overflow = overflow, maxLines = maxLines, style = style, onTextLayout = {
        if (isLoading) lines.value = it
        onTextLayout(it)
    })
}

/** Small and thin letters are the first to get lost between the dots of an E-Ink screen. */
private fun TextStyle.readable(): TextStyle {
    if (!isEink) return this
    val weight = fontWeight ?: FontWeight.Normal
    val isSmall = fontSize.isSp && fontSize.value < 15
    return copy(
        fontSize = if (isSmall) (fontSize.value + 1).sp else fontSize, lineHeight = if (isSmall && lineHeight.isSp) (lineHeight.value + 1).sp else lineHeight,
        fontWeight = if (AppSettings.options.boldText) FontWeight((weight.weight + 300).coerceAtMost(900)) else if (isSmall && weight < FontWeight.Medium) FontWeight.Medium else weight,
    )
}

private fun Modifier.bars(lines: State<TextLayoutResult?>, color: Color) = drawWithContent {
    val text = lines.value ?: return@drawWithContent
    for (line in 0 until text.lineCount) {
        val left = text.getLineLeft(line)
        val right = text.getLineRight(line)
        val top = text.getLineTop(line)
        val bottom = text.getLineBottom(line)
        val height = (bottom - top) * 0.62f
        drawRoundRect(color, Offset(left, (top + bottom - height) / 2), Size(right - left, height), CornerRadius(height / 4), if (isEink) Stroke(1.dp.toPx()) else Fill)
    }
}
