package eu.kanade.tachiyomi.network

import android.content.Context
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import okhttp3.Cache
import okhttp3.OkHttpClient
import vendetta.Cookies
import vendetta.PassInterceptor
import java.io.File
import java.util.concurrent.TimeUnit

/** What extensions get as their connection to the web. */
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
            // After the cookie jar has added its own, so that a site's pass joins them.
            .addNetworkInterceptor(PassInterceptor())
            .connectTimeout(30, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .callTimeout(2, TimeUnit.MINUTES)
            .cache(Cache(File(System.getProperty("java.io.tmpdir"), "extension-web"), 20L shl 20))
            .build()
    }

    @Suppress("unused") // Older extensions ask for this one.
    val cloudflareClient: OkHttpClient by lazy { client }

    /** The name of this device's own browser, so that a pass given to it fits. */
    fun defaultUserAgentProvider(): String = System.getProperty("http.agent")
}
