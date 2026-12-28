package tachiyomi.decoder

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Rect
import java.io.InputStream

/** Replaces Mihon's decoder of the same name, which some extensions use to decode a page in tiles. */
class ImageDecoder private constructor(private val image: Bitmap) {
    val width = image.width
    val height = image.height

    fun decode(region: Rect = Rect(0, 0, width, height), sampleSize: Int = 1): Bitmap {
        val tile = Bitmap.createBitmap(image, region.left, region.top, region.right - region.left, region.bottom - region.top)
        if (sampleSize <= 1) return tile
        return Bitmap.createScaledBitmap(tile, (tile.width - 1) / sampleSize + 1, (tile.height - 1) / sampleSize + 1, true)
    }

    fun recycle() = image.recycle()

    companion object {
        @Suppress("UNUSED_PARAMETER")
        fun newInstance(stream: InputStream, cropBorders: Boolean = false, displayProfile: ByteArray? = null): ImageDecoder? =
            BitmapFactory.decodeStream(stream)?.let(::ImageDecoder)
    }
}
