package eu.kanade.tachiyomi.network

import android.content.Context
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import java.io.File
import java.util.concurrent.TimeUnit
import okhttp3.Cache
import okhttp3.OkHttpClient
import party.cleo.vendetta.app.Web
import party.cleo.vendetta.sources.SiteCheck

/** The HTTP client that extensions get. It shares its cookies, and the clearances of answered checks, with the app. */
class NetworkHelper(context: Context) {
    val client: OkHttpClient by lazy {
        Web.client.newBuilder()
            .apply {
                interceptors().addAll(0, listOf(UncaughtExceptionInterceptor(), UserAgentInterceptor(::defaultUserAgentProvider)))
                // `ExtensionHost` shows the check, because only it knows whether the user waits.
                interceptors().remove(Web.siteCheckInterceptor)
                addInterceptor(CloudflareInterceptor())
            }
            .connectTimeout(30, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .cache(Cache(File(context.cacheDir, "extension-web"), 20L shl 20))
            .build()
    }

    @Suppress("unused") // Older extensions ask for this one.
    val cloudflareClient: OkHttpClient get() = client

    /** The user agent of this device's web view, because a clearance only works with the one that it was given to. */
    fun defaultUserAgentProvider(): String = SiteCheck.userAgent ?: Web.userAgent
}
