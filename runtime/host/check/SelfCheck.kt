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

/** Tests the parts that only work inside the app: image coding and web pages. Only in debug builds, see runtime/README.md. */
object SelfCheck {
    @JvmStatic
    fun run(): String = listOf("images" to ::checkImages, "page" to ::checkPage).joinToString("\n") { (name, check) ->
        val started = System.nanoTime()
        val result = try { check() } catch (e: Throwable) { "FAILED $e at ${e.stackTrace.take(4)}" }
        "$name: $result (${(System.nanoTime() - started) / 1_000_000} ms)"
    }

    /** Scrambles the tiles of an image the size of a page, encodes and decodes it, and puts it back together as extensions do. */
    private fun checkImages(): String {
        val width = 1000
        val height = 1600
        val pixels = IntArray(width * height) { (0xff shl 24) or (it % width * 255 / width shl 16) or (it / width * 255 / height shl 8) or 90 }
        val original = Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
        fun Bitmap.encodedAndDecoded(format: Bitmap.CompressFormat): Bitmap {
            val data = ByteArrayOutputStream().also { compress(format, 100, it) }.toByteArray()
            return BitmapFactory.decodeByteArray(data, 0, data.size)!!
        }
        fun maxDifference(result: Bitmap): Int {
            check(result.width == width && result.height == height) { "The size changed" }
            val found = IntArray(pixels.size).also { result.getPixels(it, 0, width, 0, 0, width, height) }
            return pixels.indices.maxOf { at -> (0..24 step 8).maxOf { kotlin.math.abs((pixels[at] ushr it and 255) - (found[at] ushr it and 255)) } }
        }
        val scrambled = rearrangeTiles(original) { 19 - it }.encodedAndDecoded(Bitmap.CompressFormat.PNG)
        val lossless = maxDifference(rearrangeTiles(scrambled) { 19 - it })
        val lossy = maxDifference(original.encodedAndDecoded(Bitmap.CompressFormat.WEBP))
        check(lossless == 0 && lossy < 24) { "Colours differ by $lossless and $lossy" }
        return "ok, colours differ by $lossless and $lossy"
    }

    /** Moves each of the 4 × 5 tiles of [source] to the position that [targetTile] returns for it. */
    private fun rearrangeTiles(source: Bitmap, targetTile: (Int) -> Int): Bitmap {
        val result = Bitmap.createBitmap(source.width, source.height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(result)
        fun bounds(tile: Int) =
            Rect(tile % 4 * source.width / 4, tile / 4 * source.height / 5, (tile % 4 + 1) * source.width / 4, (tile / 4 + 1) * source.height / 5)
        for (tile in 0 until 20) canvas.drawBitmap(source, bounds(tile), bounds(targetTile(tile)), null)
        return result
    }

    @Suppress("unused")
    private class Bridge(val messages: LinkedBlockingQueue<String>) {
        @JavascriptInterface fun add(first: Int, second: Int): Int = first + second
        @JavascriptInterface fun say(text: String) = messages.put(text)
        fun hidden() = messages.put("A function that no script may call")
    }

    /**
     * Loads a page that needs no network. Checks that scripts can call the exposed object, that requests are intercepted, and that
     * cookies are synced in both directions, including late and deleted ones. Deletes everything it stored.
     */
    private fun checkPage(): String {
        val origin = "https://vendetta.invalid"
        val messages = LinkedBlockingQueue<String>()
        val finished = LinkedBlockingQueue<String>()
        val cookies = CookieManager.getInstance()
        lateinit var view: WebView
        onMain {
            view = WebView(Injekt.get<Application>())
            view.settings.javaScriptEnabled = true
            view.addJavascriptInterface(Bridge(messages), "bridge")
            view.webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                    if (request.url.path != "/answer") null
                    else WebResourceResponse("text/plain", "utf-8", request.requestHeaders["x-word"].orEmpty().byteInputStream())
                override fun onPageFinished(view: WebView, url: String) { finished.put(url) }
            }
        }
        fun show(script: String) = onMain { view.loadDataWithBaseURL("$origin/", "<title>Check</title><script>$script</script>", "text/html", "utf-8", null) }
        try {
            val earlyResults = LinkedBlockingQueue<String>()
            onMain { view.evaluateJavascript("6 * 7", earlyResults::put) }
            earlyResults.takeOrFail("A script without a page").let { check(it == "42") { it } }

            show("""
                localStorage.word = 'kept';
                document.cookie = 'crumb=here; path=/';
                fetch('/answer', { headers: { 'X-Word': 'héllo' } }).then((r) => r.text())
                    .then((word) => bridge.say([bridge.add(2, 3), word, localStorage.word, location.origin, typeof bridge.hidden].join(' ')), (e) => bridge.say('' + e));
                setTimeout(() => { document.cookie = 'late=yes; path=/'; }, 700);
            """)
            messages.takeOrFail("The script").let { check(it == "5 héllo kept $origin undefined") { it } }
            val finishedUrl = finished.takeOrFail("The end of the page")
            val value = LinkedBlockingQueue<String>().also { onMain { view.evaluateJavascript("({ list: [1, 'two'], agent: navigator.userAgent })", it::put) } }.takeOrFail("A script")
            check("\"two\"" in value) { value }
            waitUntil("Cookies of the page") { cookies.getCookie(origin)?.split("; ")?.toSet() == setOf("crumb=here", "late=yes") }

            for (name in listOf("crumb", "late")) cookies.setCookie(origin, "$name=; Max-Age=0; Path=/")
            cookies.setCookie(origin, "own=there; Max-Age=60; Path=/")
            show("""
                bridge.say(document.cookie);
                localStorage.clear();
                document.cookie = 'own=; Max-Age=0; path=/';
            """)
            messages.takeOrFail("The second script").let { check(it == "own=there") { "The page has the cookies $it" } }
            waitUntil("A cookie that the page deleted") { cookies.getCookie(origin) == null }
            return "ok, $finishedUrl $value"
        } finally {
            onMain { view.destroy() }
        }
    }

    private fun onMain(work: () -> Unit) {
        val done = CompletableFuture<Unit>()
        Handler(Looper.getMainLooper()).post { try { done.complete(work()) } catch (e: Throwable) { done.completeExceptionally(e) } }
        done.get(10, TimeUnit.SECONDS)
    }
    private fun LinkedBlockingQueue<String>.takeOrFail(description: String) = poll(20, TimeUnit.SECONDS) ?: error("$description never came")
    private fun waitUntil(description: String, condition: () -> Boolean) {
        repeat(50) {
            if (condition()) return
            Thread.sleep(100)
        }
        error("$description: ${CookieManager.getInstance().getCookie("https://vendetta.invalid")}")
    }
}
