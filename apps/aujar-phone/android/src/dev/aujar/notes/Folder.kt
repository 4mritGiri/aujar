package dev.aujar.notes

import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.FileNotFoundException
import java.io.IOException

/** The sync folder, as the user chose it: `key`, and the files in `devices` and `objects`. */
class Folder private constructor(context: Context, private val tree: Uri, private val root: String) {
    class Item(val id: String, val name: String, private val mime: String?, val size: Long, val changed: Long) {
        val isFolder get() = mime == Document.MIME_TYPE_DIR
    }

    private val files = context.contentResolver

    /** What was in a folder when it was last looked at. */
    private val known = HashMap<String, Map<String, Item>>()

    private fun uri(id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    private fun list(id: String): Map<String, Item> {
        val inside = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val wanted = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED)
        val found = HashMap<String, Item>()

        // Fails when the provider of the files is gone, or the permission was taken back.
        asFile {
            val rows = files.query(inside, wanted, null, null, null) ?: throw IOException("the folder cannot be read")

            rows.use {
                while (it.moveToNext()) {
                    // One without a name is none of ours.
                    val name: String = it.getString(1) ?: continue

                    found[name] = Item(it.getString(0), name, it.getString(2), it.getLong(3), it.getLong(4))
                }
            }
        }

        return found
    }

    /** The files in `devices` or `objects`, or those beside them for "", as they are now. */
    @Synchronized
    fun look(name: String): Map<String, Item> {
        val here = list(root)
        val found = if (name.isEmpty()) here else here[name]?.let { list(it.id) } ?: emptyMap()

        known[name] = found
        return found
    }

    private fun find(path: String): Item? {
        if (!PATH.matches(path)) {
            throw IOException("no such file")
        }

        val folder = path.substringBefore('/', "")
        val name = path.substringAfter('/')

        return known[folder]?.get(name) ?: look(folder)[name]
    }

    /** `null` when it is not there. */
    @Synchronized
    fun read(path: String): ByteArray? {
        val item = find(path) ?: return null

        return try {
            asFile { files.openInputStream(uri(item.id))?.use { it.readBytes() } }
        } catch (_: FileNotFoundException) {
            known.clear()
            null
        }
    }

    @Synchronized
    fun write(path: String, bytes: ByteArray) {
        val item = find(path)

        asFile {
            val file = if (item != null) uri(item.id) else create(path)
            val out = files.openOutputStream(file, "wt") ?: throw IOException("the file cannot be written")

            out.use { it.write(bytes) }
        }
    }

    private fun create(path: String): Uri {
        val folder = path.substringBefore('/', "")

        // The key is only ever made by a computer.
        if (folder.isEmpty()) {
            throw IOException("not written")
        }

        val inside = list(root)[folder]?.let { uri(it.id) }
            ?: DocumentsContract.createDocument(files, uri(root), Document.MIME_TYPE_DIR, folder)
            ?: throw IOException("the folder cannot be made")
        val file = DocumentsContract.createDocument(files, inside, "application/octet-stream", path.substringAfter('/'))

        known.remove(folder)
        return file ?: throw IOException("the file cannot be made")
    }

    companion object {
        private const val NAME = "Aujar Sync"
        private const val BOTH = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

        /** The page cannot ask for anything else. */
        private val PATH = Regex("key|(devices|objects)/[A-Za-z0-9]{1,128}")

        /** What goes wrong in the app that keeps the files is a fault of the file, not of this app. */
        private inline fun <T> asFile(act: () -> T): T = try {
            act()
        } catch (fault: RuntimeException) {
            throw IOException(fault)
        }

        private fun kept(context: Context): SharedPreferences = context.getSharedPreferences("folder", Context.MODE_PRIVATE)

        /** The one from the last time; `null` when there is none, or it may not be used any more. */
        fun last(context: Context): Folder? {
            val tree = kept(context).getString("tree", null) ?: return null
            val root = kept(context).getString("root", null) ?: return null
            val may = context.contentResolver.persistedUriPermissions
                .find { it.uri.toString() == tree && it.isReadPermission && it.isWritePermission }

            return may?.let { Folder(context, it.uri, root) }
        }

        /** `null` when the sync folder is not the chosen one, nor in it. */
        fun choose(context: Context, tree: Uri): Folder? {
            var folder = Folder(context, tree, DocumentsContract.getTreeDocumentId(tree))
            val inside = folder.list(folder.root)

            if ("key" !in inside) {
                val named = inside[NAME]?.takeIf { it.isFolder } ?: return null

                folder = Folder(context, tree, named.id)

                if ("key" !in folder.list(folder.root)) {
                    return null
                }
            }

            forget(context)
            context.contentResolver.takePersistableUriPermission(tree, BOTH)
            kept(context).edit().putString("tree", tree.toString()).putString("root", folder.root).apply()
            return folder
        }

        fun forget(context: Context) {
            kept(context).edit().clear().apply()

            for (may in context.contentResolver.persistedUriPermissions) {
                context.contentResolver.releasePersistableUriPermission(may.uri, BOTH)
            }
        }
    }
}
