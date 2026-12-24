package xyz.nulldev.androidcompat.webkit

import android.webkit.CookieManager
import android.webkit.ValueCallback
import android.webkit.WebView
import okhttp3.Cookie
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import vendetta.Cookies

/** Android's way to the cookies that sources, their requests and their pages share. `CookieManager` looks for it by this name. */
@Suppress("OVERRIDE_DEPRECATION")
class CookieManagerImpl : CookieManager() {
    private var isAccepting = true
    private var isAcceptingOthers = true
    private var isAcceptingFiles = false

    override fun setCookie(url: String, value: String?) { save(url, value) }
    override fun setCookie(url: String, value: String?, callback: ValueCallback<Boolean>?) {
        val isSaved = save(url, value)
        callback?.onReceiveValue(isSaved)
    }
    private fun save(url: String, value: String?): Boolean {
        val cookie = address(url)?.let { Cookie.parse(it, value ?: return false) } ?: return false
        Cookies.set(cookie)
        return true
    }

    /** Sources tell by null that a site has none. */
    override fun getCookie(url: String): String? =
        address(url)?.let(Cookies::loadForRequest)?.takeIf { it.isNotEmpty() }?.joinToString("; ") { "${it.name}=${it.value}" }

    private fun address(url: String): HttpUrl? = (if (url.startsWith("http")) url else "http://$url").toHttpUrlOrNull()

    override fun hasCookies() = Cookies.any()
    override fun removeAllCookie() { Cookies.removeAll() }
    override fun removeAllCookies(callback: ValueCallback<Boolean>?) {
        val found = Cookies.removeAll()
        callback?.onReceiveValue(found)
    }
    override fun removeSessionCookie() = removeSessionCookies(null)
    override fun removeSessionCookies(callback: ValueCallback<Boolean>?) {
        val found = Cookies.removeAll { !it.persistent }
        callback?.onReceiveValue(found)
    }
    override fun removeExpiredCookie() {}
    override fun flush() {}

    // Kept as they were set, and used by nothing: WebKit has rules of its own.

    override fun acceptCookie() = isAccepting
    override fun setAcceptCookie(accept: Boolean) { isAccepting = accept }
    override fun acceptThirdPartyCookies(webview: WebView?) = isAcceptingOthers
    override fun setAcceptThirdPartyCookies(webview: WebView?, accept: Boolean) { isAcceptingOthers = accept }
    override fun allowFileSchemeCookiesImpl() = isAcceptingFiles
    override fun setAcceptFileSchemeCookiesImpl(accept: Boolean) { isAcceptingFiles = accept }
}
