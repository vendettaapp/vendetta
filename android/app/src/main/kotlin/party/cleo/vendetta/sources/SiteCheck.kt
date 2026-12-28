package party.cleo.vendetta.sources

import android.webkit.WebSettings
import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.WebCookies

/**
 * Shows Cloudflare's check so that the user can answer it.
 * The clearance that Cloudflare then gives is used for later requests to the same site, until it runs out.
 */
// parity: sources.check
object SiteCheck {
    /** The page that has a question. */
    var visiblePage by mutableStateOf<SiteCheckPage?>(null)
        private set

    /** Sites whose page was closed, or whose clearance didn't work. They only ask again after "Open Check". */
    private val declinedHosts: MutableSet<String> = ConcurrentHashMap.newKeySet()
    /** Sites that the user waits for. For the others nothing opens by itself. */
    private val foregroundHosts: MutableSet<String> = ConcurrentHashMap.newKeySet()
    /** Sites whose check didn't pass without the user. Requests in the background don't load it again, as others wait behind it. */
    private val interactiveHosts: MutableSet<String> = ConcurrentHashMap.newKeySet()
    /** When a site let its page through. */
    private val solvedAt = ConcurrentHashMap<String, Long>()
    private val checkMutex = Mutex()
    /** The page that is asked now, whether or not it is on screen. */
    private var currentPage: SiteCheckPage? = null

    /** The user agent of the check's web view. */
    val userAgent by lazy { runCatching { "${WebSettings.getDefaultUserAgent(VendettaApp.context)} Vendetta/${BuildConfig.VERSION_NAME}" }.getOrNull() }

    fun decline(host: String?) { host?.let(declinedHosts::add) }
    private fun allow(host: String) { declinedHosts -= host }
    /** After a tap on "Open Check": shows the check of a page that a site refused. Without an address there is nothing to check. */
    suspend fun open(address: String?) {
        val url = address?.toHttpUrlOrNull() ?: return
        allow(url.host)
        solve(url, System.currentTimeMillis(), canPrompt = true)
    }
    /** The screen that showed it is gone, so it can't be answered. */
    fun cancelCurrent() { currentPage?.finish(false) }

    /**
     * Whether a request that was sent at [requestedAt] and refused is worth sending again. The check only shows with [canPrompt], for what the user
     * waits for. Otherwise an error with a button takes the place of the result.
     */
    suspend fun solve(url: HttpUrl, requestedAt: Long, canPrompt: Boolean): Boolean {
        fun isRefused() = url.host in declinedHosts || (!canPrompt && url.host in interactiveHosts)
        if (isRefused()) return false
        if (canPrompt) foregroundHosts += url.host
        // One page at a time. Sites share a clearance between their subdomains, so the page before may have settled this one.
        return try {
            checkMutex.withLock {
                val isSettled = solvedAt.any { (host, at) -> at > requestedAt && (host == url.host || WebCookies.clearanceCookies(url).isNotEmpty()) }
                // The page before may have been for the same site, and has removed it then.
                if (canPrompt) foregroundHosts += url.host
                if (isRefused()) false else isSettled || show(url)
            }
        } finally { foregroundHosts -= url.host }
    }

    /** Stays until the user has answered it, even if what waited for it was given up, such as a search after more was typed. */
    private suspend fun show(url: HttpUrl): Boolean = withContext(Dispatchers.Main + NonCancellable) {
        val activity = MainActivity.current ?: return@withContext false
        // Not every device has a web view, and it is missing while the system updates it.
        val view = runCatching { WebView(activity) }.getOrNull() ?: return@withContext false
        val page = SiteCheckPage(url, view)
        // The web view may still have an earlier clearance, and then there is nothing to ask.
        page.onInteractionNeeded = {
            if (url.host in foregroundHosts) visiblePage = page else {
                interactiveHosts += url.host
                page.finish(false)
            }
        }
        currentPage = page
        page.load()
        // Others wait behind this one, so a page that never says anything doesn't get forever.
        val limit = launch {
            delay(30_000)
            if (visiblePage !== page) page.finish(false)
        }
        val isSolved = page.result.await()
        limit.cancel()
        currentPage = null
        val asked = visiblePage === page
        visiblePage = null
        page.view.destroy()
        if (isSolved) {
            solvedAt[url.host] = System.currentTimeMillis()
            interactiveHosts -= url.host
        } else if (asked) decline(url.host)
        isSolved
    }
}
