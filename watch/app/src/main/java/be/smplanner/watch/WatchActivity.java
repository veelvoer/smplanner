package be.smplanner.watch;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothSocket;
import android.content.ComponentName;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;

import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester;

import be.smplanner.phone.PlannerActivity;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.util.ArrayList;
import java.util.UUID;

/**
 * The watch app is Rust (see PlannerActivity); this adds the Bluetooth link to the phone, the watch's own controls
 * (the touch bezel scrolls, back goes back) and tells the watch face when there is new data.
 */
public class WatchActivity extends PlannerActivity {
    static {
        // NativeActivity opens the library by itself, which does not let Java find native methods in it: load it the usual way too
        try {
            System.loadLibrary("smplanner_watch");
        } catch (Throwable ignored) {
        }
    }

    private static final String SERVICE_UUID = "7d1a52c4-3f58-4e1b-a1c6-5b0f9c2e7a42";
    private static volatile String btError = "";
    private static native void nativeInput(int kind, float value);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] { "android.permission.BLUETOOTH_CONNECT" }, 78);
        }
    }

    public String btError() {
        return btError;
    }

    /** 0 ready, 1 no permission, 2 Bluetooth is off, 3 no paired devices, 4 no Bluetooth */
    public int btState() {
        try {
            if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED) return 1;
            BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter a = bm == null ? null : bm.getAdapter();
            if (a == null) return 4;
            if (!a.isEnabled()) return 2;
            if (a.getBondedDevices().isEmpty()) return 3;
            return 0;
        } catch (SecurityException e) {
            return 1;
        }
    }

    /** Ask the phone for the planner (blocking: call from a thread). True when snapshot.json was refreshed. */
    public synchronized boolean btFetch() {
        if (btState() != 0) return false;
        btError = "";
        try {
            BluetoothAdapter a = ((BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE)).getAdapter();
            ArrayList<BluetoothDevice> list = new ArrayList<>(a.getBondedDevices());
            for (BluetoothDevice d : list) {
                BluetoothSocket s = null;
                try {
                    s = d.createRfcommSocketToServiceRecord(UUID.fromString(SERVICE_UUID));
                    s.connect();
                    DataOutputStream out = new DataOutputStream(s.getOutputStream());
                    out.writeByte(1);
                    out.flush();
                    DataInputStream in = new DataInputStream(s.getInputStream());
                    int n = in.readInt();
                    if (n <= 0 || n > 8 * 1024 * 1024) continue;
                    byte[] data = new byte[n];
                    in.readFully(data);
                    File tmp = new File(getFilesDir(), "snapshot.json.tmp");
                    try (FileOutputStream f = new FileOutputStream(tmp)) {
                        f.write(data);
                    }
                    if (!tmp.renameTo(new File(getFilesDir(), "snapshot.json"))) continue;
                    ComplicationDataSourceUpdateRequester.create(this, new ComponentName(this, LessonComplicationService.class)).requestUpdateAll();
                    ComplicationDataSourceUpdateRequester.create(this, new ComponentName(this, AbsentComplicationService.class)).requestUpdateAll();
                    return true;
                } catch (Exception e) {
                    btError = d.getName() + ": " + e.getMessage();
                } finally {
                    if (s != null) {
                        try {
                            s.close();
                        } catch (Exception ignored) {
                        }
                    }
                }
            }
        } catch (SecurityException e) {
            btError = "no permission";
        }
        return false;
    }

    private float rotaryAcc = 0;

    @Override
    public boolean dispatchGenericMotionEvent(android.view.MotionEvent e) {
        if (e.getAction() == android.view.MotionEvent.ACTION_SCROLL && e.isFromSource(android.view.InputDevice.SOURCE_ROTARY_ENCODER)) {
            // clockwise is positive scroll in the app; a few pixels per click, as the system's lists
            float v = -e.getAxisValue(android.view.MotionEvent.AXIS_SCROLL) * android.view.ViewConfiguration.get(this).getScaledVerticalScrollFactor();
            try {
                nativeInput(0, v);
            } catch (UnsatisfiedLinkError ignored) {
            }
            rotaryAcc += Math.abs(v);
            if (rotaryAcc > 24f) {
                rotaryAcc = 0;
                getWindow().getDecorView().performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK);
            }
            return true;
        }
        return super.dispatchGenericMotionEvent(e);
    }

    @Override
    public boolean dispatchKeyEvent(android.view.KeyEvent e) {
        if (e.getKeyCode() == android.view.KeyEvent.KEYCODE_BACK) {
            if (e.getAction() == android.view.KeyEvent.ACTION_UP && !e.isCanceled()) {
                try {
                    nativeInput(1, 0f);
                } catch (UnsatisfiedLinkError ignored) {
                    finish();
                }
            }
            return true;
        }
        return super.dispatchKeyEvent(e);
    }

    /** Opened again from the launcher while running: show the first screen. */
    @Override
    protected void onNewIntent(android.content.Intent intent) {
        super.onNewIntent(intent);
        try {
            nativeInput(2, 0f);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }
}
