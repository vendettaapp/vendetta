package party.cleo.vendetta.app

import java.net.InetAddress
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import okhttp3.Cookie
import okhttp3.Dns
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.dnsoverhttps.DnsOverHttps
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.core.DnsProvider
import party.cleo.vendetta.core.dnsServer
import party.cleo.vendetta.core.isLocalNetworkHost
import party.cleo.vendetta.sources.SiteCheck

/** Everything the app loads goes through here: trackers, pictures and reading sources. */
object Web {
    /** Names the app, so that sites can recognize it. */
    val userAgent = "Vendetta/${BuildConfig.VERSION_NAME} (Android)"

    /** The tag of requests that the user waits for. Only those may show a site's check. */
    object Awaited
    fun Request.Builder.markAwaited(isAwaited: Boolean) = apply { if (isAwaited) tag(Awaited::class, Awaited) }

    /** Shows a site's check to the user, and then asks the site again. */
    val siteCheckInterceptor = Interceptor { chain ->
        val sent = System.currentTimeMillis()
        val first = chain.proceed(chain.request())
        if (!isSiteCheck(first)) return@Interceptor first
        val isAwaited = chain.request().tag(Awaited::class) != null
        if (!runBlocking { SiteCheck.solve(first.request.url, sent, isAwaited) }) return@Interceptor first
        first.close()
        chain.proceed(chain.request()).also { if (isSiteCheck(it)) SiteCheck.decline(it.request.url.host) }
    }

    /** Sends and saves no cookies. The clearance of a site check is one as well, so there is nothing to ask the user. */
    val cookielessClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        // An IP address isn't looked up, and a hostname can turn out to be in the local network.
        .dns { host -> DnsResolver.lookup(host).also { found -> found.firstOrNull { LocalNetwork.isDenied(it.hostAddress.orEmpty()) }?.let { LocalNetwork.requireAccess(it.hostAddress.orEmpty()) } } }
        .addInterceptor(RequestLog)
        .addInterceptor { chain ->
            val request = chain.request()
            LocalNetwork.requireAccess(request.url.host)
            chain.proceed(if (request.header("User-Agent") != null) request else request.newBuilder().header("User-Agent", userAgent).build())
        }
        .build()

    /** Shares its cookies with web views, and with them the clearances that sites give for answering their checks. */
    val client: OkHttpClient = cookielessClient.newBuilder()
        .cookieJar(WebCookies)
        .addInterceptor(siteCheckInterceptor)
        // Runs again for every redirect, so each site gets its own.
        .addNetworkInterceptor(::addClearance)
        .build()

    fun isSiteCheck(response: Response) = response.code in listOf(403, 503) && response.header("cf-mitigated") == "challenge"

    private fun addClearance(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val clearance = WebCookies.clearanceCookies(request.url)
        if (clearance.isEmpty()) return chain.proceed(request)
        val names = clearance.map { it.substringBefore('=') }
        val others = request.header("Cookie").orEmpty().split("; ").filter { it.isNotEmpty() && it.substringBefore('=') !in names }
        val signed = request.newBuilder().header("Cookie", (others + clearance).joinToString("; "))
        // A clearance only works together with the user agent that it was given to.
        SiteCheck.userAgent?.let { signed.header("User-Agent", it) }
        return chain.proceed(signed.build())
    }
}

/** Looks up the hosts of all requests with the DNS server that the user has chosen, also for those of sources, but not for web views. */
// parity: sources.names
object DnsResolver : Dns {
    private var currentProvider = DnsProvider.SYSTEM
    @Volatile private var resolver: Dns? = null

    fun setProvider(lookup: DnsProvider) {
        if (lookup == currentProvider) return
        currentProvider = lookup
        resolver = dnsServer(lookup)?.let { known ->
            DnsOverHttps.Builder().client(OkHttpClient()).url(known.url.toHttpUrl()).bootstrapDnsHosts(known.addresses.map(InetAddress::getByName)).build()
        }
    }
    /** Hosts in the local network are only known to its own DNS server. */
    override fun lookup(hostname: String): List<InetAddress> = (resolver?.takeUnless { isLocalNetworkHost(hostname) } ?: Dns.SYSTEM).lookup(hostname)
}

fun String.host(): String? = runCatching { toHttpUrl().host }.getOrNull()
/** Whether a plugin that names these hosts may be led there. */
fun HttpUrl.isAllowed(hosts: List<String>) = isHttps && hosts.any { it == "*" || it == host || (it.startsWith("*.") && host.endsWith(it.drop(1))) }
/** Scheme, host and port, which together identify a server. */
fun HttpUrl.hasOriginOf(other: HttpUrl) = scheme == other.scheme && host == other.host && port == other.port
