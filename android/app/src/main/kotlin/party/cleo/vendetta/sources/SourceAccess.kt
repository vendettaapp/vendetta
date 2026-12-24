package party.cleo.vendetta.sources

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import party.cleo.vendetta.app.Web
import party.cleo.vendetta.app.hasOriginOf
import party.cleo.vendetta.core.ServerLogin

/** The logins of reading servers, added to requests for covers and pages that the app loads itself. Sources never get this client. */
object SourceAccess {
    @Volatile var logins: List<ServerLogin> = emptyList()

    /** For pictures. */
    val client: OkHttpClient by lazy {
        // Runs again for every redirect, so nothing goes along to another site.
        Web.client.newBuilder().addNetworkInterceptor { chain ->
            val request = chain.request()
            val login = logins.firstOrNull { covers(request.url, it) }
            chain.proceed(if (login != null) request.newBuilder().header("Authorization", login.authorization).build() else request)
        }.build()
    }

    /** Only the server itself and what is below its address. */
    private fun covers(url: HttpUrl, login: ServerLogin): Boolean {
        val server = login.url.toHttpUrlOrNull() ?: return false
        return url.hasOriginOf(server) && "${url.encodedPath}/".startsWith("${server.encodedPath.trimEnd('/')}/")
    }
}
