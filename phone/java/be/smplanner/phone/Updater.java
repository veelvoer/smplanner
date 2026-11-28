package be.smplanner.phone;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Downloads an APK and hands it to Android's installer. Shared by the phone app and the watch app. */
public final class Updater {
    // 0 idle, 1 downloading, 2 waiting for the user, 3 failed, 4 installed; progress 0..100
    public static volatile int state = 0;
    public static volatile int progress = 0;
    public static volatile String error = "";

    private Updater() {}

    static void failed(String why) {
        error = why;
        state = 3;
    }

    static void installed() {
        state = 4;
    }

    public static void install(final Context ctx, final String url) {
        if (state == 1) return;
        if (Build.VERSION.SDK_INT >= 26 && !ctx.getPackageManager().canRequestPackageInstalls()) {
            // the user allows this app to install updates once, then presses Update again
            try {
                ctx.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.getPackageName())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (Exception ignored) {
            }
            error = "Allow Smart Planner to install updates, then press Update again.";
            state = 3;
            return;
        }
        state = 1;
        progress = 0;
        error = "";
        new Thread(() -> {
            try {
                File apk = new File(ctx.getCacheDir(), "update.apk");
                HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                c.setInstanceFollowRedirects(true);
                c.setConnectTimeout(10000);
                c.setReadTimeout(20000);
                c.setRequestProperty("User-Agent", "SmartPlanner");
                long total = c.getContentLengthLong();
                try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(apk)) {
                    byte[] b = new byte[65536];
                    long got = 0;
                    int n;
                    while ((n = in.read(b)) > 0) {
                        out.write(b, 0, n);
                        got += n;
                        if (total > 0) progress = (int) (got * 100 / total);
                    }
                }
                commit(ctx, apk, ctx.getPackageName());
                state = 2; // handed to Android; the installer answers through InstallReceiver
            } catch (Exception e) {
                error = String.valueOf(e.getMessage());
                state = 3;
            }
        }).start();
    }

    /**
     * Hand an APK file to Android's installer (it asks the user once). `pkg` is the package the file installs: this app
     * itself for an update, or another package, such as the bundled watch face.
     */
    public static void installFile(final Context ctx, final File apk, final String pkg) {
        if (state == 1) return;
        if (Build.VERSION.SDK_INT >= 26 && !ctx.getPackageManager().canRequestPackageInstalls()) {
            try {
                ctx.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.getPackageName())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (Exception ignored) {
            }
            error = "Allow Smart Planner to install, then try again.";
            state = 3;
            return;
        }
        error = "";
        new Thread(() -> {
            try {
                commit(ctx, apk, pkg);
                state = 2;
            } catch (Exception e) {
                error = String.valueOf(e.getMessage());
                state = 3;
            }
        }).start();
    }

    private static void commit(Context ctx, File apk, String pkg) throws Exception {
        PackageInstaller pi = ctx.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(pkg);
        if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = pi.createSession(p);
        try (PackageInstaller.Session s = pi.openSession(id)) {
            try (OutputStream out = s.openWrite("base.apk", 0, apk.length()); InputStream in = new FileInputStream(apk)) {
                byte[] b = new byte[65536];
                int n;
                while ((n = in.read(b)) > 0) out.write(b, 0, n);
                s.fsync(out);
            }
            Intent back = new Intent(ctx, InstallReceiver.class).setPackage(ctx.getPackageName());
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            s.commit(PendingIntent.getBroadcast(ctx, 7, back, flags).getIntentSender());
        }
    }
}
