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

/** Implements Android's `WebView` for extensions. Each one is backed by a hidden page in the app, and this object passes messages between them. */
object WebPages {
    private val pages = ConcurrentHashMap<Long, WebPage>()
    private val pageCount = AtomicLong()

    /** Whether the app listens. */
    private var isRegistered = false

    /** Only the app implements the native method. On a computer, extensions keep a `WebView` that loads nothing. */
    fun register() {
        try {
            tell(ByteArray(0))
        } catch (_: UnsatisfiedLinkError) {
            return
        }
        isRegistered = true
        WebView.setProviderFactory { view -> WebPage(view, pageCount.incrementAndGet()).provider }
    }

    /** Sends a command to the app as JSON, without waiting for it. The app registers this method by its name. */
    @JvmStatic
    private external fun tell(message: ByteArray)

    /** Tells the app how a request went, for its log. */
    internal fun report(request: JsonObject) {
        if (isRegistered) tell(request.toString().encodeToByteArray())
    }

    internal fun send(page: WebPage, command: String, fill: JsonObjectBuilder.() -> Unit = {}) {
        // Pages are registered on first use, because sources create web views that they never use and never destroy.
        when (command) {
            "close" -> pages.remove(page.id)
            "load", "run" -> pages[page.id] = page
        }
        tell(buildJsonObject {
            put("page", page.id)
            put("do", command)
            fill()
        }.toString().encodeToByteArray())
    }

    /** Handles an event of a page and returns the response for the page. */
    fun handleEvent(message: JsonObject): JsonElement {
        val id = message.getValue("page").jsonPrimitive.long
        // The app closed the page because there were too many. It creates a new one if the source uses this web view again.
        if (message.text("event") == "closed") return JsonNull.also { pages.remove(id) }
        return pages[id]?.handleEvent(message) ?: JsonNull
    }
}

internal class WebPage(private val view: WebView, val id: Long) {
    private var client = WebViewClient()
    private var chrome: WebChromeClient? = null
    private val settings = KcefWebSettings().apply { userAgentString = System.getProperty("http.agent") }
    private val objects = ScriptObjects()
    private val callbacks = ConcurrentHashMap<Long, ValueCallback<String>>()
    private val callCount = AtomicLong()
    private val handler = Handler(view.webViewLooper ?: Looper.getMainLooper())

    @Volatile private var url: String? = null
    @Volatile private var title = ""
    @Volatile private var progress = 100

    /** The interface has about two hundred methods. Most of them concern display on a screen and do nothing here. */
    val provider: WebViewProvider by lazy {
        val viewDelegate = proxy<WebViewProvider.ViewDelegate> { _, _ -> null }
        val scrollDelegate = proxy<WebViewProvider.ScrollDelegate> { _, _ -> null }
        proxy<WebViewProvider> { name, arguments ->
            when (name) {
                "getViewDelegate" -> viewDelegate
                "getScrollDelegate" -> scrollDelegate
                "getSettings" -> settings
                "getUrl", "getOriginalUrl" -> url
                "getTitle" -> title
                "getProgress" -> progress
                "getScale" -> 1f
                "getWebViewClient" -> client
                "setWebViewClient" -> client = arguments[0] as WebViewClient? ?: WebViewClient()
                "getWebChromeClient" -> chrome
                "setWebChromeClient" -> chrome = arguments[0] as WebChromeClient?
                "addJavascriptInterface" -> objects.add(arguments[1] as String, arguments[0]!!)
                "removeJavascriptInterface" -> objects.remove(arguments[0] as String)
                "evaluateJavaScript" -> evaluate(arguments[0] as String, arguments[1])
                "loadUrl" -> {
                    val newUrl = arguments[0] as String
                    if (newUrl.startsWith("javascript:")) evaluate(newUrl.removePrefix("javascript:"), null)
                    else load(newUrl) { put("headers", toJson((arguments.getOrNull(1) as Map<*, *>?).orEmpty())) }
                }
                "postUrl" -> load(arguments[0] as String) { put("body", Base64.getEncoder().encodeToString(arguments[1] as ByteArray)) }
                "loadData" -> loadText(null, arguments[0] as String, arguments[1] as String?, arguments[2] as String?)
                "loadDataWithBaseURL" -> loadText(arguments[0] as String?, arguments[1] as String, arguments[2] as String?, arguments[3] as String?)
                "reload" -> WebPages.send(this, "reload")
                "stopLoading" -> WebPages.send(this, "stop")
                "goBack" -> WebPages.send(this, "back")
                "destroy" -> WebPages.send(this, "close")
                else -> null
            }.takeIf { it != Unit }
        }
    }

    private fun evaluate(script: String, callback: Any?) {
        val call = callCount.incrementAndGet()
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
            // WebKit shows any other type as plain text.
            put("type", type ?: "text/html")
        }

    private fun load(newUrl: String, fill: JsonObjectBuilder.() -> Unit) {
        url = newUrl
        progress = 0
        WebPages.send(this, "load") {
            put("url", newUrl)
            put("agent", settings.userAgentString)
            put("scripts", settings.javaScriptEnabled)
            put("images", settings.loadsImagesAutomatically && !settings.blockNetworkImage)
            put("cookies", PageCookies.toJson(newUrl.toHttpUrlOrNull()))
            put("objects", objects.describe())
            fill()
        }
    }

