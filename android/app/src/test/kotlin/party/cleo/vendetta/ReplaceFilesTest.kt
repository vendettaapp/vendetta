package party.cleo.vendetta

import java.io.IOException
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import party.cleo.vendetta.settings.replaceFiles

class ReplaceFilesTest {
    private val folder = mutableMapOf<String, String>()

    // All tests get the same instance of this class.
    @BeforeTest
    fun prepareFolder() {
        folder.clear()
        folder["a"] = "old backup"
    }

    private fun replace(new: String = "a (1)", delete: (String) -> Unit = { folder.remove(it) }, write: (String) -> Unit) =
        replaceFiles(folder.keys.toList(), create = { new.also { folder[it] = "" } }, write, delete)

    @Test
    fun oldFileIsDeletedAfterTheNewOneIsComplete() {
        replace {
            assertEquals("old backup", folder["a"])
            folder[it] = "new backup"
        }
        assertEquals(mapOf("a (1)" to "new backup"), folder.toMap())
    }

    @Test
    fun oldFileStaysWhenTheNewOneCannotBeWritten() {
        for (error in listOf(IOException("full"), SecurityException("no access"))) {
            assertFailsWith<Exception> { replace { folder[it] = "new"; throw error } }
            assertEquals(mapOf("a" to "old backup"), folder.toMap())
        }
    }

    @Test
    fun newFileCountsWhenTheOldOneCannotBeDeleted() {
        replace(delete = { throw IOException() }) { folder[it] = "new backup" }
        assertEquals("new backup", folder["a (1)"])
    }

    @Test
    fun foldersCanReturnTheExistingFile() {
        replace(new = "a") { folder[it] = "new backup" }
        assertEquals(mapOf("a" to "new backup"), folder.toMap())
    }
}
