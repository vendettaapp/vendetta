package party.cleo.vendetta

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import party.cleo.vendetta.app.LatestLoad
import party.cleo.vendetta.app.failure

class LatestLoadTest {
    @Test
    fun leavingEndsALoad() = runBlocking {
        val loads = LatestLoad()
        val screen = launch { loads.run { failure { awaitCancellation() } } }
        yield()
        assertTrue(loads.isLoading)
        screen.cancelAndJoin()
        assertFalse(loads.isLoading)
    }

    @Test
    fun onlyTheLastOneCounts() = runBlocking {
        val loads = LatestLoad()
        val shown = mutableListOf<String>()
        val first = CompletableDeferred<Unit>()
        val second = CompletableDeferred<Unit>()
        fun load(name: String, answer: CompletableDeferred<Unit>) = launch {
            loads.run { isLatest ->
                answer.await()
                if (isLatest()) shown += name
            }
        }
        val old = load("old", first)
        yield()
        val new = load("new", second)
        yield()
        first.complete(Unit)
        old.join()
        assertTrue(loads.isLoading, "the new one is still on its way")
        second.complete(Unit)
        new.join()
        assertFalse(loads.isLoading)
        assertEquals(listOf("new"), shown)
    }
}
