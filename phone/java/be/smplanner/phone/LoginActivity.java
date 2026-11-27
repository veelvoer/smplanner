package be.smplanner.phone;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Bundle;
import android.webkit.CookieManager;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.util.LinkedHashSet;

/**
 * Logs in to the school's study-week page (Smartschool login) in a web view. When the page itself is reached the session
 * cookies are saved to campus.cookie in the app's files: the Rust side fetches and reads the absent teachers with them,
 * also in the background when the watch asks. The password never reaches the app.
 */
public class LoginActivity extends Activity {
    private static final String HOST = "campusimpuls.be";
    private static final String URL = "https://campusimpuls.be/it/studieweekoverzicht/";
    private boolean done = false;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        WebView web = new WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setDomStorageEnabled(true);
        CookieManager cm = CookieManager.getInstance();
        cm.setAcceptCookie(true);
        cm.setAcceptThirdPartyCookies(web, true);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageStarted(WebView v, String url, Bitmap icon) {
                trySave(url);
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                trySave(url);
                // some sessions are set from JavaScript after the page has loaded
                v.postDelayed(() -> trySave(url), 750);
            }
        });
        setContentView(web);
        web.loadUrl(URL);
    }

    private void trySave(String pageUrl) {
        if (done) return;
        Uri u = Uri.parse(pageUrl);
        String host = u.getHost() == null ? "" : u.getHost();
        String path = u.getPath() == null ? "" : u.getPath();
        // the first loads are the login redirects, before any session cookie exists: keep waiting
        if (!host.endsWith(HOST) || !path.contains("studieweek")) return;
        CookieManager cm = CookieManager.getInstance();
        cm.flush();
        LinkedHashSet<String> parts = new LinkedHashSet<>();
        for (String s : new String[] { pageUrl, "https://" + HOST, "https://www." + HOST, "https://" + HOST + "/it/" }) {
            String c = cm.getCookie(s);
            if (c == null) continue;
            for (String p : c.split(";")) {
                p = p.trim();
                if (p.contains("=")) parts.add(p);
            }
        }
        if (parts.isEmpty()) return;
        try (FileOutputStream f = new FileOutputStream(new File(getFilesDir(), "campus.cookie"))) {
            f.write(String.join("; ", parts).getBytes("UTF-8"));
        } catch (Exception e) {
            return;
        }
        done = true;
        Toast.makeText(this, "Logged in", Toast.LENGTH_SHORT).show();
        finish();
    }
}
