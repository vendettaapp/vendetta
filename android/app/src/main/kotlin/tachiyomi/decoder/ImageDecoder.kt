package tachiyomi.decoder

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Rect
import java.io.IOException
import java.io.InputStream

/** Mihon's own decoder, which some sources use to read a page, or parts of it. Here Android does the work, and unpacks only what is asked for. */
class ImageDecoder private constructor(private val data: ByteArray, val width: Int, val height: Int) {
    private val parts = lazy {
        try {
            @Suppress("DEPRECATION") // The other one came with Android 12.
            BitmapRegionDecoder.newInstance(data, 0, data.size, false)
        } catch (_: IOException) {
            null // A kind that Android only reads whole.
        }
    }

    fun decode(region: Rect = Rect(0, 0, width, height), sampleSize: Int = 1): Bitmap {
        val options = BitmapFactory.Options().apply { inSampleSize = sampleSize }
        val isWhole = region.left == 0 && region.top == 0 && region.right == width && region.bottom == height
        if (!isWhole) parts.value?.let { return it.decodeRegion(region, options) ?: throw IOException("This part can't be read.") }
        val whole = BitmapFactory.decodeByteArray(data, 0, data.size, options) ?: throw IOException("This picture can't be read.")
        if (isWhole) return whole
        val step = maxOf(sampleSize, 1)
        return Bitmap.createBitmap(whole, region.left / step, region.top / step, maxOf(region.width() / step, 1), maxOf(region.height() / step, 1))
    }

    fun recycle() { if (parts.isInitialized()) parts.value?.recycle() }

    companion object {
        @Suppress("UNUSED_PARAMETER")
        fun newInstance(stream: InputStream, cropBorders: Boolean = false, displayProfile: ByteArray? = null): ImageDecoder? {
            val data = stream.readBytes()
            val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(data, 0, data.size, size)
            return if (size.outWidth > 0 && size.outHeight > 0) ImageDecoder(data, size.outWidth, size.outHeight) else null
        }
    }
}
