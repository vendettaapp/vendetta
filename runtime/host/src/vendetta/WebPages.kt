package vendetta

import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.webkit.RenderProcessGoneDetail
import android.webkit.SimpleWebResourceError
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.webkit.WebViewProvider
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import uy.kohesive.injekt.api.get
import xyz.nulldev.androidcompat.webkit.KcefWebSettings
import java.lang.reflect.Proxy
import java.util.Base64
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicLong

/** Gives extensions Android's WebView. Behind each one is a hidden page in the app, and this passes messages between them. */
object WebPages {
    private val pages = ConcurrentHashMap<Long, WebPage>()
    private val count = AtomicLong()

    /** Only the app has pages to give. On a computer extensions keep a WebView that loads nothing. */
    fun start() {
        try {
            tell(ByteArray(0))
        } catch (_: UnsatisfiedLinkError) {
            return
        }
        WebView.setProviderFactory { view -> WebPage(view, count.incrementAndGet()).provider }
    }

    /** What the app should do, as JSON. It doesn't wait for it. */
    @JvmStatic
    private external fun tell(message: ByteArray)

    internal fun send(page: WebPage, what: String, fill: JsonObjectBuilder.() -> Unit = {}) {
        // From its first use on, because sources make some that they never use, and never destroy those.
        when (what) {
            "close" -> pages.remove(page.id)
            "load", "run" -> pages[page.id] = page
        }
        tell(buildJsonObject {
            put("page", page.id)
            put("do", what)
            fill()
        }.toString().encodeToByteArray())
    }

    /** What happened in a page. The answer is for the page. */
    fun heard(message: JsonObject): JsonElement {
        val id = message.getValue("page").jsonPrimitive.long
        // There were too many. The app makes a new one when the source goes on with this one.
        if (message.text("event") == "closed") return JsonNull.also { pages.remove(id) }
        return pages[id]?.heard(message) ?: JsonNull
    }
}

internal class WebPage(private val view: WebView, val id: Long) {
    private var client = WebViewClient()
    private var chrome: WebChromeClient? = null
    private val settings = KcefWebSettings().apply { userAgentString = System.getProperty("http.agent") }
    private val objects = ScriptObjects()
    private val callbacks = ConcurrentHashMap<Long, ValueCallback<String>>()
    private val calls = AtomicLong()
    private val handler = Handler(view.webViewLooper ?: Looper.getMainLooper())

    @Volatile private var url: String? = null
    @Volatile private var title = ""
    @Volatile private var progress = 100

    /** The interface has some two hundred methods, most of them about being on a screen. Those do nothing. */
    val provider: WebViewProvider by lazy {
        val drawing = stand<WebViewProvider.ViewDelegate> { _, _ -> null }
        val scrolling = stand<WebViewProvider.ScrollDelegate> { _, _ -> null }
        stand<WebViewProvider> { name, given ->
            when (name) {
                "getViewDelegate" -> drawing
                "getScrollDelegate" -> scrolling
                "getSettings" -> settings
                "getUrl", "getOriginalUrl" -> url
                "getTitle" -> title
                "getProgress" -> progress
                "getScale" -> 1f
                "getWebViewClient" -> client
                "setWebViewClient" -> client = given[0] as WebViewClient? ?: WebViewClient()
                "getWebChromeClient" -> chrome
                "setWebChromeClient" -> chrome = given[0] as WebChromeClient?
                "addJavascriptInterface" -> objects.add(given[1] as String, given[0]!!)
                "removeJavascriptInterface" -> objects.remove(given[0] as String)
                "evaluateJavaScript" -> run(given[0] as String, given[1])
                "loadUrl" -> {
                    val address = given[0] as String
                    if (address.startsWith("javascript:")) run(address.removePrefix("javascript:"), null)
                    else load(address) { put("headers", texts((given.getOrNull(1) as Map<*, *>?).orEmpty())) }
                }
                "postUrl" -> load(given[0] as String) { put("body", Base64.getEncoder().encodeToString(given[1] as ByteArray)) }
                "loadData" -> loadText(null, given[0] as String, given[1] as String?, given[2] as String?)
                "loadDataWithBaseURL" -> loadText(given[0] as String?, given[1] as String, given[2] as String?, given[3] as String?)
                "reload" -> WebPages.send(this, "reload")
                "stopLoading" -> WebPages.send(this, "stop")
                "goBack" -> WebPages.send(this, "back")
                "destroy" -> WebPages.send(this, "close")
                else -> null
            }.takeIf { it != Unit }
        }
    }

    private fun run(script: String, callback: Any?) {
        val call = calls.incrementAndGet()
        @Suppress("UNCHECKED_CAST")
        if (callback != null) callbacks[call] = callback as ValueCallback<String>
        WebPages.send(this, "run") {
            put("script", script)
            put("call", call)
        }
    }

    private fun loadText(base: String?, text: String, type: String?, encoding: String?) =
        load(base ?: "about:blank") {
            put("text", if (encoding == "base64") Base64.getMimeDecoder().decode(text).decodeToString() else text)
            // Anything else would show as plain text, which WebKit does by itself when it is told so.
            put("type", type ?: "text/html")
        }

