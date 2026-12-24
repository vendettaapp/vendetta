package eu.kanade.tachiyomi.network.interceptor

import okhttp3.Interceptor
import okhttp3.Response
import vendetta.SiteCheckException

/** Extensions look for it by this name, and move it behind their own. It only notices the check; the user answers it, in [ask] where the app can. */
class CloudflareInterceptor(private val ask: Interceptor = Interceptor { it.proceed(it.request()) }) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val response = ask.intercept(chain)
        if (response.code in listOf(403, 503) && response.header("cf-mitigated") == "challenge") {
            response.close()
            throw SiteCheckException(response.request.url.toString())
        }
        return response
    }
}
