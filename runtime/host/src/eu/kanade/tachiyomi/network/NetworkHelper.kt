package eu.kanade.tachiyomi.network

import android.content.Context
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import okhttp3.Cache
import okhttp3.OkHttpClient
import vendetta.Cookies
import vendetta.ClearanceInterceptor
import vendetta.RequestReporter
import java.io.File
import java.util.concurrent.TimeUnit

/** The HTTP client for extensions, which expect a class with this name. */
class NetworkHelper(
    val context: Context,
) {
    val cookieJar = Cookies

    val client: OkHttpClient by lazy {
        OkHttpClient
            .Builder()
            .cookieJar(cookieJar)
            .addInterceptor(UncaughtExceptionInterceptor())
            .addInterceptor(UserAgentInterceptor(::defaultUserAgentProvider))
            .addInterceptor(CloudflareInterceptor())
            .addInterceptor(RequestReporter())
            // A network interceptor, because it runs after OkHttp has added the cookies from the cookie jar.
            .addNetworkInterceptor(ClearanceInterceptor())
            .connectTimeout(30, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .callTimeout(2, TimeUnit.MINUTES)
            .cache(Cache(File(System.getProperty("java.io.tmpdir"), "extension-web"), 20L shl 20))
            .build()
    }

    @Suppress("unused") // Used by older extensions.
    val cloudflareClient: OkHttpClient by lazy { client }

    /** The user agent of the device's web view, because a site's clearance is only valid with the user agent that got it. */
    fun defaultUserAgentProvider(): String = System.getProperty("http.agent")
}
