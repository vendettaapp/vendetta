package party.cleo.vendetta.design

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb

/** From `#rrggbb` or `#rrggbbaa`. */
fun color(hex: String): Color? {
    val digits = hex.removePrefix("#")
    val value = digits.toLongOrNull(16) ?: return null
    return when (digits.length) {
        6 -> Color(0xff000000 or value)
        8 -> Color((value shr 8) or (value and 0xff shl 24))
        else -> null
    }
}

/** `#rrggbb` */
val Color.hex get() = "#%06x".format(toArgb() and 0xffffff)

val Color.isLight get() = 0.299f * red + 0.587f * green + 0.114f * blue > 0.55f
