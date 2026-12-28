package eu.kanade.tachiyomi.network.interceptor

import okhttp3.Interceptor
import okhttp3.Response
import vendetta.SiteCheckException

/**
 * Throws a [SiteCheckException] when a site responds with a check. Extensions find this class by its name and move it behind their own interceptors.
 * The app can show the check to the user and repeat the call then. Nothing completes a check automatically.
 */
class CloudflareInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val response = chain.proceed(chain.request())
        if (response.code in listOf(403, 503) && response.header("cf-mitigated") == "challenge") {
            response.close()
            throw SiteCheckException(response.request.url.toString())
        }
        return response
    }
}
