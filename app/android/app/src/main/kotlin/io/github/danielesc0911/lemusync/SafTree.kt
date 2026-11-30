package io.github.danielesc0911.lemusync

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import uniffi.lemusync.ForeignEntry
import uniffi.lemusync.ForeignException
import uniffi.lemusync.ForeignTree

/**
 * One persisted tree URI, reached with DocumentsContract only. Every method is wrapped:
 * anything that is not already a ForeignException becomes Failed with a fixed code
 * (never a URI or a file name).
 */
class SafTree(context: Context, private val tree: Uri) : ForeignTree {
    private val cr: ContentResolver = context.contentResolver
    private val rootId: String = DocumentsContract.getTreeDocumentId(tree)

    private class Doc(
        val id: String,
        val isDir: Boolean,
        val size: Long, // -1 when the provider gave none
        val mtime: Long,
        val flags: Int = 0,
    )

    private class Child(val name: String, val doc: Doc)

    private inline fun <T> guard(code: String, body: () -> T): T =
        try {
            body()
        } catch (e: ForeignException) {
            throw e
        } catch (e: LimitException) {
            throw ForeignException.Failed(e.code)
        } catch (_: Throwable) {
            throw ForeignException.Failed(code)
        }

    private fun docUri(id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    private fun rootDoc() = Doc(rootId, true, -1, 0)

    /**
     * Children of a directory. A null cursor, a loading or errored cursor, a row without id or
     * name, or two rows with one name is Failed (never "empty", never a guess).
     */
    private fun children(id: String): List<Child> {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val cols = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
            Document.COLUMN_FLAGS,
        )
        val c = cr.query(uri, cols, null, null, null) ?: throw ForeignException.Failed("null_cursor")
        c.use {
            val extras = it.extras
            if (extras != null) {
                if (extras.getBoolean(DocumentsContract.EXTRA_LOADING, false)) throw ForeignException.Failed("loading")
                if (extras.getString(DocumentsContract.EXTRA_ERROR) != null) throw ForeignException.Failed("provider_error")
            }
            val out = ArrayList<Child>()
            while (it.moveToNext()) {
                val did = it.getString(0)
                val name = it.getString(1)
                if (did == null || name == null) throw ForeignException.Failed("bad_row")
                out.add(
                    Child(
                        name,
                        Doc(
                            did,
                            it.getString(2) == Document.MIME_TYPE_DIR,
                            if (it.isNull(3)) -1 else it.getLong(3),
                            if (it.isNull(4)) 0 else it.getLong(4),
                            if (it.isNull(5)) 0 else it.getInt(5),
                        ),
                    ),
                )
            }
            if (Limits.hasDuplicate(out.map { c2 -> c2.name })) throw ForeignException.Failed("duplicate_name")
            return out
        }
    }

