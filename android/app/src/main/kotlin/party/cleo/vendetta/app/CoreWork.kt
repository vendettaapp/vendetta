package party.cleo.vendetta.app

import android.system.ErrnoException
import android.system.OsConstants
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.LogArea
import party.cleo.vendetta.core.LogLevel
import party.cleo.vendetta.core.Vendetta

/** Runs `work` and returns why it failed. */
suspend fun failure(work: suspend () -> Unit): CoreException? = try {
    work()
    null
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    val number = (e.cause as? ErrnoException)?.errno
    if (number == OsConstants.ENOSPC || number == OsConstants.EDQUOT) CoreException.StorageFull()
    else e as? CoreException ?: CoreException.Internal(e.message ?: e.javaClass.simpleName)
}

/** Loads of which only the last one counts. */
class LatestLoad {
    var isLoading by mutableStateOf(false)
        private set
    private var latest = 0

    /** [work] can ask whether another one began since. Also ends when the user leaves, or the screen would wait forever once they are back. */
    suspend fun run(work: suspend (isLatest: () -> Boolean) -> Unit) {
        latest += 1
        val mine = latest
        isLoading = true
        try { work { mine == latest } } finally { if (mine == latest) isLoading = false }
    }
}

// Everything the core does without waiting for a website, it does at once, on the thread that asks. That is right for small answers.
// What goes through a whole library, a history or all chapters of a series belongs into `runInBackground`.

fun CoreException.log() { if (this !is CoreException.Cancelled) Logbook.add(LogLevel.WARNING, LogArea.APP, "Something didn't work: $logText") }

/** Something large of the core's own, asked for again when a key changes. The last answer stays until there is another one. */
@Composable
fun <T : Any> rememberFromCore(vararg keys: Any?, work: Vendetta.() -> T): T? {
    val app = app
    var last by remember { mutableStateOf<T?>(null) }
    LaunchedEffect(*keys) { app.runInBackground { logErrors(work) }?.let { last = it } }
    return last
}

/** For what a screen loads by itself. An error is only logged, because the user didn't ask for anything. */
fun <T> Vendetta.logErrors(work: Vendetta.() -> T): T? = try { work() } catch (e: CoreException) {
    e.log()
    null
}

/** For an action of the user. An error is logged and shown in an alert. */
fun <T> Vendetta.showErrors(work: Vendetta.() -> T): T? = try { work() } catch (e: CoreException) {
    e.tell()
    null
}
