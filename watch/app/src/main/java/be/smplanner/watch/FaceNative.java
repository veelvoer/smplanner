package be.smplanner.watch;

/** The Rust core, for the watch face service: what to show now, from the cached snapshot. */
public final class FaceNative {
    static {
        System.loadLibrary("smplanner_watch");
    }

    private FaceNative() {}

    /** JSON: {"now":{..}|null,"next":{title,time,end,room,teacher,absent,head}|null,"refresh_in":seconds} */
    public static native String face(String snapshotJson, long nowLocalSecs);
}
