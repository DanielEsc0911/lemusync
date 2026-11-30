package io.github.danielesc0911.lemusync

import java.io.ByteArrayInputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LimitsTest {
    private fun code(body: () -> Unit): String? =
        try {
            body()
            null
        } catch (e: LimitException) {
            e.code
        }

    @Test fun duplicateNamesAreCaseSensitive() {
        assertTrue(Limits.hasDuplicate(listOf("a", "b", "a")))
        assertFalse(Limits.hasDuplicate(listOf("a", "A")))
        assertFalse(Limits.hasDuplicate(emptyList()))
    }

    @Test fun sizeCap() {
        assertNull(code { Limits.checkSize(10, cap = 10) })
        assertEquals("too_big", code { Limits.checkSize(11, cap = 10) })
    }

    @Test fun readsKnownSize() {
        val data = ByteArray(100) { it.toByte() }
        assertArrayEquals(data, Limits.readBounded(ByteArrayInputStream(data), 100, cap = 1000))
        assertEquals(0, Limits.readBounded(ByteArrayInputStream(ByteArray(0)), 0, cap = 10).size)
    }

    @Test fun shorterStreamReturnsWhatWasRead() {
        assertEquals(5, Limits.readBounded(ByteArrayInputStream(ByteArray(5)), 8, cap = 100).size)
    }

    @Test fun longerStreamThanExpectedFails() {
        assertEquals("size_changed", code { Limits.readBounded(ByteArrayInputStream(ByteArray(9)), 8, cap = 100) })
    }

    @Test fun unknownSizeIsBoundedByCap() {
        val ok = ByteArray(20_000)
        assertEquals(20_000, Limits.readBounded(ByteArrayInputStream(ok), -1, cap = 32_768).size)
        assertEquals("too_big", code { Limits.readBounded(ByteArrayInputStream(ByteArray(40_000)), -1, cap = 32_768) })
        assertEquals(32_768, Limits.readBounded(ByteArrayInputStream(ByteArray(32_768)), -1, cap = 32_768).size)
    }

    @Test fun overCapKnownSizeFailsBeforeReading() {
        val s = object : java.io.InputStream() {
            override fun read(): Int = throw AssertionError("must not read")
        }
        assertEquals("too_big", code { Limits.readBounded(s, 11, cap = 10) })
    }

    @Test fun emulatorArgAcceptsStringOrMap() {
        assertEquals("dolphin", Limits.emulatorArg("dolphin"))
        assertEquals("dolphin", Limits.emulatorArg(mapOf("emulator" to "dolphin")))
        assertNull(Limits.emulatorArg(mapOf("emulator" to 3)))
        assertNull(Limits.emulatorArg(null))
        assertNull(Limits.emulatorArg(42))
    }
}
