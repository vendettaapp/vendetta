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

/** Cookies on their way between `Cookies` and WebKit. Either side tells the other what it deleted as one that has expired. */
internal object PageCookies {
    fun of(address: HttpUrl?): JsonArray =
        buildJsonArray {
            if (address == null) return@buildJsonArray
            for (cookie in Cookies.takeDeleted(address) + Cookies.loadForRequest(address)) add(buildJsonObject {
                put("name", cookie.name)
                put("value", cookie.value)
                put("domain", if (cookie.hostOnly) cookie.domain else ".${cookie.domain}")
                put("path", cookie.path)
                put("secure", cookie.secure)
                if (cookie.persistent) put("expires", maxOf(cookie.expiresAt, 0))
            })
        }

    fun keep(cookies: JsonArray) {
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
                // A cookie that browsers take and OkHttp doesn't.
            }
        }
    }
}
