package be.smplanner.watch

import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.util.TimeZone
import java.util.UUID

/** Where a tap leads. */
data class Go(val page: String, val day: Long = 0, val id: Long = 0)

data class Item(val kind: String, val title: String, val sub: String, val chip: String, val tone: String, val go: Go?)

data class Hero(val label: String, val title: String, val time: String, val sub: String, val chip: String, val tone: String, val progress: Float, val go: Go?)

/** One screen, as the Rust core describes it. */
data class Screen(val title: String, val hero: Hero?, val items: List<Item>, val empty: String, val synced: String)

fun nowLocal(): Long {
    val utc = System.currentTimeMillis() / 1000L
    return utc + TimeZone.getDefault().getOffset(utc * 1000L) / 1000L
}

private fun JSONObject.go(): Go? = optJSONObject("go")?.let { Go(it.optString("page"), it.optLong("day"), it.optLong("id")) }

object Data {
    /** The cached snapshot the phone handed over, and when it arrived. */
    fun snapshot(c: Context): Pair<String, Long> {
        val f = File(c.filesDir, "snapshot.json")
        return if (f.exists()) runCatching { f.readText() to f.lastModified() }.getOrDefault("{}" to 0L) else "{}" to 0L
    }

    fun screen(snapshot: String, now: Long, go: Go): Screen {
        val j = runCatching { JSONObject(Native.screen(snapshot, now, go.page, go.day, go.id)) }.getOrDefault(JSONObject())
        val items = j.optJSONArray("items") ?: JSONArray()
        val hero = j.optJSONObject("hero")?.let {
            Hero(it.optString("label"), it.optString("title"), it.optString("time"), it.optString("sub"), it.optString("chip"), it.optString("tone", "accent"), it.optDouble("progress", 0.0).toFloat(), it.go())
        }
        return Screen(
            j.optString("title", "Planner"), hero,
            (0 until items.length()).map { i -> items.getJSONObject(i).let { Item(it.optString("kind"), it.optString("title"), it.optString("sub"), it.optString("chip"), it.optString("tone", "normal"), it.go()) } },
            j.optString("empty"), j.optString("synced"),
        )
    }
}

/** The Bluetooth link to the phone: it answers with its newest snapshot. The watch never needs Wi-Fi for its data. */
object Link {
    private const val SERVICE = "7d1a52c4-3f58-4e1b-a1c6-5b0f9c2e7a42"
    @Volatile var error = ""

    private fun state(c: Context): String = try {
        val bt = (c.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter
        when {
            Build.VERSION.SDK_INT >= 31 && c.checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED -> "Allow Bluetooth for this app"
            bt == null -> "No Bluetooth"
            !bt.isEnabled -> "Bluetooth is off"
            bt.bondedDevices.isEmpty() -> "Pair the watch with your phone first"
            else -> ""
        }
    } catch (e: SecurityException) { "Allow Bluetooth for this app" }

    /** Blocking (a background thread). True when snapshot.json was refreshed. */
    @Synchronized
    fun fetch(c: Context): Boolean {
        error = state(c)
        if (error.isNotEmpty()) return false
        try {
            val bt: BluetoothAdapter = (c.getSystemService(Context.BLUETOOTH_SERVICE) as BluetoothManager).adapter
            for (d in bt.bondedDevices.toList()) {
                val s = runCatching { d.createRfcommSocketToServiceRecord(UUID.fromString(SERVICE)) }.getOrNull() ?: continue
                try {
                    s.connect()
                    DataOutputStream(s.outputStream).also { it.writeByte(1); it.flush() }
                    val input = DataInputStream(s.inputStream)
                    val n = input.readInt()
                    if (n <= 0 || n > 8 * 1024 * 1024) continue
                    val data = ByteArray(n).also { input.readFully(it) }
                    val tmp = File(c.filesDir, "snapshot.json.tmp")
                    tmp.writeBytes(data)
                    if (!tmp.renameTo(File(c.filesDir, "snapshot.json"))) continue
                    for (svc in listOf(LessonComplicationService::class.java, AbsentComplicationService::class.java)) {
                        ComplicationDataSourceUpdateRequester.create(c, ComponentName(c, svc)).requestUpdateAll()
                    }
                    return true
                } catch (e: Exception) {
                    // not the phone with the planner: the next paired device
                } finally { runCatching { s.close() } }
            }
            error = "Open Smart Planner on the phone and switch Watch on"
        } catch (e: SecurityException) { error = "Allow Bluetooth for this app" }
        return false
    }
}

/** The watch face lives in its own small package (a Watch Face Format face has no code); it travels inside this app. */
object Face {
    const val PACKAGE = "be.smplanner.face"

    fun version(c: Context): String? = runCatching { c.packageManager.getPackageInfo(PACKAGE, 0).versionName }.getOrNull()
    fun appVersion(c: Context): String = runCatching { c.packageManager.getPackageInfo(c.packageName, 0).versionName }.getOrNull() ?: ""

    private fun parse(v: String) = v.removePrefix("v").split('.').map { it.toIntOrNull() ?: 0 }
    fun newer(a: String, b: String): Boolean {
        val x = parse(a); val y = parse(b)
        for (i in 0 until 3) { val p = x.getOrElse(i) { 0 }; val q = y.getOrElse(i) { 0 }; if (p != q) return p > q }
        return false
    }

    /** Not installed, or older than the one this app carries. */
    fun needsInstall(c: Context): Boolean = version(c).let { it == null || newer(appVersion(c), it) }

    fun install(c: Context) {
        val f = File(c.cacheDir, "face.apk")
        c.assets.open("face.apk").use { i -> f.outputStream().use { o -> i.copyTo(o) } }
        be.smplanner.phone.Updater.installFile(c, f, PACKAGE)
    }
}
