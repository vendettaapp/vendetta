package party.cleo.vendetta.app

import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import okhttp3.Cookie
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.sources.SiteCheck

/** Everything the app loads goes through here: trackers, pictures and reading sources. */
object Web {
    /** Says plainly who is asking, so that sites can recognise the app. */
    val userAgent = "Vendetta/${BuildConfig.VERSION_NAME} (Android)"

    /** Asks the user when a site wants to know who is there, and then asks the site again. */
    val answeringChecks = Interceptor { chain ->
        val sent = System.currentTimeMillis()
        val first = chain.proceed(chain.request())
        if (!isCheck(first)) return@Interceptor first
        val url = first.request.url
        if (!runBlocking { SiteCheck.pass(url, sent) }) return@Interceptor first
        first.close()
        chain.proceed(chain.request()).also { if (isCheck(it)) SiteCheck.decline(it.request.url.host) }
    }

    /** Sends and keeps no cookies. The pass of a check is one as well, so there is nothing to ask the user. */
    val withoutCookies: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .addInterceptor { chain ->
            val request = chain.request()
            chain.proceed(if (request.header("User-Agent") != null) request else request.newBuilder().header("User-Agent", userAgent).build())
        }
        .build()

    /** Shares its cookies with web views, and with them the passes that sites give for answering their checks. */
    val client: OkHttpClient = withoutCookies.newBuilder()
        .cookieJar(WebCookies)
        .addInterceptor(answeringChecks)
        // Runs again for every redirect, so each site gets its own.
        .addNetworkInterceptor(::passing)
        .build()

    fun isCheck(response: Response) = response.code in listOf(403, 503) && response.header("cf-mitigated") == "challenge"

    private fun passing(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val pass = WebCookies.pass(request.url)
        if (pass.isEmpty()) return chain.proceed(request)
        val names = pass.map { it.substringBefore('=') }
        val others = request.header("Cookie").orEmpty().split("; ").filter { it.isNotEmpty() && it.substringBefore('=') !in names }
        val signed = request.newBuilder().header("Cookie", (others + pass).joinToString("; "))
        // A pass only works together with the browser name it was given to.
        SiteCheck.userAgent?.let { signed.header("User-Agent", it) }
        return chain.proceed(signed.build())
    }
}

fun String.host(): String? = runCatching { toHttpUrl().host }.getOrNull()
/** Scheme, host and port, which together say who gets a request. */
fun HttpUrl.hasOriginOf(other: HttpUrl) = scheme == other.scheme && host == other.host && port == other.port
