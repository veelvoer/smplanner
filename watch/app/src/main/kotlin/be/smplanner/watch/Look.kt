package be.smplanner.watch

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp

/** The colours: black for the OLED screen, one accent the user picks. */
object Look {
    val accents = listOf(Color(0xFFD0BCFF), Color(0xFF9ECAFF), Color(0xFF80D8C3), Color(0xFFB6E27D), Color(0xFFFFB86B), Color(0xFFFFA8C5))
    val names = listOf("Lilac", "Sky", "Mint", "Lime", "Amber", "Rose")

    val Bg = Color.Black
    val Card = Color(0xFF1D1B20)
    val Ink = Color.White
    val Muted = Color(0xFFA9A4B0)
    val Bad = Color(0xFFFFB4AB)
    val BadFill = Color(0xFF4A1F1B)

    var accentIndex by mutableIntStateOf(0)
    var ticks by mutableStateOf(true)

    val accent: Color get() = accents[accentIndex.coerceIn(0, accents.lastIndex)]
    val container: Color get() = lerp(Card, accent, 0.30f)
    val onContainer: Color get() = lerp(Color.White, accent, 0.18f)

    private fun prefs(c: Context) = c.getSharedPreferences("watch", Context.MODE_PRIVATE)

    fun load(c: Context) {
        accentIndex = prefs(c).getInt("accent", 0)
        ticks = prefs(c).getBoolean("ticks", true)
    }

    fun pick(c: Context, i: Int) {
        accentIndex = i
        prefs(c).edit().putInt("accent", i).apply()
    }

    fun toggleTicks(c: Context) {
        ticks = !ticks
        prefs(c).edit().putBoolean("ticks", ticks).apply()
    }
}
