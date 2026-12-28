package party.cleo.vendetta.design

import android.graphics.Bitmap
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import coil3.compose.AsyncImage
import coil3.compose.AsyncImagePainter
import coil3.request.ImageRequest
import coil3.request.transformations
import coil3.transform.Transformation
import party.cleo.vendetta.R
import party.cleo.vendetta.settings.AppSettings

/** Fills its frame with a picture from the network. */
@Composable
fun RemoteImage(
    url: String?, modifier: Modifier = Modifier, /** The longest side, when that isn't what is shown. */ pixels: Int? = null, isBlurred: Boolean = false, /** Stands in for a picture that isn't there. */ @DrawableRes icon: Int = R.drawable.ic_book,
    alignment: Alignment = Alignment.Center, /** One that is here already, until this one is. */ meanwhile: String? = null, /** Over something else, which shows until then. */ isClear: Boolean = false,
    /** Of a series for adults only, which the user may want to have blurred. */ isMature: Boolean = false,
) {
    val back = if (isClear) modifier else modifier.background(palette.fill)
    if (LocalIsLoading.current) return Box(back)
    val context = LocalContext.current
    // parity: settings.blur
    val isHidden = isMature && AppSettings.options.blursMature
    fun request(url: String?) = ImageRequest.Builder(context).data(url).apply {
        if (isHidden) size(40) else if (pixels != null) size(pixels)
        if (isBlurred || isHidden) transformations(Blur)
    }.build()
    val model = remember(url, pixels, isBlurred, isHidden) { request(url) }
    var failed by remember(url) { mutableStateOf(url == null) }
    @Composable
    fun Shown(modifier: Modifier) = AsyncImage(model, null, modifier.fillMaxSize(), onState = { if (it is AsyncImagePainter.State.Error) failed = true }, alignment = alignment, contentScale = ContentScale.Crop)
    // Lists have many of these, so the usual one is a single thing to measure and draw.
    if (!failed && (meanwhile == null || meanwhile == url)) return Shown(back)
    Box(back, Alignment.Center) {
        if (meanwhile != null && meanwhile != url) AsyncImage(remember(meanwhile, pixels, isBlurred, isHidden) { request(meanwhile) }, null, Modifier.fillMaxSize(), alignment = alignment, contentScale = ContentScale.Crop)
        else if (!isClear) Symbol(icon, tint = palette.muted)
        if (!failed) Shown(Modifier)
    }
}

/** For pictures of a few dozen pixels, which get smooth when they are drawn larger. */
private object Blur : Transformation() {
    private const val RADIUS = 5
    override val cacheKey = "blur"

    override suspend fun transform(input: Bitmap, size: coil3.size.Size): Bitmap {
        val width = input.width
        val height = input.height
        var pixels = IntArray(width * height).also { input.getPixels(it, 0, width, 0, 0, width, height) }
        // Each round turns the picture on its side, so an even number has it upright again.
        repeat(4) { pixels = if (it % 2 == 0) spread(pixels, width, height) else spread(pixels, height, width) }
        return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
    }

    /** Each pixel becomes the average of its neighbors in the row. Rows come back as columns. */
    private fun spread(pixels: IntArray, width: Int, height: Int): IntArray {
        val result = IntArray(pixels.size)
        for (y in 0 until height) for (x in 0 until width) {
            var red = 0
            var green = 0
            var blue = 0
            for (near in x - RADIUS..x + RADIUS) {
                val color = pixels[y * width + near.coerceIn(0, width - 1)]
                red += color shr 16 and 255
                green += color shr 8 and 255
                blue += color and 255
            }
            val count = 2 * RADIUS + 1
            result[x * height + y] = 255 shl 24 or (red / count shl 16) or (green / count shl 8) or blue / count
        }
        return result
    }
}
