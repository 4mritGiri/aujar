package dev.aujar.notes;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import org.json.JSONArray;
import org.json.JSONException;

/**
 * Reminders while the page is closed. The page says when which note reminds; here one alarm is set for
 * the next of them, and what is answered on a notification waits for the page.
 */
public final class Bell extends BroadcastReceiver {
    private static final String CHANNEL = "reminders";
    private static final String RING = "dev.aujar.notes.RING";
    private static final String DONE = "dev.aujar.notes.DONE";
    private static final String LATER = "dev.aujar.notes.LATER";

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences("bell", Context.MODE_PRIVATE);
    }

    private static JSONArray list(Context context, String name) {
        try {
            return new JSONArray(kept(context).getString(name, "[]"));
        } catch (JSONException fault) {
            return new JSONArray();
        }
    }

    private static long now() {
        return System.currentTimeMillis() / 1000;
    }

    /** `[[id, title, seconds], ...]` from the page. */
    static synchronized void set(Context context, String rows) {
        JSONArray all;

        try {
            all = new JSONArray(rows);

            // Put off on a notification, which the page does not know yet.
            JSONArray answers = list(context, "answers");

            for (int at = 0; at < answers.length(); at++) {
                JSONArray one = answers.getJSONArray(at);

                if (one.length() > 2 && one.getLong(2) > now()) {
                    all.put(new JSONArray().put(one.get(0)).put(one.optString(3)).put(one.getLong(2)));
                }
            }
        } catch (JSONException fault) {
            return;
        }

        kept(context).edit().putString("rows", all.toString()).apply();
        plan(context);
    }

    /** What was answered since the page last asked. */
    static synchronized String answers(Context context) {
        String answers = list(context, "answers").toString();

        kept(context).edit().remove("answers").apply();
        return answers;
    }

    static void clear(Context context, String id) {
        context.getSystemService(NotificationManager.class).cancel(id, 1);
    }

    private static Intent to(Context context, String action, String id) {
        // Each its own, or Android would take one for the other.
        return new Intent(context, Bell.class).setAction(action).setData(Uri.fromParts("note", id, null));
    }

    private static void plan(Context context) {
        JSONArray rows = list(context, "rows");
        long next = Long.MAX_VALUE;
        long rung = kept(context).getLong("rung", 0);

        for (int at = 0; at < rows.length(); at++) {
            long when = rows.optJSONArray(at).optLong(2);

            if (when > rung) {
                next = Math.min(next, when);
            }
        }

        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        PendingIntent ring = PendingIntent.getBroadcast(context, 0, to(context, RING, "next"),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);

        if (next == Long.MAX_VALUE) {
            alarms.cancel(ring);
        } else if (Build.VERSION.SDK_INT >= 31 && !alarms.canScheduleExactAlarms()) {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, ring);
        } else {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, ring);
        }
    }

    private static synchronized void ring(Context context) {
        JSONArray rows = list(context, "rows");
        long rung = kept(context).getLong("rung", 0);
        long now = now();

        for (int at = 0; at < rows.length(); at++) {
            JSONArray row = rows.optJSONArray(at);

            if (row.optLong(2) > rung && row.optLong(2) <= now) {
                show(context, row.optString(0), row.optString(1));
            }
        }

        kept(context).edit().putLong("rung", now).apply();
        plan(context);
    }

    private static Notification.Action action(Context context, String text, String action, String id, String title) {
        PendingIntent act = PendingIntent.getBroadcast(context, 0, to(context, action, id).putExtra("title", title),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);

        return new Notification.Action.Builder(null, text, act).build();
    }

    private static void show(Context context, String id, String title) {
        NotificationManager shown = context.getSystemService(NotificationManager.class);

        shown.createNotificationChannel(new NotificationChannel(CHANNEL, context.getString(R.string.reminders),
                NotificationManager.IMPORTANCE_HIGH));

        Intent open = new Intent(context, Main.class).setAction("dev.aujar.notes.OPEN")
                .setData(Uri.fromParts("note", id, null));
        Notification.Builder note = new Notification.Builder(context, CHANNEL).setSmallIcon(R.drawable.bell)
                .setContentTitle(title).setContentText(context.getString(R.string.app)).setAutoCancel(true)
                .setCategory(Notification.CATEGORY_REMINDER)
                // The title is not on a locked screen, unless the user lets all be seen there.
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setContentIntent(PendingIntent.getActivity(context, 0, open,
                        PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE))
                .addAction(action(context, "Done", DONE, id, title))
                .addAction(action(context, "In 1 hour", LATER, id, title));

        shown.notify(id, 1, note.build());
    }

    private static synchronized void answer(Context context, Intent intent, boolean done) {
        String id = intent.getData() == null ? null : intent.getData().getSchemeSpecificPart();

        if (id == null) {
            return;
        }

        JSONArray answers = list(context, "answers");

        if (done) {
            answers.put(new JSONArray().put(id).put("done"));
        } else {
            long until = now() + 3600;
            String title = intent.getStringExtra("title");
            JSONArray rows = list(context, "rows");

            answers.put(new JSONArray().put(id).put("snooze").put(until).put(title));
            rows.put(new JSONArray().put(id).put(title).put(until));
            kept(context).edit().putString("rows", rows.toString()).apply();
        }

        kept(context).edit().putString("answers", answers.toString()).apply();
        clear(context, id);
        plan(context);
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        String action = String.valueOf(intent.getAction());

        switch (action) {
            case DONE:
                answer(context, intent, true);
                break;
            case LATER:
                answer(context, intent, false);
                break;
            default:
                // Also what passed while the phone was off.
                ring(context);
        }
    }
}
