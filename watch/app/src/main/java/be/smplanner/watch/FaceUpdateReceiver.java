package be.smplanner.watch;

import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;

import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester;

/** The lesson changed: ask the watch face for new data (the service then sets the next alarm). */
public class FaceUpdateReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        ComplicationDataSourceUpdateRequester.create(c, new ComponentName(c, LessonComplicationService.class)).requestUpdateAll();
        ComplicationDataSourceUpdateRequester.create(c, new ComponentName(c, AbsentComplicationService.class)).requestUpdateAll();
    }
}
