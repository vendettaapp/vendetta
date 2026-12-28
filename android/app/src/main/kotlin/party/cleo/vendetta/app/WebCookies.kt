package party.cleo.vendetta.app

import android.webkit.CookieManager
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** The cookies of Android's web views. */
object WebCookies : CookieJar {
    private val CLEARANCE_NAMES = listOf("cf_clearance", "__cf_bm", "_cfuvid")

    /** Missing on devices without a web view. */
    private val manager by lazy { runCatching { CookieManager.getInstance() }.getOrNull() }

    private fun cookiePairs(url: HttpUrl) = manager?.getCookie(url.toString()).orEmpty().split("; ").filter { it.isNotEmpty() }

    /** What a site gave for answering its check, or nothing. */
    fun clearanceCookies(url: HttpUrl): List<String> =
        cookiePairs(url).filter { it.substringBefore('=') in CLEARANCE_NAMES }.takeIf { found -> found.any { it.startsWith("cf_clearance=") } }.orEmpty()

    override fun loadForRequest(url: HttpUrl) = cookiePairs(url).mapNotNull { Cookie.parse(url, it) }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        cookies.forEach { manager?.setCookie(url.toString(), it.toString()) }
    }

    /** Android only lists the names of a site's cookies, not for which of its domains they are. Setting them as expired for each deletes them. */
    fun deleteFor(address: String) {
        val url = address.toHttpUrlOrNull() ?: return
        val parts = url.host.split('.')
        val domains = (0..parts.size - 2).map { parts.drop(it).joinToString(".") }
        for (name in cookiePairs(url).map { it.substringBefore('=') }) {
            manager?.setCookie(address, "$name=; Max-Age=0; Path=/")
            for (domain in domains) manager?.setCookie(address, "$name=; Max-Age=0; Path=/; Domain=$domain")
        }
        flush()
    }
    fun flush() { manager?.flush() }
    fun clear() {
        manager?.removeAllCookies(null)
        manager?.flush()
    }
}
