package io.github.danielesc0911.lemusync

import java.security.MessageDigest

/** Pure helpers (no Android types) so they run in JVM unit tests. */
object Names {
    const val UNSAFE = "unsafe_name"

    /** True for a plain path component: not empty, `.`, `..`, and no `/`, `\` or NUL. */
    fun isSafeComponent(c: String): Boolean =
        c.isNotEmpty() && c != "." && c != ".." &&
            c.none { it == '/' || it == '\\' || it == '\u0000' }

    /**
     * Splits a '/'-separated relative path into checked components, or null if any is unsafe.
     * An empty string is the root (no components) only when [allowEmpty].
     */
    fun split(rel: String, allowEmpty: Boolean): List<String>? {
        if (rel.isEmpty()) return if (allowEmpty) emptyList() else null
        val parts = rel.split('/')
        return if (parts.all { isSafeComponent(it) }) parts else null
    }

    /** File name of a secret: sha256 of its name in lowercase hex (no secret name touches the disk). */
    fun secretFileName(name: String): String =
        MessageDigest.getInstance("SHA-256").digest(name.toByteArray(Charsets.UTF_8))
            .joinToString("") { "%02x".format(it) }
}

/** Raised by pure helpers; the glue maps [code] to `Failed(code)`. */
class LimitException(val code: String) : Exception(code)

object Limits {
    const val MAX_BYTES = 64L * 1024 * 1024

    /** True if any name appears twice. Matching is case-sensitive, like the engine's paths. */
    fun hasDuplicate(names: List<String>): Boolean = names.toHashSet().size != names.size

    /** Fails with `too_big` over [cap] before allocating. */
    fun checkSize(size: Long, cap: Long = MAX_BYTES) {
        if (size > cap) throw LimitException("too_big")
    }

    /**
     * Reads a stream into a pre-sized array when [expected] is known (>= 0), else up to [cap].
     * More bytes than expected, or over [cap], is an error; fewer returns what was read.
     */
    fun readBounded(s: java.io.InputStream, expected: Long, cap: Long = MAX_BYTES): ByteArray {
        checkSize(expected, cap)
        var arr = ByteArray(if (expected >= 0) expected.toInt() else 8192)
        var n = 0
        while (true) {
            if (n == arr.size) {
                if (expected >= 0) {
                    if (s.read() != -1) throw LimitException("size_changed")
                    return arr
                }
                if (arr.size.toLong() >= cap) {
                    if (s.read() != -1) throw LimitException("too_big")
                    return arr
                }
                arr = arr.copyOf(minOf(arr.size.toLong() * 2, cap).toInt())
            }
            val r = s.read(arr, n, arr.size - n)
            if (r < 0) return if (n == arr.size) arr else arr.copyOf(n)
            n += r
        }
    }

    /** The emulator name from a `lemusync/folders` call: a bare string or `{emulator: ...}`. */
    fun emulatorArg(a: Any?): String? = when (a) {
        is String -> a
        is Map<*, *> -> a["emulator"] as? String
        else -> null
    }
}

/** `{emulator -> tree URI}` kept in SharedPreferences, one entry per key with a prefix. */
object TreeStore {
    private const val PREFIX = "tree."

    fun key(emulator: String): String = PREFIX + emulator

    fun emulatorOf(key: String): String? =
        if (key.startsWith(PREFIX) && key.length > PREFIX.length) key.substring(PREFIX.length) else null

    fun encode(map: Map<String, String>): Map<String, String> =
        map.entries.associate { key(it.key) to it.value }

    /** Keeps only well-formed entries with string values; everything else is ignored. */
    fun decode(all: Map<String, *>): Map<String, String> {
        val out = HashMap<String, String>()
        for ((k, v) in all) {
            val e = emulatorOf(k) ?: continue
            if (v is String && v.isNotEmpty()) out[e] = v
        }
        return out
    }
}
