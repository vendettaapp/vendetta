package vendetta

import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl

/**
 * The cookie store that requests, sources and hidden web pages share, as on Android. In memory only.
 * WebKit has a store of its own, which `PageCookies` keeps in sync with this one.
 */
object Cookies : CookieJar {
    private data class Key(val name: String, val domain: String, val isHostOnly: Boolean, val path: String)

    private val Cookie.key get() = Key(name, domain, hostOnly, path)
    private val Cookie.isExpired get() = expiresAt <= System.currentTimeMillis()

    private val cookies = LinkedHashMap<Key, Cookie>()
    /** Cookies deleted here that WebKit's store may still have. */
    private val deletedCookies = LinkedHashMap<Key, Cookie>()

    @Synchronized
    override fun loadForRequest(url: HttpUrl): List<Cookie> {
        cookies.values.removeIf { it.isExpired }
        return cookies.values.filter { it.matches(url) }
    }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) = cookies.forEach { set(it) }

    /** Stores [cookie]. An expired cookie deletes the stored one, which is how sites and sources delete cookies. */
    @Synchronized
    fun set(cookie: Cookie, isFromPage: Boolean = false) {
        cookies.remove(cookie.key)
        deletedCookies.remove(cookie.key)
        if (!cookie.isExpired) cookies[cookie.key] = cookie
        else if (!isFromPage) deletedCookies[cookie.key] = cookie
    }

    /** Returns the cookies for [url] that were deleted since the last call. */
    @Synchronized
    fun takeDeleted(url: HttpUrl): List<Cookie> =
        deletedCookies.values.filter { it.matches(url) }.onEach { deletedCookies.remove(it.key) }

    /** Deletes the cookies that match [predicate] and returns whether there were any. */
    @Synchronized
    fun removeAll(predicate: (Cookie) -> Boolean = { true }): Boolean {
        val matching = cookies.values.filter(predicate)
        for (cookie in matching) set(cookie.newBuilder().expiresAt(0).build())
        return matching.isNotEmpty()
    }

    @Synchronized
    fun hasCookies() = cookies.values.any { !it.isExpired }
}
