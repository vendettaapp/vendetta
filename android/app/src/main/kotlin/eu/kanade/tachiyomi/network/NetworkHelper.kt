package eu.kanade.tachiyomi.network

import android.content.Context
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import java.io.File
import java.util.concurrent.TimeUnit
import okhttp3.Cache
import okhttp3.OkHttpClient
import party.cleo.vendetta.sources.SiteCheck
import party.cleo.vendetta.app.Web

/** What extensions get as their connection to the web. Cookies, and the passes of answered checks, are the app's own. */
class NetworkHelper(context: Context) {
    val client: OkHttpClient by lazy {
        Web.client.newBuilder()
            .apply {
                interceptors().addAll(0, listOf(UncaughtExceptionInterceptor(), UserAgentInterceptor(::defaultUserAgentProvider)))
                // Together with the one that extensions may move, which would hide a check from the app's own otherwise.
                interceptors().remove(Web.answeringChecks)
                addInterceptor(CloudflareInterceptor(Web.answeringChecks))
            }
            .connectTimeout(30, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .cache(Cache(File(context.cacheDir, "extension-web"), 20L shl 20))
            .build()
    }

    @Suppress("unused") // Older extensions ask for this one.
    val cloudflareClient: OkHttpClient get() = client

    /** The name of this device's own browser, so that a pass given to it fits. */
    fun defaultUserAgentProvider(): String = SiteCheck.userAgent ?: Web.userAgent
}
