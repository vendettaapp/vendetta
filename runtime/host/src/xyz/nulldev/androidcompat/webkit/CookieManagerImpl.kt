package xyz.nulldev.androidcompat.webkit

import android.webkit.CookieManager
import android.webkit.ValueCallback
import android.webkit.WebView
import okhttp3.Cookie
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import vendetta.Cookies

/** Android's `CookieManager` on top of the shared [Cookies]. The Android layer loads this class by its name. */
@Suppress("OVERRIDE_DEPRECATION")
class CookieManagerImpl : CookieManager() {
    private var acceptsCookies = true
    private var acceptsThirdPartyCookies = true
    private var acceptsFileSchemeCookies = false

    override fun setCookie(url: String, value: String?) { save(url, value) }
    override fun setCookie(url: String, value: String?, callback: ValueCallback<Boolean>?) {
        val isSaved = save(url, value)
        callback?.onReceiveValue(isSaved)
    }
    private fun save(url: String, value: String?): Boolean {
        val cookie = parseUrl(url)?.let { Cookie.parse(it, value ?: return false) } ?: return false
        Cookies.set(cookie)
        return true
    }

    /** Returns null when there are no cookies: sources check for null, not for an empty string. */
    override fun getCookie(url: String): String? =
        parseUrl(url)?.let(Cookies::loadForRequest)?.takeIf { it.isNotEmpty() }?.joinToString("; ") { "${it.name}=${it.value}" }

    private fun parseUrl(url: String): HttpUrl? = (if (url.startsWith("http")) url else "http://$url").toHttpUrlOrNull()

    override fun hasCookies() = Cookies.hasCookies()
    override fun removeAllCookie() { Cookies.removeAll() }
    override fun removeAllCookies(callback: ValueCallback<Boolean>?) {
        val hadCookies = Cookies.removeAll()
        callback?.onReceiveValue(hadCookies)
    }
    override fun removeSessionCookie() = removeSessionCookies(null)
    override fun removeSessionCookies(callback: ValueCallback<Boolean>?) {
        val hadCookies = Cookies.removeAll { !it.persistent }
        callback?.onReceiveValue(hadCookies)
    }
    override fun removeExpiredCookie() {}
    override fun flush() {}

    // These values are stored but have no effect, because WebKit applies its own cookie policy.

    override fun acceptCookie() = acceptsCookies
    override fun setAcceptCookie(accept: Boolean) { acceptsCookies = accept }
    override fun acceptThirdPartyCookies(webview: WebView?) = acceptsThirdPartyCookies
    override fun setAcceptThirdPartyCookies(webview: WebView?, accept: Boolean) { acceptsThirdPartyCookies = accept }
    override fun allowFileSchemeCookiesImpl() = acceptsFileSchemeCookies
    override fun setAcceptFileSchemeCookiesImpl(accept: Boolean) { acceptsFileSchemeCookies = accept }
}
