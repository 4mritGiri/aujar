package dev.aujar.notes

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * What other apps get to see, one at a time: the photo that the camera app was asked for, and the
 * file that the user shares. Each is deleted before the next one.
 */
class Shots : ContentProvider() {
    /** The photo, or what is shared under just this name. */
    private fun fileOf(uri: Uri): File? {
        val context = context ?: return null

        if (uri == PHOTO) {
            return file(context)
        }

        val (place, number, name) = uri.pathSegments.takeIf { it.size == 3 } ?: return null

        return given(context).takeIf { place == "given" && it.name == name && number == it.parentFile?.name }
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val file = fileOf(uri) ?: throw FileNotFoundException()

        // Only the camera writes.
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(if (uri == PHOTO) mode else "r"))
    }

    override fun query(uri: Uri, columns: Array<String>?, where: String?, values: Array<String>?, order: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply {
            fileOf(uri)?.let { addRow(arrayOf<Any>(it.name, it.length())) }
        }

    override fun onCreate() = true

    override fun getType(uri: Uri) = MimeTypeMap.getSingleton()
        .getMimeTypeFromExtension(uri.lastPathSegment.orEmpty().substringAfterLast('.').lowercase())
        ?: "application/octet-stream"

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, where: String?, values: Array<String>?) = 0

    override fun update(uri: Uri, set: ContentValues?, where: String?, values: Array<String>?) = 0

    companion object {
        private const val PLACE = "dev.aujar.notes.shots"
        val PHOTO: Uri = Uri.parse("content://$PLACE/photo.jpg")

        fun file(context: Context) = File(context.cacheDir, "photo.jpg")

        private fun folder(context: Context) = File(context.cacheDir, "given")

        /** What is shared now. */
        private fun given(context: Context) = folder(context).walk().firstOrNull { it.isFile } ?: File("")

        /** Keep a file for another app, in the place of the one before. Its address. */
        fun give(context: Context, name: String, bytes: ByteArray): Uri {
            val safe = name.map { if (it == '/' || it < ' ') ' ' else it }.joinToString("").trim().trimStart('.')
            val number = System.currentTimeMillis().toString()
            val to = File(File(folder(context).apply { deleteRecursively() }, number), safe.ifEmpty { "File" })

            to.parentFile?.mkdirs()
            to.writeBytes(bytes)
            return Uri.Builder().scheme("content").authority(PLACE).appendPath("given").appendPath(number)
                .appendPath(to.name).build()
        }
    }
}
