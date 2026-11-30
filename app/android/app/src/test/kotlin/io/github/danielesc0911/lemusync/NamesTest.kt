package io.github.danielesc0911.lemusync

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NamesTest {
    @Test fun rejectsUnsafeComponents() {
        for (c in listOf("", ".", "..", "a/b", "a\\b", "a\u0000b")) assertFalse(c, Names.isSafeComponent(c))
        for (c in listOf("a", "Card A", "x.gci", "..a")) assertTrue(c, Names.isSafeComponent(c))
    }

    @Test fun splitChecksEveryPart() {
        assertEquals(listOf("GC", "USA"), Names.split("GC/USA", false))
        assertNull(Names.split("GC//USA", false))
        assertNull(Names.split("/GC", false))
        assertNull(Names.split("GC/..", false))
        assertNull(Names.split("a\\b", false))
        assertNull(Names.split("a\u0000", false))
        assertNull(Names.split("", false))
        assertEquals(emptyList<String>(), Names.split("", true))
    }

    @Test fun secretFileNameIsSha256Hex() {
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Names.secretFileName("abc"))
        assertNotEquals(Names.secretFileName("a"), Names.secretFileName("b"))
        assertEquals(64, Names.secretFileName("s3/key").length)
    }

    @Test fun treeStoreRoundTrip() {
        val m = mapOf("dolphin" to "content://x/tree/1", "other" to "content://y")
        assertEquals(m, TreeStore.decode(TreeStore.encode(m)))
        val noisy = TreeStore.encode(m) + mapOf("unrelated" to "z", "tree." to "q", "tree.n" to 5)
        assertEquals(m, TreeStore.decode(noisy))
    }
}
