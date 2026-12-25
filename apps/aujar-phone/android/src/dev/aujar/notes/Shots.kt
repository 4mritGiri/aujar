package dev.aujar.notes

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/** The one photo that the camera app was asked for. It is deleted before the next one. */
class Shots : ContentProvider() {
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val context = context

        if (uri != PHOTO || context == null) {
            throw FileNotFoundException()
        }

        return ParcelFileDescriptor.open(file(context), ParcelFileDescriptor.parseMode(mode))
    }

    override fun query(uri: Uri, columns: Array<String>?, where: String?, values: Array<String>?, order: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply {
            addRow(arrayOf<Any>("photo.jpg", context?.let { file(it).length() } ?: 0L))
        }

    override fun onCreate() = true

    override fun getType(uri: Uri) = "image/jpeg"

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, where: String?, values: Array<String>?) = 0

    override fun update(uri: Uri, set: ContentValues?, where: String?, values: Array<String>?) = 0

    companion object {
        val PHOTO: Uri = Uri.parse("content://dev.aujar.notes.shots/photo.jpg")

        fun file(context: Context) = File(context.cacheDir, "photo.jpg")
    }
}
