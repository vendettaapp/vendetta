package party.cleo.vendetta.reader

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.drawable.AnimatedImageDrawable
import android.widget.ImageView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round
import kotlin.math.roundToInt
import party.cleo.vendetta.core.imagePasses
import party.cleo.vendetta.core.shouldDrawAhead

/** Shows a decoded page as slices, as a long strip is too tall for a single texture. [zoomedWidth] is its width on the screen, or 0 without zoom.
 * [isMagnified] tells whether something around it enlarges it. */
@Composable
fun SlicedImage(decodedPage: DecodedPage, zoomedWidth: () -> Float = { 0f }, isMagnified: () -> Boolean = { false }) {
    val currentWidth by rememberUpdatedState(zoomedWidth)
    // In steps, as it would be drawn again in every frame of a zoom.
    val steppedWidth by remember { derivedStateOf { round(currentWidth() / 100) * 100 } }
    // The layer keeps the drawing. An enlarged page would be blurred by that.
    Canvas(Modifier.fillMaxSize().graphicsLayer {
        val isEnlarged = steppedWidth >= size.width + 100 || isMagnified()
        val drawsAhead = !isEnlarged && shouldDrawAhead(decodedPage.size.width.toDouble(), size.width.toDouble(), size.height.toDouble())
        compositingStrategy = if (drawsAhead) CompositingStrategy.Offscreen else CompositingStrategy.Auto
    }) {
        val width = size.width.roundToInt().toFloat()
        // Rounded to whole pixels. Otherwise a thin line would be visible between slices.
        fun edge(slice: Int) = round(size.height * min(slice * DecodedPage.SLICE_HEIGHT.toFloat() / decodedPage.size.height, 1f))
        drawIntoCanvas { canvas ->
            decodedPage.slices.forEachIndexed { index, slice ->
                canvas.nativeCanvas.drawEvenly(slice.asAndroidBitmap(), RectF(0f, edge(index), width, edge(index + 1)), zoom = max(steppedWidth / width, 1f))
            }
        }
    }
}

/** Draws an image so that dotted grays don't get wavy patterns when it shrinks. The canvas is shown enlarged by [zoom]. */
// parity: reader.even-grays
fun Canvas.drawEvenly(image: Bitmap, target: RectF, zoom: Float = 1f) {
    val paint = Paint().apply {
        isFilterBitmap = true
        // The offsets are smaller than half a pixel, so without this the edges stay in the same place.
        isAntiAlias = false
    }
    for (pass in imagePasses((image.width / (target.width() * zoom)).toDouble())) {
        paint.alpha = (pass.opacity * 255).roundToInt()
        drawBitmap(image, null, RectF(target).apply { offset(pass.x.toFloat() / zoom, pass.y.toFloat() / zoom) }, paint)
    }
}

/** Only Android 9 and later decode animated pages, so there is no animation to pass on older versions. */
@SuppressLint("NewApi")
@Composable
fun AnimatedImage(animation: AnimatedImageDrawable) = AndroidView(
    { ImageView(it).apply { scaleType = ImageView.ScaleType.FIT_XY } }, Modifier.fillMaxSize(),
    onRelease = {
        animation.stop()
        it.setImageDrawable(null)
    },
) {
    it.setImageDrawable(animation)
    animation.start()
}
