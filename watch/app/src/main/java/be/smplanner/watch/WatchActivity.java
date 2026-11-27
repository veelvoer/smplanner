package be.smplanner.watch;

import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothSocket;
import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester;

import be.smplanner.phone.PlannerActivity;
import be.smplanner.phone.Updater;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.TimeZone;
import java.util.UUID;

/**
 * The watch app: clean native screens (home with the next lesson, today, tomorrow, week, absent teachers, lesson detail,
 * settings). Every screen's content comes from the Rust core as JSON (Native.screen); this class only draws it.
 * Native views keep scrolling smooth, the rotary bezel is read here, and nothing runs while the screen is off.
 */
public class WatchActivity extends Activity {
    static {
        try {
            System.loadLibrary("smplanner_watch");
        } catch (Throwable ignored) {
        }
    }

    private static final String SERVICE_UUID = "7d1a52c4-3f58-4e1b-a1c6-5b0f9c2e7a42";
    private static final String REPO = "https://github.com/veelvoer/smplanner";
    private static final int[] ACCENTS = { 0xFFD0BCFF, 0xFF9ECAFF, 0xFF80D8C3, 0xFFB6E27D, 0xFFFFB86B, 0xFFFFA8C5 };
    private static final String[] ACCENT_NAMES = { "Lilac", "Sky", "Mint", "Lime", "Amber", "Rose" };

    private static final class Req {
        final String page;
        final long day, id;
        int scrollY;

        Req(String page, long day, long id) {
            this.page = page;
            this.day = day;
            this.id = id;
        }
    }

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final ArrayDeque<Req> stack = new ArrayDeque<>();
    private SharedPreferences prefs;
    private RotaryScrollView scroller;
    private LinearLayout list;
    private String snapshot = "{}";
    private long snapshotAt = 0;
    private volatile boolean fetching = false;
    private long lastAttempt = 0;
    private volatile String syncStatus = "";
    private volatile String bluetoothError = "";
    private String updateNote = "";
    private String updateUrl = "";
    private boolean resumed = false;
    private int accent, container, onContainer;
    private float density;

