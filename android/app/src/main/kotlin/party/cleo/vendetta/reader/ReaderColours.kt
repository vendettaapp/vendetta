package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.graphicsLayer
import party.cleo.vendetta.core.ReaderBackdrop
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.design.palette

@Composable
fun ReaderOptions.color(paper: Color?) = when (backdrop) {
        ReaderBackdrop.BLACK -> Color.Black
        ReaderBackdrop.GRAY -> Color(0xff2b2b2b)
        ReaderBackdrop.WHITE -> Color.White
        ReaderBackdrop.SYSTEM -> palette.background
        ReaderBackdrop.PAGE -> paper ?: Color.Black
    }

// parity: reader.colours
fun Modifier.coloured(options: ReaderOptions): Modifier {
    if (!options.grayscale && !options.inverts && options.warmth == 0.0 && options.contrast == 1.0) return this
    val matrix = android.graphics.ColorMatrix()
    if (options.grayscale) matrix.setSaturation(0f)
    val contrast = options.contrast.toFloat()
    if (contrast != 1f) {
        // Away from the middle, or towards it.
        val shift = 127.5f * (1 - contrast)
        matrix.postConcat(android.graphics.ColorMatrix(floatArrayOf(contrast, 0f, 0f, 0f, shift, 0f, contrast, 0f, 0f, shift, 0f, 0f, contrast, 0f, shift, 0f, 0f, 0f, 1f, 0f)))
    }
    if (options.inverts) matrix.postConcat(android.graphics.ColorMatrix(floatArrayOf(-1f, 0f, 0f, 0f, 255f, 0f, -1f, 0f, 0f, 255f, 0f, 0f, -1f, 0f, 255f, 0f, 0f, 0f, 1f, 0f)))
    val warmth = options.warmth.toFloat()
    matrix.postConcat(android.graphics.ColorMatrix().apply { setScale(1f, 1 - 0.25f * warmth, 1 - 0.6f * warmth, 1f) })
    val filter = ColorFilter.colorMatrix(ColorMatrix(matrix.array))
    return graphicsLayer { colorFilter = filter }
}
