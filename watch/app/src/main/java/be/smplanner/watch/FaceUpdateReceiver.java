package be.smplanner.watch;

import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;

import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester;

import org.json.JSONObject;

import java.util.TimeZone;

/**
 * The lesson changed (an exact alarm): ask the watch face for new data, and set the next alarm right here, so the chain
 * never depends on the face being asked again (it may be in ambient mode or hidden).
 */
public class FaceUpdateReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        try {
            long utc = System.currentTimeMillis() / 1000L;
            long local = utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L;
            JSONObject j = new JSONObject(Native.face(LessonComplicationService.readSnapshot(c), local));
            LessonComplicationService.scheduleNext(c, j.optLong("refresh_in", 900));
        } catch (Throwable ignored) {
        }
        ComplicationDataSourceUpdateRequester.create(c, new ComponentName(c, LessonComplicationService.class)).requestUpdateAll();
        ComplicationDataSourceUpdateRequester.create(c, new ComponentName(c, AbsentComplicationService.class)).requestUpdateAll();
    }
}
