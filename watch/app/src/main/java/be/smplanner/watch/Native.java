package be.smplanner.watch;

/** The Rust core (smplanner-watch): screens for the app, data for the watch face, update check. */
public final class Native {
    static {
        System.loadLibrary("smplanner_watch");
    }

    private Native() {}

    /** One screen as JSON: {title, hero?, items:[{kind,title,sub,chip,tone,icon,go}], ...} */
    public static native String screen(String snapshotJson, long nowLocalSecs, String page, long day, long id);

    /** JSON for the complications: {"now","next","absent":{count,names},"refresh_in"} */
    public static native String face(String snapshotJson, long nowLocalSecs);

    /** "version|url" when the releases feed has a newer release than `current`, else "". */
    public static native String newer(String feed, String repoUrl, String tagPrefix, String filePrefix, String current);
}
