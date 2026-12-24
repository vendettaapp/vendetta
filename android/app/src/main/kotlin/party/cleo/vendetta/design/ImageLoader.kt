package party.cleo.vendetta.design

import android.content.Context
import androidx.compose.foundation.layout.size
import androidx.core.net.toUri
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.ResponseBody
import okio.Buffer
import okio.Path.Companion.toOkioPath
import party.cleo.vendetta.app.Connection
import party.cleo.vendetta.app.Web
import party.cleo.vendetta.app.answer
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.sources.ExtensionImages
import party.cleo.vendetta.sources.SourceAccess

/** Downloads images, shrinks them to the size they are shown at, and keeps both forms. */
fun imageLoader(context: Context) = ImageLoader.Builder(context)
    .components {
        add(ExtensionImages.Factory)
        add(OkHttpNetworkFetcherFactory(callFactory = { SourceAccess.client }))
    }
    .diskCache { DiskCache.Builder().directory(File(context.cacheDir, "images").toOkioPath()).maxSizeBytes(500L shl 20).build() }
    .crossfade(150)
    .build()

/** A picture as its site sent it. */
suspend fun download(address: String, client: OkHttpClient = SourceAccess.client, /** From 0 to 1, for servers that say how much there is. */ progress: ((Float) -> Unit)? = null): ByteArray {
    if (address.startsWith("${ExtensionImages.SCHEME}:")) return ExtensionImages.load(address)
    val uri = address.toUri()
    if (uri.scheme == "file") return withContext(Dispatchers.IO) { File(uri.path!!).readBytes() }
    try {
        val answer = client.newCall(Request.Builder().url(address).build()).answer()
        return withContext(Dispatchers.IO) {
            answer.use {
                if (Web.isCheck(it)) throw CoreException.Challenge(it.request.url.toString())
                if (!it.isSuccessful) throw CoreException.Http(it.code.toUShort())
                it.body.bytes(progress)
            }
        }
    } catch (e: IOException) { throw CoreException.Network(e.message ?: e.javaClass.simpleName, Connection.isOffline) }
}

private fun ResponseBody.bytes(progress: ((Float) -> Unit)?): ByteArray {
    val size = contentLength()
    if (progress == null || size <= 0) return bytes()
    val all = Buffer()
    var told = 0f
    source().use { source ->
        while (source.read(all, 16_384) >= 0) {
            val part = all.size.toFloat() / size
            if (part < told + 0.02f) continue
            told = part
            progress(part.coerceAtMost(1f))
        }
    }
    return all.readByteArray()
}
