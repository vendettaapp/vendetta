package tachiyomi.decoder

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Rect
import java.io.InputStream

/** Mihon's own decoder, which some extensions use to read a page tile by tile. */
class ImageDecoder private constructor(private val image: Bitmap) {
    val width = image.width
    val height = image.height

    fun decode(region: Rect = Rect(0, 0, width, height), sampleSize: Int = 1): Bitmap {
        val part = Bitmap.createBitmap(image, region.left, region.top, region.right - region.left, region.bottom - region.top)
        if (sampleSize <= 1) return part
        return Bitmap.createScaledBitmap(part, (part.width - 1) / sampleSize + 1, (part.height - 1) / sampleSize + 1, true)
    }

    fun recycle() = image.recycle()

    companion object {
        @Suppress("UNUSED_PARAMETER")
        fun newInstance(stream: InputStream, cropBorders: Boolean = false, displayProfile: ByteArray? = null): ImageDecoder? =
            BitmapFactory.decodeStream(stream)?.let(::ImageDecoder)
    }
}
