package party.cleo.vendetta.reader

import android.graphics.drawable.AnimatedImageDrawable
import android.widget.ImageView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.min
import kotlin.math.roundToInt

/** In pieces, because a long strip is too tall for the GPU. They meet without a gap. */
@Composable
fun SlicedPicture(picture: Picture) = Canvas(Modifier.fillMaxSize()) {
    // On whole pixels, or a thin line shows between slices.
    fun edge(slice: Int) = (size.height * min(slice * Picture.SLICE.toFloat() / picture.size.height, 1f)).roundToInt()
    picture.slices.forEachIndexed { index, slice ->
        drawImage(slice, dstOffset = IntOffset(0, edge(index)), dstSize = IntSize(size.width.roundToInt(), edge(index + 1) - edge(index)))
    }
}

@Composable
fun MovingPicture(animation: AnimatedImageDrawable) = AndroidView(
    { ImageView(it).apply { scaleType = ImageView.ScaleType.FIT_XY } }, Modifier.fillMaxSize(),
    onRelease = {
        animation.stop()
        it.setImageDrawable(null)
    },
) {
    it.setImageDrawable(animation)
    animation.start()
}
