package eu.kanade.tachiyomi.network.interceptor

import okhttp3.Interceptor
import okhttp3.Response
import java.io.IOException

/**
 * Wraps other exceptions in an [IOException], the only kind that OkHttp expects from interceptors. Without it, a bug in a source's
 * interceptor would only be reported as a cancelled request, and would crash the app on Android. Sources find this class by its name.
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