    /** One document by URI (its own row), or null if the provider has none. */
    private fun queryDoc(uri: Uri): Pair<String, Doc>? {
        val cols = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
            Document.COLUMN_FLAGS,
        )
        cr.query(uri, cols, null, null, null)?.use {
            if (!it.moveToFirst()) return null
            val did = it.getString(0) ?: return null
            val name = it.getString(1) ?: return null
            return name to Doc(
                did,
                it.getString(2) == Document.MIME_TYPE_DIR,
                if (it.isNull(3)) -1 else it.getLong(3),
                if (it.isNull(4)) 0 else it.getLong(4),
                if (it.isNull(5)) 0 else it.getInt(5),
            )
        }
        return null
    }

    /**
     * The document at [parts] under the root, or null if a part is missing. Matching is
     * case-sensitive (like the engine's paths). [cache] holds the lookups of one call only:
     * nothing is kept across calls, so a changed folder is never read stale.
     */
    private fun resolve(parts: List<String>, cache: MutableMap<String, Doc>): Doc? {
        var cur = rootDoc()
        var key = ""
        for (p in parts) {
            key = if (key.isEmpty()) p else "$key/$p"
            val hit = cache[key]
            if (hit != null) {
                cur = hit
                continue
            }
            if (!cur.isDir) return null
            val next = children(cur.id).firstOrNull { it.name == p }?.doc ?: return null
            cache[key] = next
            cur = next
        }
        return cur
    }

    private fun walk(id: String, prefix: String, out: MutableList<ForeignEntry>) {
        for (d in children(id)) {
            val path = if (prefix.isEmpty()) d.name else "$prefix/${d.name}"
            if (d.doc.isDir) {
                out.add(ForeignEntry(path, 0uL, d.doc.mtime, true))
                walk(d.doc.id, path, out)
            } else {
                out.add(ForeignEntry(path, d.doc.size.coerceAtLeast(0).toULong(), d.doc.mtime, false))
            }
        }
    }

    private fun parts(rel: String, allowEmpty: Boolean = false): List<String> =
        Names.split(rel, allowEmpty) ?: throw ForeignException.Failed(Names.UNSAFE)

    override fun list(rel: String): List<ForeignEntry> = guard("list") {
        val p = parts(rel, allowEmpty = true)
        children(rootId) // a dead root or revoked grant fails here, before anything is NotFound
        val d = resolve(p, HashMap()) ?: throw ForeignException.NotFound()
        // A file: one entry with its own size and mtime (the mirror asks this for the mtime).
        if (!d.isDir) return@guard listOf(ForeignEntry(rel, d.size.coerceAtLeast(0).toULong(), d.mtime, false))
        val out = ArrayList<ForeignEntry>()
        walk(d.id, p.joinToString("/"), out)
        out
    }

    override fun read(rel: String): ByteArray = guard("read") {
        val d = resolve(parts(rel), HashMap()) ?: throw ForeignException.NotFound()
        if (d.isDir) throw ForeignException.Failed("is_dir")
        // Size first, from the document's own row; never read an unbounded stream.
        val size = queryDoc(docUri(d.id))?.second?.size ?: d.size
        Limits.checkSize(size)
        val s = cr.openInputStream(docUri(d.id)) ?: throw ForeignException.Failed("open")
        s.use { Limits.readBounded(it, size) }
    }

    private fun ensureDir(p: List<String>): String {
        var id = rootId
        for (name in p) {
            val hit = children(id).firstOrNull { it.name == name }?.doc
            id = if (hit != null) {
                if (!hit.isDir) throw ForeignException.Failed("not_a_dir")
                hit.id
            } else {
                val u = DocumentsContract.createDocument(cr, docUri(id), Document.MIME_TYPE_DIR, name)
                    ?: throw ForeignException.Failed("mkdir")
                DocumentsContract.getDocumentId(u)
            }
        }
        return id
    }

    override fun writeNew(rel: String, bytes: ByteArray) = guard("write_new") {
        val p = parts(rel)
        val name = p.last()
        Limits.checkSize(bytes.size.toLong())
        val parent = ensureDir(p.dropLast(1))
        if (children(parent).any { it.name == name }) throw ForeignException.AlreadyExists()
        val u = DocumentsContract.createDocument(cr, docUri(parent), "application/octet-stream", name)
            ?: throw ForeignException.Failed("create")
        // No sibling had this name, so a different name is the provider's doing (e.g. an
        // appended extension): remove the stray document and fail, never AlreadyExists.
        val shown = queryDoc(u)?.first
        if (shown != name) {
            runCatching { DocumentsContract.deleteDocument(cr, u) }
            throw ForeignException.Failed("renamed")
        }
        try {
            val s = cr.openOutputStream(u, "wt") ?: throw ForeignException.Failed("open")
            s.use { it.write(bytes) }
        } catch (e: Throwable) {
            runCatching { DocumentsContract.deleteDocument(cr, u) }
            throw e
        }
    }

    override fun replace(tmp: String, target: String) = guard("replace") {
        val tp = parts(tmp)
        val gp = parts(target)
        val cache = HashMap<String, Doc>()
        val tmpDoc = resolve(tp, cache) ?: throw ForeignException.NotFound()
        val targetDoc = resolve(gp, cache)
        // Everything is checked before the target is touched; on any failure tmp stays.
        if (tp.dropLast(1) != gp.dropLast(1)) throw ForeignException.Failed("no_rename")
        if (targetDoc != null && targetDoc.isDir) throw ForeignException.Failed("no_rename")
        if (tmpDoc.isDir || tmpDoc.flags and Document.FLAG_SUPPORTS_RENAME == 0) {
            throw ForeignException.Failed("no_rename")
        }
        if (targetDoc != null && !DocumentsContract.deleteDocument(cr, docUri(targetDoc.id))) {
            throw ForeignException.Failed("delete_target")
        }
        val renamed = DocumentsContract.renameDocument(cr, docUri(tmpDoc.id), gp.last())
            ?: throw ForeignException.Failed("rename")
        if (queryDoc(renamed)?.first != gp.last()) throw ForeignException.Failed("renamed")
        Unit
    }

    override fun delete(rel: String) = guard("delete") {
        val d = resolve(parts(rel), HashMap()) ?: return@guard
        if (d.isDir) throw ForeignException.Failed("is_dir")
        if (!DocumentsContract.deleteDocument(cr, docUri(d.id))) throw ForeignException.Failed("delete")
    }
}
