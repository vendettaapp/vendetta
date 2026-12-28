package party.cleo.vendetta.reader

import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.graphicsLayer
import party.cleo.vendetta.core.ReaderBackground
import party.cleo.vendetta.core.ReaderOptions
import party.cleo.vendetta.design.palette

@Composable
fun ReaderOptions.backgroundColor(paperColor: Color?) = when (background) {
        ReaderBackground.BLACK -> Color.Black
        ReaderBackground.GRAY -> Color(0xff2b2b2b)
        ReaderBackground.WHITE -> Color.White
        ReaderBackground.SYSTEM -> palette.background
        ReaderBackground.PAGE -> paperColor ?: Color.Black
    }

/** Inverts the brightness and keeps the hue. Applied twice, it restores the original. */
private val InvertedMatrix = android.graphics.ColorMatrix(floatArrayOf(
    0.574f, -1.430f, -0.144f, 0f, 255f, -0.426f, -0.430f, -0.144f, 0f, 255f, -0.426f, -1.430f, 0.856f, 0f, 255f, 0f, 0f, 0f, 1f, 0f,
))
fun Modifier.inverted(isOn: Boolean) = if (isOn) graphicsLayer { colorFilter = ColorFilter.colorMatrix(ColorMatrix(InvertedMatrix.array)) } else this
/** The inverted color. Unlike [Modifier.inverted] it also inverts the hue, which doesn't matter for paper. */
val Color.inverted get() = Color(1 - red, 1 - green, 1 - blue)

// parity: reader.colours
fun Modifier.colorFilters(options: ReaderOptions): Modifier {
    if (!options.isGrayscale && !options.invertsAll() && options.warmth == 0.0 && options.contrast == 1.0) return this
    val matrix = android.graphics.ColorMatrix()
    if (options.isGrayscale) matrix.setSaturation(0f)
    val contrast = options.contrast.toFloat()
    if (contrast != 1f) {
        // Moves all values away from the middle gray, or towards it.
        val shift = 127.5f * (1 - contrast)
        matrix.postConcat(android.graphics.ColorMatrix(floatArrayOf(contrast, 0f, 0f, 0f, shift, 0f, contrast, 0f, 0f, shift, 0f, 0f, contrast, 0f, shift, 0f, 0f, 0f, 1f, 0f)))
    }
    if (options.invertsAll()) matrix.postConcat(InvertedMatrix)
    val warmth = options.warmth.toFloat()
    matrix.postConcat(android.graphics.ColorMatrix().apply { setScale(1f, 1 - 0.25f * warmth, 1 - 0.6f * warmth, 1f) })
    val filter = ColorFilter.colorMatrix(ColorMatrix(matrix.array))
    return graphicsLayer { colorFilter = filter }
}