    private fun load(address: String, fill: JsonObjectBuilder.() -> Unit) {
        url = address
        progress = 0
        WebPages.send(this, "load") {
            put("url", address)
            put("agent", settings.userAgentString)
            put("scripts", settings.javaScriptEnabled)
            put("images", settings.loadsImagesAutomatically && !settings.blockNetworkImage)
            put("cookies", PageCookies.of(address.toHttpUrlOrNull()))
            put("objects", objects.describe())
            fill()
        }
    }

    fun heard(message: JsonObject): JsonElement {
        message["cookies"]?.let { PageCookies.keep(it.jsonArray) }
        message["url"]?.jsonPrimitive?.contentOrNull?.let { if (message.text("event") in moves) url = it }
        val page = url.orEmpty()
        when (message.text("event")) {
            "started" -> handler.post { client.onPageStarted(view, page, null) }
            "title" -> {
                title = message.text("title")
                handler.post { chrome?.onReceivedTitle(view, title) }
            }
            "finished" -> {
                progress = 100
                handler.post {
                    chrome?.onProgressChanged(view, 100)
                    client.onPageFinished(view, page)
                }
            }
            "failed" -> handler.post {
                client.onReceivedError(view, Request(page, "GET", emptyMap(), true), SimpleWebResourceError(WebViewClient.ERROR_CONNECT, message.text("reason")))
                client.onPageFinished(view, page)
            }
            "gone" -> handler.post { client.onRenderProcessGone(view, Gone) }
            "ran" -> callbacks.remove(message.getValue("call").jsonPrimitive.long)?.let { handler.post { it.onReceiveValue(message.text("value")) } }
            "call" -> return objects.call(message.text("object"), message.text("function"), message.getValue("values").jsonArray)
            "request" -> {
                val isPage = message.getValue("isPage").jsonPrimitive.boolean
                val headers = message.getValue("headers").jsonObject.mapValues { it.value.jsonPrimitive.content }
                return asked(Request(message.text("url"), message.text("method"), headers, isPage), message.getValue("isLink").jsonPrimitive.boolean)
            }
        }
        return JsonNull
    }

    /** Sources written in Kotlin fail when this isn't there. */
    private object Gone : RenderProcessGoneDetail() {
        override fun didCrash() = true
        override fun rendererPriorityAtExit() = WebView.RENDERER_PRIORITY_IMPORTANT
    }

    // What the page loads

    private class Request(val address: String, val verb: String, val headers: Map<String, String>, val isPage: Boolean) : WebResourceRequest {
        override fun getUrl(): Uri = Uri.parse(address)
        override fun isForMainFrame() = isPage
        override fun isRedirect() = false
        override fun hasGesture() = false
        override fun getMethod() = verb
        override fun getRequestHeaders() = headers
    }

    /** What the extension wants the page to have instead. Nothing lets the page load it by itself. */
    private fun asked(request: Request, isLink: Boolean): JsonElement {
        // Android asks the first for links only, and the second for everything.
        if (isLink && request.verb == "GET") {
            val stops = CompletableFuture<Boolean>()
            handler.post {
                try {
                    stops.complete(client.shouldOverrideUrlLoading(view, request))
                } catch (e: Throwable) {
                    stops.complete(false)
                }
            }
            val isStopped = try { stops.get(5, TimeUnit.SECONDS) } catch (_: TimeoutException) { false }
            if (isStopped) return buildJsonObject { put("status", 0) }
        }
        val response: WebResourceResponse = client.shouldInterceptRequest(view, request) ?: return JsonNull
        val body = response.data?.use { it.readBytes() }
        return buildJsonObject {
            put("status", if (body == null) 0 else response.statusCode.takeIf { it > 0 } ?: 200)
            put("type", response.mimeType ?: "text/plain")
            put("encoding", response.encoding ?: "utf-8")
            put("headers", texts(response.responseHeaders.orEmpty()))
            put("body", Base64.getEncoder().encodeToString(body ?: ByteArray(0)))
        }
    }

    private companion object {
        val moves = setOf("started", "finished", "failed")

        fun texts(from: Map<*, *>) = buildJsonObject { from.forEach { (name, value) -> put(name.toString(), value?.toString() ?: "") } }

        /** An object with all methods of an interface. Those that [answer] says nothing about give back nothing, zero or false. */
        inline fun <reified T> stand(crossinline answer: (String, Array<Any?>) -> Any?): T =
            Proxy.newProxyInstance(T::class.java.classLoader, arrayOf(T::class.java)) { self, method, given ->
                when (method.name) {
                    "hashCode" -> System.identityHashCode(self)
                    "equals" -> self === given[0]
                    "toString" -> "WebPage"
                    else -> answer(method.name, given ?: emptyArray()) ?: nothing(method.returnType)
                }
            } as T

        fun nothing(type: Class<*>): Any? =
            when (type) {
                java.lang.Boolean.TYPE -> false
                Integer.TYPE -> 0
                java.lang.Long.TYPE -> 0L
                java.lang.Float.TYPE -> 0f
                else -> null
            }
    }
}
