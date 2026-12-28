package party.cleo.vendetta

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import okhttp3.HttpUrl.Companion.toHttpUrl
import party.cleo.vendetta.app.hasOriginOf
import party.cleo.vendetta.app.isAllowed

class UrlRulesTest {
    @Test
    fun redirectsStayWithinAPluginsHosts() {
        val hosts = listOf("api.example", "*.site.example")
        fun isAllowed(url: String) = url.toHttpUrl().isAllowed(hosts)
        for (url in listOf("https://api.example/x", "https://a.site.example/", "https://a.b.site.example/")) assertTrue(isAllowed(url), url)
        for (url in listOf("http://api.example/x", "https://x.api.example/", "https://api.example.evil/", "https://site.example/", "https://evilsite.example/")) assertFalse(isAllowed(url), url)
        assertTrue("https://anywhere.example/".toHttpUrl().isAllowed(listOf("*")))
    }

    @Test
    fun loginsStayWithWhoGotThem() {
        val from = "https://api.example/a".toHttpUrl()
        assertTrue("https://api.example/b?c".toHttpUrl().hasOriginOf(from))
        for (url in listOf("http://api.example/a", "https://api.example:8443/a", "https://b.api.example/a")) assertFalse(url.toHttpUrl().hasOriginOf(from), url)
    }
}
