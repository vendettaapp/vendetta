package vendetta

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlinx.serialization.json.put
import okhttp3.Cookie
import okhttp3.HttpUrl

/** Syncs cookies between `Cookies` and WebKit, as JSON. Deleted cookies are sent as expired ones, in both directions. */
internal object PageCookies {
    fun toJson(url: HttpUrl?): JsonArray =
        buildJsonArray {
            if (url == null) return@buildJsonArray
            for (cookie in Cookies.takeDeleted(url) + Cookies.loadForRequest(url)) add(buildJsonObject {
                put("name", cookie.name)
                put("value", cookie.value)
                put("domain", if (cookie.hostOnly) cookie.domain else ".${cookie.domain}")
                put("path", cookie.path)
                put("secure", cookie.secure)
                if (cookie.persistent) put("expires", maxOf(cookie.expiresAt, 0))
            })
        }

    fun save(cookies: JsonArray) {
        for (cookie in cookies.map { it.jsonObject }) {
            val domain = cookie.text("domain")
            val host = domain.removePrefix(".")
            try {
                Cookies.set(
                    Cookie.Builder().name(cookie.text("name")).value(cookie.text("value")).path(cookie.text("path"))
                        .apply { if (domain == host) hostOnlyDomain(host) else domain(host) }
                        .apply { if (cookie.getValue("secure").jsonPrimitive.boolean) secure() }
                        .apply { cookie["expires"]?.let { expiresAt(it.jsonPrimitive.long) } }
                        .build(),
                    isFromPage = true,
                )
            } catch (_: IllegalArgumentException) {
                // Browsers accept some cookies that OkHttp rejects. Those are skipped.
            }
        }
    }
}
