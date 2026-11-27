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

    static ComplicationData build(ComplicationType type, String time, String title, String sub, String desc) {
        if (type == ComplicationType.LONG_TEXT) {
            LongTextComplicationData.Builder b = new LongTextComplicationData.Builder(t(title), t(desc));
            if (!time.isEmpty()) b.setTitle(t(sub.isEmpty() ? time : time + " · " + sub));
            return b.build();
        }
        // SHORT_TEXT: the time is the text, the first letters of the lesson the title
        ShortTextComplicationData.Builder b = new ShortTextComplicationData.Builder(t(time.isEmpty() ? "--" : time), t(desc));
        b.setTitle(t(title));
        return b.build();
    }

    /** One inexact alarm for the next lesson change: no polling, no exact-alarm permission. */
    static void scheduleNext(Context c, long inSeconds) {
        AlarmManager am = (AlarmManager) c.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        PendingIntent pi = PendingIntent.getBroadcast(c, 1, new Intent(c, FaceUpdateReceiver.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        am.set(AlarmManager.RTC, System.currentTimeMillis() + Math.max(30, inSeconds) * 1000L, pi);
    }

    @Nullable
    @Override
    public ComplicationData getPreviewData(@NonNull ComplicationType type) {
        return build(type, "08:50", "Maths", "B204", "Next lesson: Maths at 08:50");
    }

    @Override
    public void onComplicationRequest(@NonNull ComplicationRequest request, @NonNull ComplicationRequestListener listener) {
        ComplicationData data;
        try {
            long utc = System.currentTimeMillis() / 1000L;
            long local = utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L;
            JSONObject j = new JSONObject(FaceNative.face(readSnapshot(this), local));
            scheduleNext(this, j.optLong("refresh_in", 900));
            JSONObject n = j.optJSONObject("next");
            JSONObject c = j.optJSONObject("now");
            if (c != null && n == null) n = c;
            if (n == null) {
                data = build(request.getComplicationType(), "", "No lessons", "", "No more lessons");
            } else {
                String title = n.optString("title");
                String sub = n.optString("room");
                if (n.optBoolean("absent")) sub = sub.isEmpty() ? "absent" : sub + " · absent";
                String time = n.optString("time");
                data = build(request.getComplicationType(), time, title, sub, "Next lesson: " + title + " at " + time);
            }
        } catch (Throwable e) {
            data = build(request.getComplicationType(), "", "Planner", "", "Smart Planner");
        }
        try {
            listener.onComplicationData(data);
        } catch (RemoteException ignored) {
        }
    }
}
