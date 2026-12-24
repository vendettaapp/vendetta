package party.cleo.vendetta.app

import android.content.Context
import android.net.Network
import android.util.Log
import android.view.accessibility.AccessibilityManager
import java.io.IOException
import java.time.LocalTime
import java.time.temporal.ChronoUnit
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.HttpRequest
import party.cleo.vendetta.core.HttpResponse
import party.cleo.vendetta.core.Platform

/** What the Rust core needs from Android. */
class Device(private val context: Context) : Platform {
    private val client = Web.client.newBuilder().followRedirects(false).build()
    private val withoutCookies = Web.withoutCookies.newBuilder().followRedirects(false).build()

    override suspend fun http(request: HttpRequest): HttpResponse {
        val url = request.url.toHttpUrlOrNull() ?: throw CoreException.Internal(T.failures.badUrl(request.url))
        val seconds = request.timeoutSeconds.toLong()
        val client = (if (request.cookies) client else withoutCookies)
            .let { if (seconds == 0L) it else it.newBuilder().readTimeout(seconds, TimeUnit.SECONDS).build() }
        val first = Request.Builder().url(url).method(request.method, (request.body ?: ByteArray(0).takeIf { request.method in listOf("POST", "PUT", "PATCH") })?.toRequestBody())
        request.headers.forEach { (name, value) -> first.header(name, value) }
        return try {
            client.follow(first.build(), request.allowedHosts).use { response ->
                HttpResponse(response.code.toUShort(), response.headers.associate { (name, value) -> name.lowercase() to value }, response.body.bytes())
            }
        } catch (e: IOException) {
            throw CoreException.Network(e.message ?: e.javaClass.simpleName, Connection.isOffline)
        }
    }

    /** Keeps redirects inside a plugin's list of hosts. One that leads elsewhere is the answer itself. */
    private suspend fun OkHttpClient.follow(first: Request, hosts: List<String>): Response {
        var request = first
        repeat(20) {
            val response = newCall(request).answer()
            val target = response.header("Location")?.let(response.request.url::resolve)
            if (!response.isRedirect || target == null || !target.isAllowed(hosts)) return response
            response.close()
            val next = request.newBuilder().url(target)
            if (!target.hasOriginOf(request.url)) next.removeHeader("Authorization")
            // As browsers do: only 307 and 308 send the same again.
            if (response.code !in listOf(307, 308) && request.method != "HEAD") next.method("GET", null)
            request = next.build()
        }
        throw IOException(T.android.tooManyRedirects)
    }

    private fun HttpUrl.isAllowed(hosts: List<String>) =
        isHttps && hosts.any { it == "*" || it == host || (it.startsWith("*.") && host.endsWith(it.drop(1))) }

    override suspend fun authorize(url: String, callbackScheme: String): String {
        // Android has to know at build time which addresses lead back to an app.
        if (callbackScheme != BuildConfig.APPLICATION_ID) throw CoreException.Internal(T.android.thisSignInDoesntLeadBack)
        return BrowserSignIn.run(url)
    }

    override fun secret(key: String): String? = Secrets.get(context, key)
    override fun setSecret(key: String, value: String?) = Secrets.set(context, key, value)
    override fun log(message: String) = Logbook.add(message)
}

/** Controls that go away by themselves are out of reach for somebody who can't see them. */
val usesTalkBack get() = VendettaApp.context.getSystemService(AccessibilityManager::class.java).isTouchExplorationEnabled

suspend fun Call.answer(): Response = suspendCancellableCoroutine { waiting ->
    waiting.invokeOnCancellation { cancel() }
    enqueue(object : Callback {
        override fun onResponse(call: Call, response: Response) = waiting.resume(response) { _, late, _ -> late.close() }
        override fun onFailure(call: Call, e: IOException) = waiting.resumeWithException(e)
    })
}

/** This run's messages. */
object Logbook {
    private val lines = ArrayDeque<String>()

    @Synchronized
    fun add(message: String) {
        Log.i("Vendetta", message)
        lines.addLast("${LocalTime.now().truncatedTo(ChronoUnit.SECONDS)} $message")
        if (lines.size > 2000) lines.removeFirst()
    }
    @Synchronized
    fun all() = lines.toList()
}
