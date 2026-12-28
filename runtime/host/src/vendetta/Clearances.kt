package vendetta

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.Interceptor
import okhttp3.Response

/** The cookies that a site set after the user completed its check. They are only valid with the user agent that completed it. */
class Clearance(json: JsonObject) {
    val domain = json.getValue("domain").jsonPrimitive.content
    val userAgent = json.getValue("userAgent").jsonPrimitive.content
    val cookies = json.getValue("cookies").jsonObject.mapValues { it.value.jsonPrimitive.content }

    fun covers(host: String) = host == domain || host.endsWith(".$domain")
}

object Clearances {
    @Volatile
    var current: List<Clearance> = emptyList()
}

/** Adds a site's clearance to every request to that site, including redirects. */
class ClearanceInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val clearance = Clearances.current.firstOrNull { it.covers(request.url.host) } ?: return chain.proceed(request)
        val otherCookies = request.header("Cookie").orEmpty().split("; ")
            .filter { it.isNotEmpty() && it.substringBefore('=') !in clearance.cookies }
        return chain.proceed(
            request
                .newBuilder()
                .header("Cookie", (otherCookies + clearance.cookies.map { "${it.key}=${it.value}" }).joinToString("; "))
                .header("User-Agent", clearance.userAgent)
                .build(),
        )
    }
}
