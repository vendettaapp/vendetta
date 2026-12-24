package vendetta

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import uy.kohesive.injekt.Injekt
import uy.kohesive.injekt.api.get
import java.io.ByteArrayOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/** Tries what only works inside the app: its pictures and its web pages. For developing, see runtime/README.md. */
object SelfCheck {
    @JvmStatic
    fun run(): String = listOf("pictures" to ::pictures, "page" to ::page).joinToString("\n") { (name, check) ->
        val started = System.nanoTime()
        val result = try { check() } catch (e: Throwable) { "FAILED $e at ${e.stackTrace.take(4)}" }
        "$name: $result (${(System.nanoTime() - started) / 1_000_000} ms)"
    }

    /** Mixes up the parts of a picture as large as a page, saves it, and puts it back together as extensions do. */
    private fun pictures(): String {
        val width = 1000
        val height = 1600
        val pixels = IntArray(width * height) { (0xff shl 24) or (it % width * 255 / width shl 16) or (it / width * 255 / height shl 8) or 90 }
        val whole = Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
        fun Bitmap.saved(format: Bitmap.CompressFormat): Bitmap {
            val data = ByteArrayOutputStream().also { compress(format, 100, it) }.toByteArray()
            return BitmapFactory.decodeByteArray(data, 0, data.size)!!
        }
        fun difference(back: Bitmap): Int {
            check(back.width == width && back.height == height) { "The size changed" }
            val found = IntArray(pixels.size).also { back.getPixels(it, 0, width, 0, 0, width, height) }
            return pixels.indices.maxOf { at -> (0..24 step 8).maxOf { kotlin.math.abs((pixels[at] ushr it and 255) - (found[at] ushr it and 255)) } }
        }
        val exact = difference(moved(moved(whole) { 19 - it }.saved(Bitmap.CompressFormat.PNG)) { 19 - it })
        val close = difference(whole.saved(Bitmap.CompressFormat.WEBP))
        check(exact == 0 && close < 24) { "Colours differ by $exact and $close" }
        return "ok, colours differ by $exact and $close"
    }

    private fun moved(from: Bitmap, place: (Int) -> Int): Bitmap {
        val to = Bitmap.createBitmap(from.width, from.height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(to)
        fun part(at: Int) = Rect(at % 4 * from.width / 4, at / 4 * from.height / 5, (at % 4 + 1) * from.width / 4, (at / 4 + 1) * from.height / 5)
        for (at in 0 until 20) canvas.drawBitmap(from, part(at), part(place(at)), null)
        return to
    }

    @Suppress("unused")
    private class Bridge(val said: LinkedBlockingQueue<String>) {
        @JavascriptInterface fun add(first: Int, second: Int): Int = first + second
        @JavascriptInterface fun say(text: String) = said.put(text)
        fun hidden() = said.put("A function that no script may call")
    }

    /**
     * A page of its own that needs no network: scripts call here and get answers, requests are answered, and cookies come
     * over in both directions, also late ones and deleted ones. It leaves nothing behind.
     */
    private fun page(): String {
        val site = "https://vendetta.invalid"
        val said = LinkedBlockingQueue<String>()
        val finished = LinkedBlockingQueue<String>()
        val cookies = CookieManager.getInstance()
        lateinit var view: WebView
        onMain {
            view = WebView(Injekt.get<Application>())
            view.settings.javaScriptEnabled = true
            view.addJavascriptInterface(Bridge(said), "bridge")
            view.webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                    if (request.url.path != "/answer") null
                    else WebResourceResponse("text/plain", "utf-8", request.requestHeaders["x-word"].orEmpty().byteInputStream())
                override fun onPageFinished(view: WebView, url: String) { finished.put(url) }
            }
        }
        fun show(script: String) = onMain { view.loadDataWithBaseURL("$site/", "<title>Check</title><script>$script</script>", "text/html", "utf-8", null) }
        try {
            val early = LinkedBlockingQueue<String>()
            onMain { view.evaluateJavascript("6 * 7", early::put) }
            early.next("A script without a page").let { check(it == "42") { it } }

            show("""
                localStorage.word = 'kept';
                document.cookie = 'crumb=here; path=/';
                fetch('/answer', { headers: { 'X-Word': 'héllo' } }).then((r) => r.text())
                    .then((word) => bridge.say([bridge.add(2, 3), word, localStorage.word, location.origin, typeof bridge.hidden].join(' ')), (e) => bridge.say('' + e));
                setTimeout(() => { document.cookie = 'late=yes; path=/'; }, 700);
            """)
            said.next("The script").let { check(it == "5 héllo kept $site undefined") { it } }
            val address = finished.next("The end of the page")
            val value = LinkedBlockingQueue<String>().also { onMain { view.evaluateJavascript("({ list: [1, 'two'], agent: navigator.userAgent })", it::put) } }.next("A script")
            check("\"two\"" in value) { value }
            until("Cookies of the page") { cookies.getCookie(site)?.split("; ")?.toSet() == setOf("crumb=here", "late=yes") }

            for (name in listOf("crumb", "late")) cookies.setCookie(site, "$name=; Max-Age=0; Path=/")
            cookies.setCookie(site, "own=there; Max-Age=60; Path=/")
            show("""
                bridge.say(document.cookie);
                localStorage.clear();
                document.cookie = 'own=; Max-Age=0; path=/';
            """)
            said.next("The second script").let { check(it == "own=there") { "The page has the cookies $it" } }
            until("A cookie that the page deleted") { cookies.getCookie(site) == null }
            return "ok, $address $value"
        } finally {
            onMain { view.destroy() }
        }
    }

    private fun onMain(work: () -> Unit) {
        val done = CompletableFuture<Unit>()
        Handler(Looper.getMainLooper()).post { try { done.complete(work()) } catch (e: Throwable) { done.completeExceptionally(e) } }
        done.get(10, TimeUnit.SECONDS)
    }
    private fun LinkedBlockingQueue<String>.next(what: String) = poll(20, TimeUnit.SECONDS) ?: error("$what never came")
    private fun until(what: String, test: () -> Boolean) {
        repeat(50) {
            if (test()) return
            Thread.sleep(100)
        }
        error("$what: ${CookieManager.getInstance().getCookie("https://vendetta.invalid")}")
    }
}
