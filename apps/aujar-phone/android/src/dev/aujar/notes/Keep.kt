package dev.aujar.notes

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import kotlin.concurrent.thread

/**
 * Keeps the app going while its window is closed, so that the notes stay the same as on the computers. Android wants a
 * notification for that; it makes no sound, and the user can hide it.
 */
class Keep : Service() {
    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(ID, notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
            } else {
                startForeground(ID, notice())
            }
        } catch (_: IllegalStateException) {
            // Android started it again by itself, at a time when it does not allow this.
            stopSelf()
            return START_NOT_STICKY
        }

        thread {
            if (!Linked.start(this)) {
                stopSelf()
            }
        }
        return START_STICKY
    }

    private fun notice(): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, Main::class.java), PendingIntent.FLAG_IMMUTABLE)

        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel("keep", getString(R.string.keep), NotificationManager.IMPORTANCE_MIN))
        return Notification.Builder(this, "keep").setSmallIcon(R.drawable.link).setContentTitle(getString(R.string.keep_title))
            .setContentText(getString(R.string.keep_about)).setContentIntent(open).setOngoing(true)
            .setCategory(Notification.CATEGORY_SERVICE).build()
    }

    private companion object {
        const val ID = 2
    }
}
