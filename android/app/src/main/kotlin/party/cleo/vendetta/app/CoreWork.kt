package party.cleo.vendetta.app

import kotlinx.coroutines.CancellationException
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.Vendetta

/** Runs `work` and returns why it failed. */
suspend fun failure(work: suspend () -> Unit): CoreException? = try {
    work()
    null
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    e as? CoreException ?: CoreException.Internal(e.message ?: e.javaClass.simpleName)
}

// Everything the core does without waiting for a website, it does at once, on the thread that asks. That is right for small answers.

/** What a screen shows of the core's own. When it can't be read, the log says why, because the reader didn't ask for anything. */
fun <T> Vendetta.quietly(work: Vendetta.() -> T): T? = try { work() } catch (e: CoreException) {
    Logbook.add("${e.title}: ${e.detail}")
    null
}

/** Work of the core at the press of a button. Says why when it can't. */
fun <T> Vendetta.attempt(work: Vendetta.() -> T): T? = try { work() } catch (e: CoreException) {
    e.tell()
    null
}
