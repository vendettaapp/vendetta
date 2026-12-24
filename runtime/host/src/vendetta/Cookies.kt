package vendetta

import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl

/**
 * The one place for cookies, as on Android: what sites give, what sources set themselves, and what hidden pages have.
 * WebKit keeps its own, which `PageCookies` brings in line. In memory only.
 */
object Cookies : CookieJar {
    private data class Key(val name: String, val domain: String, val isExact: Boolean, val path: String)

    private val Cookie.key get() = Key(name, domain, hostOnly, path)
    private val Cookie.isGone get() = expiresAt <= System.currentTimeMillis()

    private val kept = LinkedHashMap<Key, Cookie>()
    /** Deleted here, and maybe still there for the pages. */
    private val deleted = LinkedHashMap<Key, Cookie>()

    @Synchronized
    override fun loadForRequest(url: HttpUrl): List<Cookie> {
        kept.values.removeIf { it.isGone }
        return kept.values.filter { it.matches(url) }
    }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) = cookies.forEach { set(it) }

    /** One that has expired deletes what was there under its name, which is how sites and sources delete them. */
    @Synchronized
    fun set(cookie: Cookie, isFromPage: Boolean = false) {
        kept.remove(cookie.key)
        deleted.remove(cookie.key)
        if (!cookie.isGone) kept[cookie.key] = cookie
        else if (!isFromPage) deleted[cookie.key] = cookie
    }

    /** What was deleted for an address since the last time somebody asked. */
    @Synchronized
    fun takeDeleted(url: HttpUrl): List<Cookie> =
        deleted.values.filter { it.matches(url) }.onEach { deleted.remove(it.key) }

    /** Whether there were any. */
    @Synchronized
    fun removeAll(which: (Cookie) -> Boolean = { true }): Boolean {
        val found = kept.values.filter(which)
        for (cookie in found) set(cookie.newBuilder().expiresAt(0).build())
        return found.isNotEmpty()
    }

    @Synchronized
    fun any() = kept.values.any { !it.isGone }
}
