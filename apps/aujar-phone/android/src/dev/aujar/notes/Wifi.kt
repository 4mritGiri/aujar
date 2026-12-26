package dev.aujar.notes

import java.io.DataInputStream
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket

/**
 * Carries bytes to a computer on the same network, and to nowhere else: an address on the internet, or
 * a name that would have to be looked up, is refused. What the bytes are is not known here; the page
 * has encrypted them.
 */
class Wifi {
    private var call: Socket? = null

    /** Call the first of the addresses where somebody answers, and say which it was. */
    fun open(addresses: List<String>, port: Int): String {
        close()

        for (address in addresses) {
            val socket = Socket()

            try {
                socket.connect(InetSocketAddress(near(address), port), CONNECT)
                socket.tcpNoDelay = true
                socket.soTimeout = ANSWER
                call = socket
                return address
            } catch (_: IOException) {
                socket.close()
            }
        }

        throw IOException("nobody answers")
    }

    /** Say something, and wait for the answer. */
    fun ask(bytes: ByteArray): ByteArray {
        val socket = call ?: throw IOException("nobody was called")

        try {
            val whole = ByteArray(4 + bytes.size)

            for (at in 0..3) {
                whole[at] = (bytes.size ushr (24 - 8 * at)).toByte()
            }

            bytes.copyInto(whole, 4)
            socket.getOutputStream().write(whole)

            val from = DataInputStream(socket.getInputStream())
            val length = from.readInt()

            if (length !in 0..LARGEST) {
                throw IOException("the answer is too long")
            }

            return ByteArray(length).also { from.readFully(it) }
        } catch (fault: IOException) {
            close()
            throw fault
        }
    }

    /** Ask the whole network. The address that answers with its answer, or null. */
    fun find(packet: ByteArray, port: Int): Pair<String, ByteArray>? = DatagramSocket().use { socket ->
        val everybody = InetAddress.getByAddress(ByteArray(4) { -1 })
        val answer = DatagramPacket(ByteArray(64), 64)

        socket.broadcast = true
        socket.soTimeout = FIND

        // One can be lost.
        repeat(2) {
            try {
                socket.send(DatagramPacket(packet, packet.size, everybody, port))
                socket.receive(answer)
                return answer.address.hostAddress.orEmpty() to answer.data.copyOf(answer.length)
            } catch (_: IOException) {
                // Nobody, or there is no network.
            }
        }

        return null
    }

    fun close() {
        try {
            call?.close()
        } catch (_: IOException) {
            // It is gone either way.
        }

        call = null
    }

    private companion object {
        const val CONNECT = 1500
        const val ANSWER = 20_000
        const val FIND = 700

        /** A kept file and what encryption adds. */
        const val LARGEST = 101 * 1024 * 1024

        /** From four numbers, so that no name is ever looked up. */
        fun near(address: String): InetAddress {
            val parts = address.split('.').mapNotNull { part -> part.toIntOrNull()?.takeIf { it in 0..255 } }
            val at = if (parts.size == 4) InetAddress.getByAddress(ByteArray(4) { parts[it].toByte() }) else null

            if (at !is Inet4Address || !at.isSiteLocalAddress && !at.isLinkLocalAddress) {
                throw IOException("this is not an address of the same network")
            }

            return at
        }
    }
}
