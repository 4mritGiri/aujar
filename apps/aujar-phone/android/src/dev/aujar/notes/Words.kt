package dev.aujar.notes

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.concurrent.thread

/**
 * Reads the words in a picture with the program of `modules/ocr`. It is packed like a library, and runs as a
 * process of its own: its memory is free again when it is done.
 */
class Words(private val context: Context) {
    private val program = File(context.applicationInfo.nativeLibraryDir, "libread_words.so")

    /** Only processors with 64 bits have it. */
    val canRead = program.canExecute()

    fun read(jpeg: ByteArray): String {
        val picture = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size,
            BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.ARGB_8888 })
            ?: throw IOException("the picture cannot be used")
        val (wide, high) = picture.width to picture.height
        val dots = ByteBuffer.allocate(picture.byteCount)

        picture.copyPixelsToBuffer(dots)
        picture.recycle()

        val running = ProcessBuilder(program.path).start()
        var fault = ""
        // Both ends at once, or one waits for the other.
        val told = thread { fault = running.errorStream.use { it.readBytes() }.decodeToString() }

        try {
            val models = MODELS.map { name -> context.assets.open(name).use { it.readBytes() } }

            DataOutputStream(running.outputStream).use { out ->
                (models.map { it.size } + wide + high).forEach(out::writeInt)
                models.forEach(out::write)
                out.write(dots.array())
            }

            val words = running.inputStream.use { it.readBytes() }.decodeToString()

            told.join()

            if (running.waitFor() != 0)
                throw IOException("the words could not be read: ${fault.take(200)}")

            return words
        } finally {
            running.destroy()
        }
    }

    private companion object {
        val MODELS = listOf("find.onnx", "quick.onnx", "sure.onnx", "numerals.onnx")
    }
}
