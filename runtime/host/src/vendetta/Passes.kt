package vendetta

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.Interceptor
import okhttp3.Response

/** What a site gave the user for answering its check. It only works together with the browser name it was given to. */
class Pass(from: JsonObject) {
    val domain = from.getValue("domain").jsonPrimitive.content
    val userAgent = from.getValue("userAgent").jsonPrimitive.content
    val cookies = from.getValue("cookies").jsonObject.mapValues { it.value.jsonPrimitive.content }

    fun covers(host: String) = host == domain || host.endsWith(".$domain")
}

object Passes {
    @Volatile
    var current: List<Pass> = emptyList()
}

/** Sends a site's pass with every request to that site, redirects included. */
class PassInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val pass = Passes.current.firstOrNull { it.covers(request.url.host) } ?: return chain.proceed(request)
        val others = request.header("Cookie").orEmpty().split("; ").filter { it.isNotEmpty() && it.substringBefore('=') !in pass.cookies }
        return chain.proceed(
            request
                .newBuilder()
                .header("Cookie", (others + pass.cookies.map { "${it.key}=${it.value}" }).joinToString("; "))
                .header("User-Agent", pass.userAgent)
                .build(),
        )
    }
}
