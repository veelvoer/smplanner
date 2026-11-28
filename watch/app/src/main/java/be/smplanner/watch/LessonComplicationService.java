package be.smplanner.watch;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.os.RemoteException;

import androidx.annotation.NonNull;
import androidx.annotation.Nullable;
import androidx.wear.watchface.complications.data.ComplicationData;
import androidx.wear.watchface.complications.data.ComplicationText;
import androidx.wear.watchface.complications.data.ComplicationType;
import androidx.wear.watchface.complications.data.LongTextComplicationData;
import androidx.wear.watchface.complications.data.PlainComplicationText;
import androidx.wear.watchface.complications.data.ShortTextComplicationData;
import androidx.wear.watchface.complications.datasource.ComplicationRequest;
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceService;

import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.util.TimeZone;

/** "when and what is my next lesson", for a watch face. The logic (which lesson, when) is the Rust core's. */
public class LessonComplicationService extends ComplicationDataSourceService {
    private static ComplicationText t(String s) {
        return new PlainComplicationText.Builder(s).build();
    }

    static String readSnapshot(android.content.Context c) {
        try {
            File f = new File(c.getFilesDir(), "snapshot.json");
            if (!f.exists()) return "{}";
            byte[] b = new byte[(int) f.length()];
            try (FileInputStream in = new FileInputStream(f)) {
                int n = 0;
                while (n < b.length) {
                    int r = in.read(b, n, b.length - n);
                    if (r < 0) break;
                    n += r;
                }
            }
            return new String(b, "UTF-8");
        } catch (Exception e) {
            return "{}";
        }
    }

    static ComplicationData build(Context ctx, ComplicationType type, String time, String title, String sub, String desc) {
        if (type == ComplicationType.LONG_TEXT) {
            LongTextComplicationData.Builder b = new LongTextComplicationData.Builder(t(title), t(desc));
            if (!time.isEmpty()) b.setTitle(t(sub.isEmpty() ? time : time + " · " + sub));
            b.setTapAction(openApp(ctx));
            return b.build();
        }
        // SHORT_TEXT: the time is the text, the first letters of the lesson the title
        ShortTextComplicationData.Builder b = new ShortTextComplicationData.Builder(t(time.isEmpty() ? "--" : time), t(desc));
        b.setTitle(t(title));
        b.setTapAction(openApp(ctx));
        return b.build();
    }

    /**
     * One exact alarm for the moment the lesson changes (a lesson ends or the next one starts): the face switches on
     * the minute, not "some time later". Nothing runs in between, so it costs no battery.
     */
    static void scheduleNext(Context c, long inSeconds) {
        AlarmManager am = (AlarmManager) c.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        PendingIntent pi = PendingIntent.getBroadcast(c, 1, new Intent(c, FaceUpdateReceiver.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        long at = System.currentTimeMillis() + Math.max(5, inSeconds) * 1000L + 500L;
        try {
            if (android.os.Build.VERSION.SDK_INT >= 31 && !am.canScheduleExactAlarms()) am.set(AlarmManager.RTC_WAKEUP, at, pi);
            else am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
        } catch (SecurityException e) {
            am.set(AlarmManager.RTC_WAKEUP, at, pi);
        }
    }

    /** Tapping a complication opens the app. */
    static PendingIntent openApp(Context c) {
        Intent i = new Intent(c, WatchActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(c, 2, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    @Nullable
    @Override
    public ComplicationData getPreviewData(@NonNull ComplicationType type) {
        return build(this, type, "08:50", "Maths", "B204", "Next lesson: Maths at 08:50");
    }

    @Override
    public void onComplicationRequest(@NonNull ComplicationRequest request, @NonNull ComplicationRequestListener listener) {
        ComplicationData data;
        try {
            long utc = System.currentTimeMillis() / 1000L;
            long local = utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L;
            JSONObject j = new JSONObject(Native.face(readSnapshot(this), local));
            scheduleNext(this, j.optLong("refresh_in", 900));
            JSONObject cur = j.optJSONObject("now");
            JSONObject nxt = j.optJSONObject("next");
            // a lesson that is running is shown until it ends, then the next one: the face follows the day
            JSONObject n = cur != null ? cur : nxt;
            if (n == null) {
                data = build(this, request.getComplicationType(), "", "No lessons", "", "No more lessons");
            } else {
                String title = n.optString("title");
                String sub = n.optString("room");
                if (n.optBoolean("absent")) sub = sub.isEmpty() ? "absent" : sub + " · absent";
                String time = cur != null ? "→ " + n.optString("end") : n.optString("time");
                String desc = cur != null ? "Now: " + title + " until " + n.optString("end") : "Next lesson: " + title + " at " + n.optString("time");
                data = build(this, request.getComplicationType(), time, title, sub, desc);
            }
        } catch (Throwable e) {
            data = build(this, request.getComplicationType(), "", "Planner", "", "Smart Planner");
        }
        try {
            listener.onComplicationData(data);
        } catch (RemoteException ignored) {
        }
    }
}
