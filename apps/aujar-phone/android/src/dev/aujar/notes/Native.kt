package dev.aujar.notes

/** What the library does (`apps/aujar-phone-link`). What goes wrong comes as an exception with words for the user. */
object Native {
    /** The first thing to call. Whether this phone belongs to a computer. */
    external fun open(root: String, lock: ByteArray): Boolean

    /** Waits until the user has answered on the computer. Gives its name. */
    external fun join(code: String, name: String): String
    external fun cancel()
    external fun write(path: String, bytes: ByteArray)
    external fun keys(): ByteArray
    external fun view(): String
    external fun hurry()
    external fun rest(rests: Boolean)

    /** Waits for what happens. Empty when nothing did. */
    external fun next(seconds: Int): String
    external fun leave()
}
