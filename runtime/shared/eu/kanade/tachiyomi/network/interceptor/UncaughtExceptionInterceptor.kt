package eu.kanade.tachiyomi.network.interceptor

import okhttp3.Interceptor
import okhttp3.Response
import java.io.IOException

/**
 * Sources look for it by this name. OkHttp only expects an [IOException] from interceptors: with anything else, such as a
 * mistake in a source's own one, it says no more than that the request was cancelled, and on Android the app ends.
 */
class UncaughtExceptionInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response =
        try {
            chain.proceed(chain.request())
        } catch (e: IOException) {
            throw e
        } catch (e: Throwable) {
            throw IOException(e.message ?: e.javaClass.simpleName, e)
        }
}
