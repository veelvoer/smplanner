package be.smplanner.watch;

import androidx.annotation.NonNull;
import androidx.annotation.Nullable;
import androidx.wear.watchface.complications.data.ComplicationData;
import androidx.wear.watchface.complications.data.ComplicationText;
import androidx.wear.watchface.complications.data.ComplicationType;
import androidx.wear.watchface.complications.data.LongTextComplicationData;
import androidx.wear.watchface.complications.data.PlainComplicationText;
import androidx.wear.watchface.complications.data.ShortTextComplicationData;
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceService;
import androidx.wear.watchface.complications.datasource.ComplicationRequest;

import android.os.RemoteException;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.TimeZone;

/** Which teachers are absent today, for a watch face. The face's update alarm is the lesson service's. */
public class AbsentComplicationService extends ComplicationDataSourceService {
    private static ComplicationText t(String s) {
        return new PlainComplicationText.Builder(s).build();
    }

    static ComplicationData build(android.content.Context ctx, ComplicationType type, int count, String names) {
        String desc = count == 0 ? "No teachers absent today" : count + " teachers absent today: " + names;
        if (type == ComplicationType.LONG_TEXT) {
            LongTextComplicationData.Builder b = new LongTextComplicationData.Builder(t(count == 0 ? "None absent" : count + " absent"), t(desc));
            if (count > 0) b.setTitle(t(names));
            b.setTapAction(LessonComplicationService.openApp(ctx));
            return b.build();
        }
        ShortTextComplicationData.Builder b = new ShortTextComplicationData.Builder(t(String.valueOf(count)), t(desc));
        b.setTitle(t("absent"));
        b.setTapAction(LessonComplicationService.openApp(ctx));
        return b.build();
    }

    @Nullable
    @Override
    public ComplicationData getPreviewData(@NonNull ComplicationType type) {
        return build(this, type, 2, "J. Peeters, E. Jansen");
    }

    @Override
    public void onComplicationRequest(@NonNull ComplicationRequest request, @NonNull ComplicationRequestListener listener) {
        ComplicationData data;
        try {
            long utc = System.currentTimeMillis() / 1000L;
            long local = utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L;
            JSONObject j = new JSONObject(Native.face(LessonComplicationService.readSnapshot(this), local));
            LessonComplicationService.scheduleNext(this, j.optLong("refresh_in", 900));
            JSONObject a = j.optJSONObject("absent");
            int n = a == null ? 0 : a.optInt("count");
            JSONArray names = a == null ? new JSONArray() : a.optJSONArray("names");
            StringBuilder sb = new StringBuilder();
            for (int i = 0; names != null && i < names.length(); i++) {
                if (i > 0) sb.append(", ");
                sb.append(names.optString(i));
            }
            data = build(this, request.getComplicationType(), n, sb.toString());
        } catch (Throwable e) {
            data = build(this, request.getComplicationType(), 0, "");
        }
        try {
            listener.onComplicationData(data);
        } catch (RemoteException ignored) {
        }
    }
}
