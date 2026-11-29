package be.smplanner.phone;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * The newest watch app, kept on the phone so the watch can fetch it over Bluetooth (BridgeService serves it). The file is
 * watch.apk and its version watch.version, both in the app's files.
 */
public final class WatchApk {
    // 0 idle, 1 downloading, 2 ready, 3 failed
    public static volatile int state = 0;
    public static volatile int progress = 0;
    public static volatile String error = "";

    private WatchApk() {}

    public static String version(File dir) {
        try {
            File v = new File(dir, "watch.version");
            File a = new File(dir, "watch.apk");
            if (!v.exists() || !a.exists()) return "";
            byte[] b = new byte[(int) v.length()];
            try (java.io.FileInputStream in = new java.io.FileInputStream(v)) {
                new java.io.DataInputStream(in).readFully(b);
            }
            return new String(b, "UTF-8").trim();
        } catch (Exception e) {
            return "";
        }
    }

    /** Download `url` as the watch app of `version`, unless that version is already here. */
    public static void fetch(final File dir, final String version, final String url) {
        if (state == 1) return;
        if (version.equals(version(dir))) {
            state = 2;
            return;
        }
        state = 1;
        progress = 0;
        error = "";
        new Thread(() -> {
            File tmp = new File(dir, "watch.apk.tmp");
            try {
                HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                c.setInstanceFollowRedirects(true);
                c.setConnectTimeout(15000);
                c.setReadTimeout(30000);
                c.setRequestProperty("User-Agent", "SmartPlanner");
                if (c.getResponseCode() / 100 != 2) throw new Exception("HTTP " + c.getResponseCode());
                long total = c.getContentLengthLong();
                try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(tmp)) {
                    byte[] b = new byte[65536];
                    long got = 0;
                    int n;
                    while ((n = in.read(b)) > 0) {
                        out.write(b, 0, n);
                        got += n;
                        if (total > 0) progress = (int) (got * 100 / total);
                    }
                }
                File apk = new File(dir, "watch.apk");
                if (!tmp.renameTo(apk)) throw new Exception("could not save");
                try (OutputStream v = new FileOutputStream(new File(dir, "watch.version"))) {
                    v.write(version.getBytes("UTF-8"));
                }
                state = 2;
            } catch (Exception e) {
                tmp.delete();
                error = String.valueOf(e.getMessage());
                state = 3;
            }
        }, "planner-watch-apk").start();
    }
}