    fun handleEvent(message: JsonObject): JsonElement {
        message["cookies"]?.let { PageCookies.save(it.jsonArray) }
        message["url"]?.jsonPrimitive?.contentOrNull?.let { if (message.text("event") in navigationEvents) url = it }
        val pageUrl = url.orEmpty()
        when (message.text("event")) {
            "started" -> handler.post { client.onPageStarted(view, pageUrl, null) }
            "title" -> {
                title = message.text("title")
                handler.post { chrome?.onReceivedTitle(view, title) }
            }
            "finished" -> {
                progress = 100
                handler.post {
                    chrome?.onProgressChanged(view, 100)
                    client.onPageFinished(view, pageUrl)
                }
            }
            "failed" -> handler.post {
                val error = SimpleWebResourceError(WebViewClient.ERROR_CONNECT, message.text("reason"))
                client.onReceivedError(view, Request(pageUrl, "GET", emptyMap(), true), error)
                client.onPageFinished(view, pageUrl)
            }
            "gone" -> handler.post { client.onRenderProcessGone(view, CrashedRenderer) }
            "ran" -> callbacks.remove(message.getValue("call").jsonPrimitive.long)?.let { handler.post { it.onReceiveValue(message.text("value")) } }
            "call" -> return objects.call(message.text("object"), message.text("function"), message.getValue("values").jsonArray)
            "request" -> {
                val isPage = message.getValue("isPage").jsonPrimitive.boolean
                val headers = message.getValue("headers").jsonObject.mapValues { it.value.jsonPrimitive.content }
                return interceptRequest(Request(message.text("url"), message.text("method"), headers, isPage), message.getValue("isLink").jsonPrimitive.boolean)
            }
        }
        return JsonNull
    }

    /** Can't be null: sources written in Kotlin fail when the detail is missing. */
    private object CrashedRenderer : RenderProcessGoneDetail() {
        override fun didCrash() = true
        override fun rendererPriorityAtExit() = WebView.RENDERER_PRIORITY_IMPORTANT
    }

    // Requests of the page

    private class Request(val address: String, val httpMethod: String, val headers: Map<String, String>, val isPage: Boolean) : WebResourceRequest {
        override fun getUrl(): Uri = Uri.parse(address)
        override fun isForMainFrame() = isPage
        override fun isRedirect() = false
        override fun hasGesture() = false
        override fun getMethod() = httpMethod
        override fun getRequestHeaders() = headers
    }

    /** Asks the extension about a request of the page. The result is its replacement response, or null to load the request normally. */
    private fun interceptRequest(request: Request, isLink: Boolean): JsonElement {
        // Android calls `shouldOverrideUrlLoading` for links only, and `shouldInterceptRequest` for every request.
        if (isLink && request.httpMethod == "GET") {
            val overrides = CompletableFuture<Boolean>()
            handler.post {
                try {
                    overrides.complete(client.shouldOverrideUrlLoading(view, request))
                } catch (e: Throwable) {
                    overrides.complete(false)
                }
            }
            val isOverridden = try { overrides.get(5, TimeUnit.SECONDS) } catch (_: TimeoutException) { false }
            if (isOverridden) return buildJsonObject { put("status", 0) }
        }
        val response: WebResourceResponse = client.shouldInterceptRequest(view, request) ?: return JsonNull
        val body = response.data?.use { it.readBytes() }
        return buildJsonObject {
            put("status", if (body == null) 0 else response.statusCode.takeIf { it > 0 } ?: 200)
            put("type", response.mimeType ?: "text/plain")
            put("encoding", response.encoding ?: "utf-8")
            put("headers", toJson(response.responseHeaders.orEmpty()))
            put("body", Base64.getEncoder().encodeToString(body ?: ByteArray(0)))
        }
    }

    private companion object {
        val navigationEvents = setOf("started", "finished", "failed")

        fun toJson(map: Map<*, *>) = buildJsonObject { map.forEach { (name, value) -> put(name.toString(), value?.toString() ?: "") } }

        /** Creates an object that implements the interface [T] with [handler]. Where it returns null, the method returns null, zero or false. */
        inline fun <reified T> proxy(crossinline handler: (String, Array<Any?>) -> Any?): T =
            Proxy.newProxyInstance(T::class.java.classLoader, arrayOf(T::class.java)) { self, method, arguments ->
                when (method.name) {
                    "hashCode" -> System.identityHashCode(self)
                    "equals" -> self === arguments[0]
                    "toString" -> "WebPage"
                    else -> handler(method.name, arguments ?: emptyArray()) ?: emptyValue(method.returnType)
                }
            } as T

        fun emptyValue(type: Class<*>): Any? =
            when (type) {
                java.lang.Boolean.TYPE -> false
                Integer.TYPE -> 0
                java.lang.Long.TYPE -> 0L
                java.lang.Float.TYPE -> 0f
                else -> null
            }
    }
}
