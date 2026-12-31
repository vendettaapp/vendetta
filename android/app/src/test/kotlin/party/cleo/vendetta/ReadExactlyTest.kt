package party.cleo.vendetta

import java.io.ByteArrayInputStream
import java.io.InputStream
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertNull
import party.cleo.vendetta.settings.readExactly

class ReadExactlyTest {
    private val content = ByteArray(1000) { it.toByte() }
    /** Returns a few bytes at a time, as files from the network do. */
    private fun open() = object : InputStream() {
        private val source = ByteArrayInputStream(content)
        override fun read() = source.read()
        override fun read(target: ByteArray, offset: Int, length: Int) = source.read(target, offset, minOf(length, 7))
    }

    @Test
    fun aFileOfTheReportedSizeIsRead() = assertContentEquals(content, open().readExactly(content.size))

    @Test
    fun aWrongSizeIsNoticed() {
        assertNull(open().readExactly(content.size - 1))
        assertNull(open().readExactly(content.size + 1))
    }
}
