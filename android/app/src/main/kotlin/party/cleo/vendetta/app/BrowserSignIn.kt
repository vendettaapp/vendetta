package party.cleo.vendetta.app

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.browser.customtabs.CustomTabsIntent
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import party.cleo.vendetta.core.CoreException

/** Signs in with the browser, which shares its cookies, so a user the account that is signed in there only has to agree. */
// parity: trackers.sign-in
object BrowserSignIn {
    private var pendingResult: CompletableDeferred<String>? = null

    suspend fun run(url: String): String = withContext(Dispatchers.Main) {
        pendingResult?.completeExceptionally(CoreException.Cancelled())
        val activity = MainActivity.current ?: throw CoreException.Cancelled()
        val answer = CompletableDeferred<String>().also { pendingResult = it }
        try {
            CustomTabsIntent.Builder().build().launchUrl(activity, Uri.parse(url))
        } catch (_: ActivityNotFoundException) {
            throw CoreException.Internal(T.android.signingInNeedsABrowser)
        }
        answer.await()
    }

    fun handleRedirect(address: String) { pendingResult?.complete(address) }

    /** Back in the app without an answer means that the browser was closed. */
    suspend fun cancelIfAbandoned() {
        val open = pendingResult ?: return
        delay(1000)
        open.completeExceptionally(CoreException.Cancelled())
    }
}

/** Where the browser goes after signing in. */
class SignInActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        intent.dataString?.let(BrowserSignIn::handleRedirect)
        // Closes the browser on top of the app.
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
        finish()
    }
}
