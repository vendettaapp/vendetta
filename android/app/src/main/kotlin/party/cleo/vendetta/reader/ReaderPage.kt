package party.cleo.vendetta.reader

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.IntSize
import kotlin.math.max
import party.cleo.vendetta.core.LeafPart

/** One page of a chapter, as the source sent it. */
@Stable
class ReaderPage(
    val chapter: String,
    /** From 0, as the source sent them. What is remembered goes by this. */
    val place: Int,
    /** Null for a download, which only leaves with its chapter. */
    val url: String?,
    /** Its name on disk. Addresses change with every visit, and some servers reuse them for other chapters. */
    val file: String,
) {
    /** From 0, among those that show. */
    var index by mutableIntStateOf(place)
        private set
    /** One before it went. */
    fun moveUp() { index -= 1 }
    /** It was compared with the hidden pages. */
    var isChecked = false
    /** In pixels. Known as soon as the file is there, and exact once it has been drawn. */
    var size by mutableStateOf<IntSize?>(null)
    /** Its picture has been on screen. */
    var isLoaded by mutableStateOf(false)
    /** How much of it has come, from 0 to 1. Stays 0 when nobody says how large it is. */
    var progress by mutableFloatStateOf(0f)
    /** Goes up when it was thrown away and has to come again. */
    var visit by mutableIntStateOf(0)
    /** Height divided by width. */
    val shape get() = size?.let { it.height.toFloat() / max(it.width, 1) }
}

/** Height divided by width. A usual page until the real one is known. */
fun ReaderPage.shape(part: LeafPart): Float {
    val shape = shape ?: return USUAL_SHAPE
    return when (part) {
        LeafPart.WHOLE -> shape
        LeafPart.LEFT, LeafPart.RIGHT -> shape * 2
        LeafPart.ROTATED -> 1 / shape
    }
}

const val USUAL_SHAPE = 1.45f