    // ------------------------------------------------------------------ life

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        density = getResources().getDisplayMetrics().density;
        prefs = getSharedPreferences("watch", MODE_PRIVATE);
        applyAccent(prefs.getInt("accent", 0));
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        scroller = new RotaryScrollView(this);
        scroller.setVerticalScrollBarEnabled(false);
        scroller.setOverScrollMode(View.OVER_SCROLL_NEVER);
        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        // a round screen: keep the content clear of the curved top and bottom
        list.setPadding(dp(24), dp(54), dp(24), dp(86));
        scroller.addView(list, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(scroller, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(root);
        stack.push(new Req("home", 0, 0));
        if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] { "android.permission.BLUETOOTH_CONNECT" }, 78);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        scroller.requestFocus();
        loadSnapshot();
        render(false);
        // Bluetooth only when the copy is old: a fresh one costs nothing
        long now = System.currentTimeMillis();
        if (now - snapshotAt > 10 * 60 * 1000L && now - lastAttempt > 2 * 60 * 1000L) fetch();
        handler.postDelayed(tick, 60_000L);
    }

    @Override
    protected void onPause() {
        resumed = false;
        handler.removeCallbacks(tick);
        super.onPause();
    }

    @Override
    protected void onNewIntent(android.content.Intent intent) {
        super.onNewIntent(intent);
        // opened again from the launcher: start at the first screen
        stack.clear();
        stack.push(new Req("home", 0, 0));
        render(true);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] perms, int[] results) {
        super.onRequestPermissionsResult(code, perms, results);
        if (code == 78) fetch();
    }

    /** Once a minute while the screen is on: the countdown and the current lesson move on. */
    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            if (!resumed) return;
            render(false);
            handler.postDelayed(this, 60_000L);
        }
    };

    private void goBack() {
        if (stack.size() > 1) {
            stack.pop();
            render(true);
        } else {
            finish();
        }
    }

    @Override
    public void onBackPressed() {
        goBack();
    }

    /** The watch's back button (and Android's back gesture, if the system sends it as a key). */
    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (e.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            if (e.getAction() == KeyEvent.ACTION_UP && !e.isCanceled()) goBack();
            return true;
        }
        return super.dispatchKeyEvent(e);
    }

    private float swipeX, swipeY;
    private boolean swipeFromEdge;

    /** Swipe right from the left part of the screen = back (the system's swipe-to-dismiss is off, it would close the app). */
    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                swipeX = e.getX();
                swipeY = e.getY();
                swipeFromEdge = e.getX() < getResources().getDisplayMetrics().widthPixels * 0.35f;
                break;
            case MotionEvent.ACTION_UP:
                if (swipeFromEdge && e.getX() - swipeX > dp(70) && Math.abs(e.getY() - swipeY) < dp(60)) {
                    swipeFromEdge = false;
                    goBack();
                    return true;
                }
                break;
            default:
                break;
        }
        return super.dispatchTouchEvent(e);
    }

    // ------------------------------------------------------------------ the bezel

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent e) {
        if (e.getAction() == MotionEvent.ACTION_SCROLL && e.getAxisValue(MotionEvent.AXIS_SCROLL) != 0f) {
            // clockwise (negative axis) moves the content up, a few pixels per click as in the system's lists
            float dy = -e.getAxisValue(MotionEvent.AXIS_SCROLL) * ViewConfiguration.get(this).getScaledVerticalScrollFactor();
            scroller.ticks = prefs.getBoolean("ticks", true);
            scroller.rotate(dy);
            return true;
        }
        return super.dispatchGenericMotionEvent(e);
    }

    /**
     * A scroll view the bezel can drive. It must hold the focus: Wear OS delivers the rotary input only to the focused
     * view. Rows near the top and bottom of the round screen shrink and fade, so nothing is cut off by the circle.
     */
    private static final class RotaryScrollView extends ScrollView {
        private float acc = 0;
        boolean ticks = true;

        RotaryScrollView(Context c) {
            super(c);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setDefaultFocusHighlightEnabled(false);
        }

        void rotate(float dy) {
            int before = getScrollY();
            scrollBy(0, Math.round(dy));
            if (ticks && getScrollY() != before) {
                acc += Math.abs(dy);
                if (acc > 28f) {
                    acc = 0;
                    performHapticFeedback(Build.VERSION.SDK_INT >= 34 ? 18 /* ROTARY_SCROLL_TICK */ : HapticFeedbackConstants.CLOCK_TICK);
                }
            }
        }

        @Override
        public boolean onGenericMotionEvent(MotionEvent e) {
            if (e.getAction() == MotionEvent.ACTION_SCROLL && e.getAxisValue(MotionEvent.AXIS_SCROLL) != 0f) {
                rotate(-e.getAxisValue(MotionEvent.AXIS_SCROLL) * ViewConfiguration.get(getContext()).getScaledVerticalScrollFactor());
                return true;
            }
            return super.onGenericMotionEvent(e);
        }

        @Override
        protected void onScrollChanged(int l, int t, int oldl, int oldt) {
            super.onScrollChanged(l, t, oldl, oldt);
            fit();
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            super.onLayout(changed, l, t, r, b);
            fit();
        }

        /** Scale and fade every row by its distance from the middle of the screen. */
        void fit() {
            if (getChildCount() == 0 || getHeight() == 0) return;
            ViewGroup col = (ViewGroup) getChildAt(0);
            float half = getHeight() / 2f;
            for (int i = 0; i < col.getChildCount(); i++) {
                View v = col.getChildAt(i);
                float centre = v.getTop() + v.getHeight() / 2f - getScrollY();
                // 0 in the middle 55%, rising to 1 at the rim
                float edge = (Math.abs(centre - half) / half - 0.52f) / 0.48f;
                float k = Math.max(0f, Math.min(1f, edge));
                float scale = 1f - 0.34f * k * k;
                v.setPivotX(v.getWidth() / 2f);
                v.setPivotY(centre < half ? v.getHeight() : 0f);
                v.setScaleX(scale);
                v.setScaleY(scale);
                v.setAlpha(1f - 0.75f * k * k);
            }
        }
    }

    // ------------------------------------------------------------------ data

    private long nowLocal() {
        long utc = System.currentTimeMillis() / 1000L;
        return utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L;
    }

    private void loadSnapshot() {
        try {
            File f = new File(getFilesDir(), "snapshot.json");
            if (!f.exists()) {
                snapshot = "{}";
                snapshotAt = 0;
                return;
            }
            byte[] b = new byte[(int) f.length()];
            try (FileInputStream in = new FileInputStream(f)) {
                new DataInputStream(in).readFully(b);
            }
            snapshot = new String(b, "UTF-8");
            snapshotAt = f.lastModified();
        } catch (Exception e) {
            snapshot = "{}";
        }
    }

    private void fetch() {
        if (fetching) return;
        fetching = true;
        lastAttempt = System.currentTimeMillis();
        syncStatus = "Syncing…";
        new Thread(() -> {
            boolean ok = btFetch();
            fetching = false;
            syncStatus = ok ? "" : (bluetoothError.isEmpty() ? "Could not reach the phone" : bluetoothError);
            handler.post(() -> {
                loadSnapshot();
                if (resumed) render(false);
            });
        }, "planner-fetch").start();
    }

    /** 0 ready, else why not. */
    private String btState() {
        try {
            if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED) return "Allow Bluetooth for this app";
            BluetoothManager bm = (BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter a = bm == null ? null : bm.getAdapter();
            if (a == null) return "No Bluetooth";
            if (!a.isEnabled()) return "Bluetooth is off";
            if (a.getBondedDevices().isEmpty()) return "Pair the watch with your phone first";
            return "";
        } catch (SecurityException e) {
            return "Allow Bluetooth for this app";
        }
    }

    /** Ask the phone for the planner (blocking: a thread). True when snapshot.json was refreshed. */
    private synchronized boolean btFetch() {
        String why = btState();
        if (!why.isEmpty()) {
            bluetoothError = why;
            return false;
        }
        bluetoothError = "";
        try {
            BluetoothAdapter a = ((BluetoothManager) getSystemService(Context.BLUETOOTH_SERVICE)).getAdapter();
            for (BluetoothDevice d : new ArrayList<>(a.getBondedDevices())) {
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
                    for (Class<?> c : new Class<?>[] { LessonComplicationService.class, AbsentComplicationService.class }) {
                        ComplicationDataSourceUpdateRequester.create(this, new ComponentName(this, c)).requestUpdateAll();
                    }
                    return true;
                } catch (Exception e) {
                    // not the phone with the planner: try the next paired device
                } finally {
                    if (s != null) {
                        try {
                            s.close();
                        } catch (Exception ignored) {
                        }
                    }
                }
            }
            bluetoothError = "Open Smart Planner on the phone and switch Watch on";
        } catch (SecurityException e) {
            bluetoothError = "Allow Bluetooth for this app";
        }
        return false;
    }

    // ------------------------------------------------------------------ drawing

    private int dp(float v) {
        return Math.round(v * density);
    }

    private void applyAccent(int i) {
        accent = ACCENTS[Math.max(0, Math.min(i, ACCENTS.length - 1))];
        container = mix(0xFF1D1B20, accent, 0.30f);
        onContainer = mix(0xFFFFFFFF, accent, 0.18f);
    }

    private static int mix(int a, int b, float t) {
        int r = Math.round(Color.red(a) * (1 - t) + Color.red(b) * t);
        int g = Math.round(Color.green(a) * (1 - t) + Color.green(b) * t);
        int bl = Math.round(Color.blue(a) * (1 - t) + Color.blue(b) * t);
        return Color.rgb(r, g, bl);
    }

    private static final int SURFACE = 0xFF1D1B20;
    private static final int BAD_FILL = 0xFF4A1F1B;
    private static final int BAD_INK = 0xFFFFB4AB;
    private static final int MUTED = 0xFFA9A4B0;

    private int tone(String t, boolean ink) {
        switch (t) {
            case "bad":
                return ink ? BAD_INK : BAD_FILL;
            case "accent":
                return ink ? accent : container;
            case "muted":
                return ink ? MUTED : SURFACE;
            default:
                return ink ? Color.WHITE : SURFACE;
        }
    }

    private View pill(View inner, int fill, float radiusDp, Runnable click) {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(fill);
        bg.setCornerRadius(dp(radiusDp));
        GradientDrawable mask = new GradientDrawable();
        mask.setColor(Color.WHITE);
        mask.setCornerRadius(dp(radiusDp));
        box.setBackground(click == null ? bg : new RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), bg, mask));
        box.addView(inner);
        if (click != null) {
            box.setClickable(true);
            box.setOnClickListener(v -> click.run());
        }
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(6);
        box.setLayoutParams(lp);
        return box;
    }

    private TextView text(String s, float sp, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        t.setTypeface(bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        t.setIncludeFontPadding(false);
        return t;
    }

    private LinearLayout column(int l, int t, int r, int b) {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setPadding(dp(l), dp(t), dp(r), dp(b));
        return c;
    }

    private View chip(String s, int ink, int fill) {
        TextView t = text(s, 11, ink, true);
        t.setPadding(dp(9), dp(4), dp(9), dp(4));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(fill);
        bg.setCornerRadius(dp(12));
        t.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(6);
        t.setLayoutParams(lp);
        return t;
    }

    private void go(JSONObject g) {
        if (g == null) return;
        stack.peek().scrollY = scroller.getScrollY();
        stack.push(new Req(g.optString("page"), g.optLong("day"), g.optLong("id")));
        render(true);
    }

    private void addTitle(String s) {
        TextView t = text(s, 13, MUTED, true);
        t.setGravity(Gravity.CENTER);
        t.setMaxLines(2);
        t.setPadding(0, 0, 0, dp(10));
        list.addView(t, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    private void addHero(JSONObject h) {
        String tn = h.optString("tone", "accent");
        int ink = tn.equals("bad") ? BAD_INK : onContainer;
        LinearLayout c = column(16, 14, 16, 14);
        c.addView(text(h.optString("label"), 11, mix(ink, Color.BLACK, 0.25f), true));
        TextView title = text(h.optString("title"), 22, ink, true);
        title.setMaxLines(2);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tl.topMargin = dp(4);
        c.addView(title, tl);
        TextView time = text(h.optString("time"), 30, ink, true);
        LinearLayout.LayoutParams ml = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ml.topMargin = dp(2);
        c.addView(time, ml);
        c.addView(text(h.optString("sub"), 13, mix(ink, Color.BLACK, 0.15f), false));
        if (!h.optString("chip").isEmpty()) c.addView(chip(h.optString("chip"), BAD_FILL, BAD_INK));
        JSONObject g = h.optJSONObject("go");
        list.addView(pill(c, tn.equals("bad") ? BAD_FILL : container, 28, () -> go(g)));
    }

    private void addItem(JSONObject it) {
        String kind = it.optString("kind");
        String tone = it.optString("tone", "normal");
        switch (kind) {
            case "section": {
                TextView t = text(it.optString("title").toUpperCase(), 11, MUTED, true);
                t.setPadding(dp(8), dp(10), 0, dp(4));
                list.addView(t);
                break;
            }
            case "note": {
                TextView t = text(it.optString("title"), 13, MUTED, false);
                t.setGravity(Gravity.CENTER);
                t.setPadding(dp(8), dp(8), dp(8), dp(8));
                list.addView(t);
                break;
            }
            default: {
                boolean card = kind.equals("card");
                JSONObject g = it.optJSONObject("go");
                LinearLayout c = column(16, card ? 13 : 10, 14, card ? 13 : 10);
                LinearLayout line = new LinearLayout(this);
                line.setOrientation(LinearLayout.HORIZONTAL);
                line.setGravity(Gravity.CENTER_VERTICAL);
                LinearLayout txt = new LinearLayout(this);
                txt.setOrientation(LinearLayout.VERTICAL);
                TextView title = text(it.optString("title"), card ? 16 : 15, tone(tone.equals("bad") ? "bad" : (tone.equals("muted") ? "muted" : "normal"), true), true);
                title.setMaxLines(2);
                title.setEllipsize(android.text.TextUtils.TruncateAt.END);
                txt.addView(title);
                if (!it.optString("sub").isEmpty()) {
                    TextView sub = text(it.optString("sub"), 12, tone.equals("bad") ? mix(BAD_INK, Color.BLACK, 0.2f) : MUTED, false);
                    sub.setPadding(0, dp(2), 0, 0);
                    txt.addView(sub);
                }
                line.addView(txt, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                if (g != null && card) line.addView(text("›", 22, tone.equals("bad") ? BAD_INK : accent, true));
                c.addView(line);
                String chip = it.optString("chip");
                if (!chip.isEmpty()) c.addView(chip(chip, chip.equals("absent") ? BAD_INK : accent, chip.equals("absent") ? BAD_FILL : container));
                list.addView(pill(c, tone.equals("bad") ? BAD_FILL : SURFACE, card ? 24 : 20, g == null ? null : () -> go(g)));
            }
        }
    }

    private void render(boolean animate) {
        Req r = stack.peek();
        int keep = animate ? 0 : scroller.getScrollY();
        list.removeAllViews();
        if (r.page.equals("settings")) {
            renderSettings();
        } else {
            JSONObject s;
            try {
                s = new JSONObject(Native.screen(snapshot, nowLocal(), r.page, r.day, r.id));
            } catch (Throwable e) {
                s = new JSONObject();
            }
            addTitle(s.optString("title", "Planner"));
            JSONObject hero = s.optJSONObject("hero");
            if (hero != null) addHero(hero);
            else if (r.page.equals("home")) addItem(note(s.optString("empty", "Nothing here yet")));
            JSONArray items = s.optJSONArray("items");
            for (int i = 0; items != null && i < items.length(); i++) addItem(items.optJSONObject(i));
            if (r.page.equals("home")) {
                addItem(card("Settings", syncLine(s.optString("synced")), "settings"));
            }
        }
        if (animate) {
            list.setAlpha(0f);
            list.animate().alpha(1f).setDuration(140).start();
        }
        final int target = animate ? r.scrollY : keep;
        scroller.post(() -> {
            scroller.scrollTo(0, target);
            scroller.requestFocus();
            scroller.fit();
        });
    }

    private String syncLine(String at) {
        if (!syncStatus.isEmpty()) return syncStatus;
        return at.isEmpty() ? "Not synced yet" : "Synced " + at;
    }

    private static JSONObject note(String s) {
        try {
            return new JSONObject().put("kind", "note").put("title", s);
        } catch (Exception e) {
            return new JSONObject();
        }
    }

    private static JSONObject card(String title, String sub, String page) {
        try {
            return new JSONObject().put("kind", "card").put("title", title).put("sub", sub).put("go", new JSONObject().put("page", page));
        } catch (Exception e) {
            return new JSONObject();
        }
    }

    // ------------------------------------------------------------------ settings

    private void renderSettings() {
        addTitle("Settings");
        // sync
        String sync = fetching ? "Syncing…" : (!syncStatus.isEmpty() ? syncStatus : (snapshotAt == 0 ? "Not synced yet" : "Last sync " + new java.text.SimpleDateFormat("HH:mm").format(new java.util.Date(snapshotAt))));
        LinearLayout c = column(16, 12, 14, 12);
        c.addView(text("Sync now", 16, Color.WHITE, true));
        TextView sub = text(sync, 12, MUTED, false);
        sub.setPadding(0, dp(2), 0, 0);
        c.addView(sub);
        list.addView(pill(c, SURFACE, 24, () -> {
            fetch();
            render(false);
        }));
        // accent colour
        TextView lab = text("ACCENT", 11, MUTED, true);
        lab.setPadding(dp(8), dp(10), 0, dp(4));
        list.addView(lab);
        LinearLayout dots = new LinearLayout(this);
        dots.setOrientation(LinearLayout.HORIZONTAL);
        dots.setGravity(Gravity.CENTER);
        int selected = prefs.getInt("accent", 0);
        for (int i = 0; i < ACCENTS.length; i++) {
            final int idx = i;
            View d = new View(this);
            GradientDrawable g = new GradientDrawable();
            g.setShape(GradientDrawable.OVAL);
            g.setColor(ACCENTS[i]);
            if (i == selected) g.setStroke(dp(3), Color.WHITE);
            d.setBackground(g);
            d.setContentDescription(ACCENT_NAMES[i]);
            d.setOnClickListener(v -> {
                prefs.edit().putInt("accent", idx).apply();
                applyAccent(idx);
                render(false);
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(24), dp(24));
            lp.setMargins(dp(3), dp(4), dp(3), dp(4));
            dots.addView(d, lp);
        }
        list.addView(dots);
        // bezel ticks
        boolean ticks = prefs.getBoolean("ticks", true);
        LinearLayout t = column(16, 12, 14, 12);
        t.addView(text("Bezel ticks", 16, Color.WHITE, true));
        TextView ts = text(ticks ? "On" : "Off", 12, MUTED, false);
        ts.setPadding(0, dp(2), 0, 0);
        t.addView(ts);
        list.addView(pill(t, SURFACE, 24, () -> {
            prefs.edit().putBoolean("ticks", !ticks).apply();
            render(false);
        }));
        // update
        int st = Updater.state;
        String up;
        if (st == 1) up = "Downloading… " + Updater.progress + "%";
        else if (st == 2) up = "Confirm on the watch";
        else if (st == 3) up = Updater.error;
        else if (st == 4) up = "Installed";
        else if (!updateUrl.isEmpty()) up = updateNote + " is available. Tap to install";
        else up = updateNote.isEmpty() ? "Version " + version() + ". Tap to check" : updateNote;
        LinearLayout u = column(16, 12, 14, 12);
        u.addView(text("Update", 16, Color.WHITE, true));
        TextView us = text(up, 12, MUTED, false);
        us.setPadding(0, dp(2), 0, 0);
        u.addView(us);
        list.addView(pill(u, updateUrl.isEmpty() ? SURFACE : container, 24, this::updateClicked));
        TextView about = text("Smart Planner " + version(), 11, MUTED, false);
        about.setGravity(Gravity.CENTER);
        about.setPadding(0, dp(10), 0, 0);
        list.addView(about);
        if (st == 1 || st == 2 || fetching) handler.postDelayed(() -> {
            if (resumed && stack.peek().page.equals("settings")) render(false);
        }, 700);
    }

    private String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "";
        }
    }

    private void updateClicked() {
        if (!updateUrl.isEmpty()) {
            Updater.install(this, updateUrl);
            render(false);
            return;
        }
        updateNote = "Checking…";
        render(false);
        new Thread(() -> {
            String feed = PlannerActivity.fetch(REPO + "/releases.atom");
            String r = feed.isEmpty() ? "" : Native.newer(feed, REPO, "watch-v", "smplanner-watch", version());
            handler.post(() -> {
                if (feed.isEmpty()) {
                    updateNote = "Could not reach GitHub";
                } else if (r.isEmpty()) {
                    updateNote = "Up to date";
                } else {
                    updateNote = r.substring(0, r.indexOf('|'));
                    updateUrl = r.substring(r.indexOf('|') + 1);
                }
                if (resumed) render(false);
            });
        }, "planner-update").start();
    }
}
