package party.cleo.vendetta.app

import java.io.IOException
import okhttp3.Interceptor
import okhttp3.Request
import okhttp3.Response
import okio.Buffer
import party.cleo.vendetta.core.LogOption
import party.cleo.vendetta.core.RequestRecord
import party.cleo.vendetta.core.isRecording
import party.cleo.vendetta.core.logRequest

/** Logs the requests of the app and of sources. The core sees its own ones, which have this as their tag. */
object RequestLog : Interceptor {
    private const val MOST_BYTES = 20_000L

    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        if (request.tag(RequestLog::class) != null) return chain.proceed(request)
        val startedAt = System.nanoTime()
        val response = try { chain.proceed(request) } catch (e: IOException) {
            // Nobody needs it anymore.
            if (!chain.call().isCanceled()) log(request, startedAt, null, e)
            throw e
        }
        // What comes from the cache is no request.
        if (response.networkResponse != null) log(request, startedAt, response, null)
        return response
    }

    private fun log(request: Request, startedAt: Long, response: Response?, error: IOException?) {
        val hasContents = isRecording(LogOption.NETWORK_CONTENTS)
        // Most are fine, and there can be hundreds of pictures while scrolling.
        if (!hasContents && !isRecording(LogOption.NETWORK_REQUESTS) && response != null && response.code < 400) return
        val isText = response?.body?.contentType()?.let { it.type == "text" || it.subtype.contains("json") || it.subtype.contains("xml") || it.subtype.contains("javascript") } == true
        val size = response?.body?.contentLength()?.takeIf { it >= 0 }
        logRequest(
            RequestRecord(
                request.method, request.url.toString(), ((System.nanoTime() - startedAt) / 1_000_000).toULong(), response?.code?.toUShort(), error?.let { it.javaClass.simpleName }, size?.toULong(),
                sentHeaders = if (hasContents) request.headers.toMap() else emptyMap(),
                sentBody = if (hasContents) request.body?.takeIf { !it.isOneShot() && !it.isDuplex() && it.contentLength() in 0..MOST_BYTES }?.let { Buffer().also(it::writeTo).readByteArray() } else null,
                headers = if (hasContents) response?.headers?.toMap().orEmpty() else emptyMap(),
                // Pictures aren't of use here, and a page of text has to be read again by whoever asked.
                body = if (hasContents && isText) response.peekBody(MOST_BYTES).bytes() else null,
            ),
        )
    }
}
