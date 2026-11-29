package be.smplanner.phone;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothServerSocket;
import android.bluetooth.BluetoothSocket;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.util.UUID;

/**
 * Hands the planner to the watch over Bluetooth. The watch connects, the phone answers with the newest snapshot
 * (snapshot.json in the app's files, written by the Rust side after every import) as a length-prefixed UTF-8 string.
 * The phone does the fetching; the watch never needs Wi-Fi for its data, so its battery lasts.
 */
public class BridgeService extends Service {
    static final String SERVICE_UUID = "7d1a52c4-3f58-4e1b-a1c6-5b0f9c2e7a42";
    static {
        try {
            System.loadLibrary("smplanner_phone");
        } catch (Throwable ignored) {
        }
    }

    private static native boolean nativeSync(String dir);

    /** The snapshot is older than this when the watch asks: fetch it again first (nothing runs while nobody asks). */
    private static final long MAX_AGE_MS = 15 * 60 * 1000L;
    private static volatile Thread acceptor = null;
    private static volatile BluetoothServerSocket server = null;

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        try {
            startAsForeground();
        } catch (Exception e) {
            android.util.Log.w("smplanner", "bridge service: " + e);
            stopSelf();
            return START_NOT_STICKY;
        }
        synchronized (BridgeService.class) {
            if (acceptor == null || !acceptor.isAlive()) {
                acceptor = new Thread(this::acceptLoop, "planner-bridge-accept");
                acceptor.start();
            }
        }
        return START_STICKY;
    }

    private void startAsForeground() {
        NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        String channel = "bridge";
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(new NotificationChannel(channel, "Watch connection", NotificationManager.IMPORTANCE_MIN));
        }
        PendingIntent pi = PendingIntent.getActivity(this, 0, new Intent(this, PlannerActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b = Build.VERSION.SDK_INT >= 26 ? new Notification.Builder(this, channel) : new Notification.Builder(this);
        b.setContentTitle("Smart Planner").setContentText("Your watch gets its planner from this phone")
                .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth).setContentIntent(pi).setOngoing(true);
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(41, b.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
        } else {
            startForeground(41, b.build());
        }
    }

    private byte[] snapshot() {
        try {
            File f = new File(getFilesDir(), "snapshot.json");
            if (!f.exists() || System.currentTimeMillis() - f.lastModified() > MAX_AGE_MS) {
                try {
                    nativeSync(getFilesDir().getPath());
                } catch (Throwable ignored) {
                }
            }
            if (!f.exists()) return "{}".getBytes("UTF-8");
            byte[] b = new byte[(int) f.length()];
            try (FileInputStream in = new FileInputStream(f)) {
                new DataInputStream(in).readFully(b);
            }
            return b;
        } catch (Exception e) {
            return new byte[0];
        }
    }

    private void acceptLoop() {
        while (true) {
            try {
                BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
                BluetoothAdapter a = bm == null ? null : bm.getAdapter();
                if (a == null || !a.isEnabled()) {
                    Thread.sleep(5000);
                    continue;
                }
                server = a.listenUsingRfcommWithServiceRecord("Smart Planner", UUID.fromString(SERVICE_UUID));
                while (true) {
                    final BluetoothSocket s = server.accept();
                    new Thread(() -> {
                        try {
                            DataInputStream in = new DataInputStream(s.getInputStream());
                            int what = in.readByte(); // the watch's request: 1 the planner, 2 the watch app file, 3 its version
                            DataOutputStream out = new DataOutputStream(s.getOutputStream());
                            if (what == 2) {
                                File apk = new File(getFilesDir(), "watch.apk");
                                if (!apk.exists()) {
                                    out.writeInt(0);
                                } else {
                                    out.writeInt((int) apk.length());
                                    try (FileInputStream fin = new FileInputStream(apk)) {
                                        byte[] buf = new byte[32768];
                                        int n;
                                        while ((n = fin.read(buf)) > 0) out.write(buf, 0, n);
                                    }
                                }
                            } else if (what == 3) {
                                byte[] v = WatchApk.version(getFilesDir()).getBytes("UTF-8");
                                out.writeInt(v.length);
                                out.write(v);
                            } else {
                                byte[] data = snapshot();
                                out.writeInt(data.length);
                                out.write(data);
                            }
                            out.flush();
                            Thread.sleep(500); // let the bytes leave before closing
                        } catch (Throwable ignored) {
                        } finally {
                            try {
                                s.close();
                            } catch (Exception ignored) {
                            }
                        }
                    }, "planner-bridge-watch").start();
                }
            } catch (SecurityException e) {
                try {
                    Thread.sleep(5000);
                } catch (InterruptedException ie) {
                    return;
                }
            } catch (InterruptedException e) {
                return;
            } catch (Exception e) {
                try {
                    if (server != null) server.close();
                } catch (Exception ignored) {
                }
                try {
                    Thread.sleep(3000);
                } catch (InterruptedException ie) {
                    return;
                }
            }
        }
    }

    @Override
    public void onDestroy() {
        // closing a Bluetooth server socket can block while another thread waits in accept(): never on the main thread
        final BluetoothServerSocket s = server;
        server = null;
        final Thread t = acceptor;
        acceptor = null;
        new Thread(() -> {
            try {
                if (s != null) s.close();
            } catch (Exception ignored) {
            }
            if (t != null) t.interrupt();
        }, "planner-bridge-close").start();
        super.onDestroy();
    }
}
