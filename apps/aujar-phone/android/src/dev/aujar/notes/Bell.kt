package dev.aujar.notes

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.os.Build
import org.json.JSONArray
import org.json.JSONException

/**
 * Reminders while the page is closed. The page says when which note reminds; here one alarm is set for
 * the next of them, and what is answered on a notification waits for the page.
 */
class Bell : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = when (intent.action) {
        DONE -> answer(context, intent, true)
        LATER -> answer(context, intent, false)
        // Also what passed while the phone was off.
        else -> {
            ring(context)

            if (intent.action == Intent.ACTION_BOOT_COMPLETED || intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
                Linked.keep(context)
            } else {
                Unit
            }
        }
    }

    companion object {
        private const val CHANNEL = "reminders"
        private const val RING = "dev.aujar.notes.RING"
        private const val DONE = "dev.aujar.notes.DONE"
        private const val LATER = "dev.aujar.notes.LATER"
        private const val FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

        private val now get() = System.currentTimeMillis() / 1000

        private val JSONArray.rows get() = (0 until length()).mapNotNull { optJSONArray(it) }

        private fun kept(context: Context): SharedPreferences = context.getSharedPreferences("bell", Context.MODE_PRIVATE)

        private fun list(context: Context, name: String) = try {
            JSONArray(kept(context).getString(name, null) ?: "[]")
        } catch (_: JSONException) {
            JSONArray()
        }

        private fun row(vararg values: Any) = JSONArray(values.toList())

        /** `[[id, title, seconds], ...]` from the page. */
        @Synchronized
        fun set(context: Context, rows: String) {
            val all = try {
                JSONArray(rows)
            } catch (_: JSONException) {
                return
            }

            // Put off on a notification, which the page does not know yet.
            for (one in list(context, "answers").rows) {
                if (one.optLong(2) > now) {
                    all.put(row(one.optString(0), one.optString(3), one.optLong(2)))
                }
            }

            kept(context).edit().putString("rows", all.toString()).apply()
            plan(context)
        }

        /** What was answered since the page last asked. */
        @Synchronized
        fun answers(context: Context): String {
            val answers = list(context, "answers").toString()

            kept(context).edit().remove("answers").apply()
            return answers
        }

        /** The notes are gone from this phone. */
        @Synchronized
        fun forget(context: Context) {
            kept(context).edit().clear().commit()
            context.getSystemService(NotificationManager::class.java).cancelAll()
            plan(context)
        }

        fun clear(context: Context, id: String) = context.getSystemService(NotificationManager::class.java).cancel(id, 1)

        /** Each note has its own, or Android would take one for the other. */
        private fun pending(context: Context, action: String, id: String, title: String? = null): PendingIntent {
            val intent = Intent(context, Bell::class.java).setAction(action).setData(Uri.fromParts("note", id, null))
                .putExtra("title", title)

            return PendingIntent.getBroadcast(context, 0, intent, FLAGS)
        }

        private fun plan(context: Context) {
            val rung = kept(context).getLong("rung", 0)
            val next = list(context, "rows").rows.map { it.optLong(2) }.filter { it > rung }.minOrNull()
            val alarms = context.getSystemService(AlarmManager::class.java)
            val ring = pending(context, RING, "next")

            if (next == null) {
                alarms.cancel(ring)
            } else if (Build.VERSION.SDK_INT >= 31 && !alarms.canScheduleExactAlarms()) {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, ring)
            } else {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, ring)
            }
        }

        @Synchronized
        private fun ring(context: Context) {
            val rung = kept(context).getLong("rung", 0)
            val until = now

            for (row in list(context, "rows").rows) {
                if (row.optLong(2) in rung + 1..until) {
                    show(context, row.optString(0), row.optString(1))
                }
            }

            kept(context).edit().putLong("rung", until).apply()
            plan(context)
        }

        private fun show(context: Context, id: String, title: String) {
            val shown = context.getSystemService(NotificationManager::class.java)
            val open = Intent(context, Main::class.java).setAction(Main.OPEN).setData(Uri.fromParts("note", id, null))
            val action = { text: String, what: String ->
                Notification.Action.Builder(null, text, pending(context, what, id, title)).build()
            }

            shown.createNotificationChannel(NotificationChannel(CHANNEL, context.getString(R.string.reminders),
                NotificationManager.IMPORTANCE_HIGH))
            shown.notify(id, 1, Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.bell)
                .setContentTitle(title)
                .setContentText(context.getString(R.string.app))
                .setAutoCancel(true)
                .setCategory(Notification.CATEGORY_REMINDER)
                // The title is not on a locked screen, unless the user lets all be seen there.
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setContentIntent(PendingIntent.getActivity(context, 0, open, FLAGS))
                .addAction(action("Done", DONE))
                .addAction(action("In 1 hour", LATER))
                .build())
        }

        @Synchronized
        private fun answer(context: Context, intent: Intent, done: Boolean) {
            val id = intent.data?.schemeSpecificPart ?: return
            val answers = list(context, "answers")

            if (done) {
                answers.put(row(id, "done"))
            } else {
                val until = now + 3600
                val title = intent.getStringExtra("title") ?: ""

                answers.put(row(id, "snooze", until, title))
                kept(context).edit().putString("rows", list(context, "rows").put(row(id, title, until)).toString()).apply()
            }

            kept(context).edit().putString("answers", answers.toString()).apply()
            clear(context, id)
            plan(context)
        }
    }
}
