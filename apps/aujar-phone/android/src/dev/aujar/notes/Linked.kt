package dev.aujar.notes

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import android.net.wifi.WifiManager
import android.os.PowerManager
import android.os.Process
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.concurrent.thread

/**
 * Aujar Link on this phone: the notes go to the computers directly, and what they have comes here. The library does
 * the work; this starts it, keeps its key, and tells it when there is a network and when somebody looks. The window
 * and the service (`Keep`) both use it.
 */
object Linked {
    /** Older processors have no such library; then a computer is connected the old way (`Wifi.kt`). */
    val can: Boolean by lazy {
        try {
            System.loadLibrary("aujar_phone_link")
            true
        } catch (_: UnsatisfiedLinkError) {
            false
        }
    }

    @Volatile
    private var on = false

    /** Hears what happens, for as long as there is a window. */
    @Volatile
    var page: ((String) -> Unit)? = null

    /** The browser in the window has files open that cannot be deleted under it. */
    @Volatile
    var hasPage = false

    private fun root(context: Context) = File(context.filesDir, "link")

    /** `devices`, `objects` and `parted` are in it. */
    fun files(context: Context) = File(root(context), "files")

    private fun kept(context: Context) = context.getSharedPreferences("link", Context.MODE_PRIVATE)

    /** Whether there is something to go on with, without starting it. */
    fun has(context: Context) = File(root(context), "link.json").exists()

    /** Go on if this phone belongs to a computer. Whether it does. Takes a moment the first time. */
    @Synchronized
    fun start(context: Context): Boolean {
        if (on) {
            return true
        }

        if (!can || !has(context)) {
            return false
        }

        return try {
            Native.open(root(context).path, lock(context) ?: return false).also { if (it) begin(context) }
        } catch (_: RuntimeException) {
            // It cannot be read now. Nothing is deleted: the next start may be able to.
            false
        }
    }

    /** `code` is the text that was scanned. Gives the name of the computer. */
    fun join(context: Context, code: String, name: String): String {
        if (!can) {
            throw IOException("This phone is too old for it")
        }

        synchronized(this) {
            // So that the library is there. A key that is lost is no loss: what it opened is replaced.
            val key = if (on) null else lock(context) ?: newLock(context)

            if (key != null && Native.open(root(context).path, key)) {
                begin(context)
            }
        }

        val computer = Native.join(code, name)

        synchronized(this) {
            begin(context)
        }

        kept(context).edit().remove("gone").apply()
        keep(context)
        return computer
    }

    private fun begin(context: Context) {
        val app = context.applicationContext

        if (!on) {
            on = true
            watch(app)
            thread(name = "link") { listen(app) }
        }
    }

    private fun listen(app: Context) {
        while (on) {
            val said = try {
                Native.next(60)
            } catch (_: RuntimeException) {
                Thread.sleep(1000)
                continue
            }

            if (said.startsWith("removed")) {
                gone(app, said.removePrefix("removed").trim())
            } else if (said.isNotEmpty()) {
                page?.invoke(said)
            }
        }
    }

    /** The user does not want it any more. */
    fun leave(context: Context) {
        val was = on

        stop(context)

        if (was) {
            Native.leave()
        }

        root(context).deleteRecursively()
    }

    private fun stop(context: Context) {
        on = false
        unwatch(context.applicationContext)
        context.stopService(Intent(context, Keep::class.java))
    }

    /**
     * Another device took this phone off the list. The library has deleted the notes and keys that it had; here goes
     * what the page has. Nobody has to open the app for it.
     */
    private fun gone(app: Context, by: String) {
        stop(app)
        kept(app).edit().putString("gone", by.ifEmpty { "Another device" }).commit()
        root(app).deleteRecursively()
        Bell.forget(app)
        tell(app, by)

        val told = page

        when {
            told != null -> told("removed")
            hasPage -> {
                // The window is closed, and its browser still holds its files in this process, which nobody needs now.
                clean(app)
                Process.killProcess(Process.myPid())
            }
            else -> clean(app)
        }
    }

    /** All that the page kept. It must not be open. */
    private fun clean(context: Context) = File(context.dataDir, "app_webview").deleteRecursively()

