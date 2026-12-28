package vendetta

import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.Interceptor
import okhttp3.Response
import java.io.IOException

/** Tells the app about every request of a source. It decides what of it belongs in its log. */
class RequestReporter : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val startedAt = System.nanoTime()
        fun report(status: Int?, size: Long?, error: String?) = WebPages.report(buildJsonObject {
            put("do", "request")
            put("method", request.method)
            put("url", request.url.toString())
            put("milliseconds", (System.nanoTime() - startedAt) / 1_000_000)
            put("status", status)
            put("size", size)
            put("error", error)
        })
        return try {
            // Without `networkResponse`, it comes from the cache.
            chain.proceed(request).also { if (it.networkResponse != null) report(it.code, it.body.contentLength().takeIf { size -> size >= 0 }, null) }
        } catch (e: IOException) {
            // The app doesn't need the result anymore.
            if (!chain.call().isCanceled()) report(null, null, e.toString())
            throw e
        }
    }
}
