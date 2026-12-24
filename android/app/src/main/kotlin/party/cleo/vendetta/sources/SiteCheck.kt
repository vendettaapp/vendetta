package party.cleo.vendetta.sources

import android.webkit.WebSettings
import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import party.cleo.vendetta.BuildConfig
import party.cleo.vendetta.app.MainActivity
import party.cleo.vendetta.app.VendettaApp
import party.cleo.vendetta.app.WebCookies

/**
 * When Cloudflare asks whether there is a person, this shows its page so that the user can answer.
 * The pass that Cloudflare then gives is used for later requests to the same site, until it runs out.
 */
// parity: sources.check
object SiteCheck {
    /** The page that has a question. */
    var open by mutableStateOf<CheckPage?>(null)
        private set

    /** Sites whose page was closed, or whose pass didn't work. They only ask again after "Open Check". */
    private val declined: MutableSet<String> = ConcurrentHashMap.newKeySet()
    /** When a site let its page through. */
    private val passed = ConcurrentHashMap<String, Long>()
    private val turn = Mutex()
    /** The page that is asked now, whether or not it is on screen. */
    private var current: CheckPage? = null

    /** The browser name of the check's web view. */
    val userAgent by lazy { runCatching { "${WebSettings.getDefaultUserAgent(VendettaApp.context)} Vendetta/${BuildConfig.VERSION_NAME}" }.getOrNull() }

    fun decline(host: String?) { host?.let(declined::add) }
    fun allow(host: String?) { host?.let(declined::remove) }
    /** The screen that showed it is gone, so nobody can answer it. */
    fun giveUp() { current?.finish(false) }

    /** Whether a request that was sent at [sent] and refused is worth sending again. */
    suspend fun pass(url: HttpUrl, sent: Long): Boolean {
        if (url.host in declined) return false
        // One page at a time. Sites share a pass between their subdomains, so the page before may have settled this one.
        return turn.withLock {
            if (url.host in declined) return false
            if (passed.any { (host, at) -> at > sent && (host == url.host || WebCookies.pass(url).isNotEmpty()) }) return true
            show(url)
        }
    }

    private suspend fun show(url: HttpUrl): Boolean = withContext(Dispatchers.Main) {
        val activity = MainActivity.current ?: return@withContext false
        val page = CheckPage(url, WebView(activity))
        // The web view may still have a pass from before, and then there is nothing to ask.
        page.onQuestion = { open = page }
        current = page
        page.load()
        // Others wait behind this one, so a page that never says anything doesn't get forever.
        val limit = launch {
            delay(30_000)
            if (open !== page) page.finish(false)
        }
        val isThrough = page.result.await()
        limit.cancel()
        current = null
        val asked = open === page
        open = null
        page.view.destroy()
        if (isThrough) passed[url.host] = System.currentTimeMillis() else if (asked) decline(url.host)
        isThrough
    }
}