    /** Who took this phone off the list, once. The page deletes what it has before it asks. */
    fun gone(context: Context): String = kept(context).getString("gone", null).orEmpty()

    fun goneSeen(context: Context) = kept(context).edit().remove("gone").apply()

    private fun tell(context: Context, by: String) {
        val shown = context.getSystemService(NotificationManager::class.java)
        val open = PendingIntent.getActivity(context, 0, Intent(context, Main::class.java), PendingIntent.FLAG_IMMUTABLE)
        val text = context.getString(R.string.gone_about, by.ifEmpty { "Another device" })

        shown.createNotificationChannel(NotificationChannel("devices", context.getString(R.string.devices),
            NotificationManager.IMPORTANCE_DEFAULT))
        shown.notify("gone", 3, Notification.Builder(context, "devices").setSmallIcon(R.drawable.link)
            .setContentTitle(context.getString(R.string.gone)).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text)).setContentIntent(open).setAutoCancel(true).build())
    }

    // ---- In the background -------------------------------------------------------------------------

    fun background(context: Context) = kept(context).getBoolean("background", true)

    fun setBackground(context: Context, yes: Boolean) {
        kept(context).edit().putBoolean("background", yes).apply()
        keep(context)
    }

    /** Go on while the app is closed, if the user wants that. */
    fun keep(context: Context) {
        val keep = Intent(context, Keep::class.java)

        if (!can || !has(context) || !background(context)) {
            context.stopService(keep)
            return
        }

        try {
            context.startForegroundService(keep)
        } catch (_: IllegalStateException) {
            // Android does not allow it from here now; the next time the app is opened it does.
        }
    }

    // ---- What the phone does ------------------------------------------------------------------------

    private var watching: Pair<ConnectivityManager.NetworkCallback, BroadcastReceiver>? = null
    private var hears: WifiManager.MulticastLock? = null

    /** Computers that look for this phone ask the whole network. Hearing that takes some battery. */
    private fun hear(yes: Boolean) = hears?.run { if (yes != isHeld) { if (yes) acquire() else release() } }

    private fun watch(app: Context) {
        val network = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = Native.hurry()
        }
        val screen = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val isOn = intent.action == Intent.ACTION_SCREEN_ON

                hear(isOn)
                Native.rest(!isOn)
            }
        }
        val isOn = app.getSystemService(PowerManager::class.java).isInteractive

        hears = app.getSystemService(WifiManager::class.java).createMulticastLock("aujar").apply { setReferenceCounted(false) }
        hear(isOn)
        Native.rest(!isOn)
        app.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(network)
        app.registerReceiver(screen, IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) })
        watching = network to screen
    }

    @Synchronized
    private fun unwatch(app: Context) {
        watching?.let { (network, screen) ->
            app.getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(network)
            app.unregisterReceiver(screen)
        }
        watching = null
        hear(false)
    }

    // ---- The key -------------------------------------------------------------------------------------

    private const val STORE = "AndroidKeyStore"
    private const val NAME = "link"
    private const val WAY = "AES/GCM/NoPadding"
    private const val IV = 12

    private fun lockFile(context: Context) = File(context.noBackupFilesDir, "link.lock")

    /** What the library encrypts its book with, or null. Only this phone can read the file it is in. */
    private fun lock(context: Context): ByteArray? = try {
        val sealed = lockFile(context).readBytes()
        val key = KeyStore.getInstance(STORE).run {
            load(null)
            getKey(NAME, null) as SecretKey
        }

        Cipher.getInstance(WAY).run {
            init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV))
            doFinal(sealed, IV, sealed.size - IV)
        }
    } catch (_: IOException) {
        null
    } catch (_: GeneralSecurityException) {
        null
    } catch (_: RuntimeException) {
        // What the store of some phones throws. Also when the key is not there.
        null
    }

    private fun newLock(context: Context): ByteArray {
        val key = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
            init(KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(256)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build())
            generateKey()
        }
        val lock = ByteArray(32).also { SecureRandom().nextBytes(it) }
        val sealed = Cipher.getInstance(WAY).run {
            init(Cipher.ENCRYPT_MODE, key)
            iv + doFinal(lock)
        }

        lockFile(context).writeBytes(sealed)
        return lock
    }
}
