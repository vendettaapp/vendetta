package party.cleo.vendetta.app

import android.webkit.CookieManager
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl

/** The cookies of Android's web views. */
object WebCookies : CookieJar {
    private val passes = listOf("cf_clearance", "__cf_bm", "_cfuvid")

    /** Missing on devices without a web view. */
    private val manager by lazy { runCatching { CookieManager.getInstance() }.getOrNull() }

    private fun all(url: HttpUrl) = manager?.getCookie(url.toString()).orEmpty().split("; ").filter { it.isNotEmpty() }

    /** What a site gave for answering its check, or nothing. */
    fun pass(url: HttpUrl): List<String> =
        all(url).filter { it.substringBefore('=') in passes }.takeIf { found -> found.any { it.startsWith("cf_clearance=") } }.orEmpty()

    override fun loadForRequest(url: HttpUrl) = all(url).mapNotNull { Cookie.parse(url, it) }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        cookies.forEach { manager?.setCookie(url.toString(), it.toString()) }
    }

    fun flush() { manager?.flush() }
    fun clear() {
        manager?.removeAllCookies(null)
        manager?.flush()
    }
}
