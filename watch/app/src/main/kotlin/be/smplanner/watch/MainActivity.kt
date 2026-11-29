package be.smplanner.watch

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.HapticFeedbackConstants
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.rotary.onRotaryScrollEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

/** Is the screen on? Nothing refreshes, ticks or polls while it is off. */
object Visible {
    @Volatile var now = true
    var resumes by mutableIntStateOf(0)
}

class WatchActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Look.load(this)
        if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf("android.permission.BLUETOOTH_CONNECT"), 78)
        }
        setContent { WatchApp() }
    }

    override fun onResume() {
        super.onResume()
        Visible.now = true
        Visible.resumes++
    }

    override fun onPause() {
        Visible.now = false
        super.onPause()
    }
}

// ───────────────────────── small building blocks ─────────────────────────

private fun t(size: Int, color: Color, weight: FontWeight = FontWeight.Normal, align: TextAlign = TextAlign.Center) =
    TextStyle(fontSize = size.sp, color = color, fontWeight = weight, textAlign = align, lineHeight = (size + 4).sp)

@Composable
private fun Label(text: String, size: Int = 13, color: Color = Look.Ink, weight: FontWeight = FontWeight.Normal, lines: Int = Int.MAX_VALUE, modifier: Modifier = Modifier, align: TextAlign = TextAlign.Center) =
    BasicText(text, modifier, style = t(size, color, weight, align), maxLines = lines, overflow = TextOverflow.Ellipsis)

/** A tile: pressing squeezes it with a springy overshoot and its corners tighten (all in the draw layer: no relayout per frame). */
@Composable
private fun Tile(modifier: Modifier = Modifier, fill: Color = Look.Card, desc: String? = null, onClick: (() -> Unit)? = null, content: @Composable () -> Unit) {
    var down by remember { mutableStateOf(false) }
    val p = animateFloatAsState(if (down) 1f else 0f, spring(dampingRatio = 0.5f, stiffness = 520f), label = "press")
    Box(
        modifier.fillMaxWidth(0.9f).heightIn(min = 44.dp)
            .graphicsLayer { val v = p.value; scaleX = 1f - 0.07f * v; scaleY = 1f - 0.07f * v; shape = RoundedCornerShape((26f - 10f * v).dp); clip = true }
            .background(fill)
            .semantics { if (onClick != null) role = Role.Button; if (desc != null) contentDescription = desc }
            .then(if (onClick == null) Modifier else Modifier.pointerInput(onClick) { detectTapGestures(onPress = { down = true; tryAwaitRelease(); down = false }, onTap = { onClick() }) })
            .padding(horizontal = 18.dp, vertical = 11.dp),
        contentAlignment = Alignment.CenterStart,
    ) { content() }
}

/** Things grow in one after the other: a short spring from below, scaled up, faded in (transform and opacity only). */
@Composable
private fun Modifier.arrive(index: Int): Modifier {
    val a = remember { Animatable(if (index > 5) 1f else 0f) }
    LaunchedEffect(Unit) { if (index <= 5) { delay(index * 40L); a.animateTo(1f, spring(dampingRatio = 0.72f, stiffness = 260f)) } }
    return this.graphicsLayer { val v = a.value; alpha = v.coerceIn(0f, 1f); translationY = (1f - v) * 24.dp.toPx(); scaleX = 0.9f + 0.1f * v; scaleY = 0.9f + 0.1f * v }
}

// ───────────────────────── the round list: full width in the middle, shrinking towards the top and bottom ─────────────────────────

/**
 * The bezel scrolls with an eased glide instead of a jump: every click adds to the distance still to go and each frame
 * covers a part of it, so quick turns add up smoothly and the list never skips. A light tick runs along, and a stronger one at an end.
 */
@Composable
private fun Modifier.bezel(state: ScrollableState): Modifier {
    val fr = remember { FocusRequester() }
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    val tick = with(LocalDensity.current) { 36.dp.toPx() }
    val r = remember { object { var left = 0f; var job: Job? = null; var run = 0f; var atEnd = false } }
    LaunchedEffect(Unit) { runCatching { fr.requestFocus() } }
    return this.onRotaryScrollEvent { e ->
        r.left += e.verticalScrollPixels * 1.15f
        if (r.job?.isActive != true) r.job = scope.launch {
            try {
                state.scroll {
                    while (kotlin.math.abs(r.left) > 0.5f) {
                        withFrameNanos { }
                        val step = if (kotlin.math.abs(r.left) < 2f) r.left else r.left * 0.24f
                        val used = scrollBy(step)
                        r.left -= step
                        if (kotlin.math.abs(used) < 0.01f) { // at the top or bottom: stop and say so once
                            r.left = 0f
                            if (!r.atEnd) { r.atEnd = true; if (Look.ticks) view.performHapticFeedback(if (Build.VERSION.SDK_INT >= 34) HapticFeedbackConstants.SEGMENT_TICK else HapticFeedbackConstants.LONG_PRESS) }
                        } else {
                            r.atEnd = false
                            r.run += kotlin.math.abs(used)
                            if (r.run >= tick) { r.run = 0f; if (Look.ticks) view.performHapticFeedback(if (Build.VERSION.SDK_INT >= 34) HapticFeedbackConstants.SEGMENT_FREQUENT_TICK else HapticFeedbackConstants.CLOCK_TICK) }
                        }
                    }
                }
            } finally { r.left = 0f }
        }
        true
    }.focusRequester(fr).focusable()
}

/** Where a row sits: in the middle it is full size; towards the top or bottom edge it shrinks, fades and moves in, like the watch's own lists. */
private fun Modifier.edge(state: LazyListState, key: Any): Modifier = this.graphicsLayer {
    val info = state.layoutInfo
    val it = info.visibleItemsInfo.firstOrNull { v -> v.key == key } ?: return@graphicsLayer
    val half = (info.viewportEndOffset - info.viewportStartOffset) / 2f
    if (half <= 0f || it.size > half * 1.2f) return@graphicsLayer // a tall row (the round card) stays as it is
    val d = (it.offset + it.size / 2f - (info.viewportStartOffset + info.viewportEndOffset) / 2f) / half
    val k = ((kotlin.math.abs(d) - 0.45f) / 0.55f).coerceIn(0f, 1f)
    val e = k * k
    val s = 1f - 0.3f * e
    scaleX = s; scaleY = s
    alpha = 1f - 0.7f * e
    translationY = -kotlin.math.sign(d) * it.size * (1f - s) * 0.5f
}

private class RoundScope(private val lazy: LazyListScope, private val state: LazyListState) {
    private var n = 0
    fun item(key: Any? = null, content: @Composable () -> Unit) {
        val k = key ?: "row$n"
        val i = n++
        lazy.item(key = k) { Box(Modifier.fillMaxWidth().edge(state, k).arrive(i), contentAlignment = Alignment.Center) { content() } }
    }

    /** One row as tall as the screen: the round card of the next lesson. */
    fun full(key: Any, content: @Composable () -> Unit) {
        n++
        lazy.item(key = key) { Box(Modifier.fillParentMaxWidth().aspectRatio(1f), contentAlignment = Alignment.Center) { content() } }
    }
}

@Composable
private fun RoundList(state: LazyListState, top: Int = 34, content: RoundScope.() -> Unit) {
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize().bezel(state), state = state, contentPadding = PaddingValues(top = top.dp, bottom = 56.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp),
        ) { RoundScope(this, state).content() }
        ScrollArc(state)
    }
}

/** A thin arc on the right edge: how long the list is and where you are in it. Shows while scrolling, then fades away. */
@Composable
private fun ScrollArc(state: LazyListState) {
    val moving = state.isScrollInProgress
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(moving) { if (moving) shown = true else { delay(900); shown = false } }
    val a = animateFloatAsState(if (shown) 1f else 0f, tween(if (shown) 120 else 450, easing = FastOutSlowInEasing), label = "arc")
    Canvas(Modifier.fillMaxSize().graphicsLayer { alpha = a.value }) {
        val info = state.layoutInfo
        val vis = info.visibleItemsInfo
        if (vis.isEmpty() || !(state.canScrollForward || state.canScrollBackward)) return@Canvas
        val avg = vis.sumOf { it.size }.toFloat() / vis.size + 6.dp.toPx()
        val view = (info.viewportEndOffset - info.viewportStartOffset).toFloat()
        val total = (avg * info.totalItemsCount).coerceAtLeast(view)
        val first = vis.first()
        val pos = first.index * avg + (info.viewportStartOffset - first.offset)
        val frac = (view / total).coerceIn(0.12f, 1f)
        val p = if (state.canScrollForward) (pos / (total - view).coerceAtLeast(1f)).coerceIn(0f, 1f) else 1f
        val w = 4.dp.toPx(); val inset = 5.dp.toPx() + w / 2
        val tl = Offset(inset, inset); val sz = Size(size.width - inset * 2, size.height - inset * 2)
        val span = 56f
        drawArc(Look.Card, -span / 2, span, false, tl, sz, style = Stroke(w, cap = StrokeCap.Round))
        val sweep = span * frac
        drawArc(Look.Ink.copy(alpha = 0.85f), -span / 2 + (span - sweep) * p, sweep, false, tl, sz, style = Stroke(w, cap = StrokeCap.Round))
    }
}

// ───────────────────────── app ─────────────────────────

private data class Route(val page: String, val day: Long = 0, val id: Long = 0, val depth: Int = 0)

private class Env(val snapshot: String, val snapshotAt: Long, val now: Long, val syncing: Boolean, val syncMsg: String, val go: (Go) -> Unit, val sync: () -> Unit)

@Composable
fun WatchApp() {
    val c = LocalContext.current
    val scope = rememberCoroutineScope()
    var stack by remember { mutableStateOf(listOf(Route("home"))) }
    var rev by remember { mutableIntStateOf(0) }
    var syncing by remember { mutableStateOf(false) }
    var syncMsg by remember { mutableStateOf("") }
    var now by remember { mutableLongStateOf(nowLocal()) }
    val snap = remember(rev) { Data.snapshot(c) }

    fun sync() {
        if (syncing) return
        syncing = true
        scope.launch {
            val ok = withContext(Dispatchers.IO) { Link.fetch(c) }
            syncMsg = if (ok) "" else Link.error
            if (ok) {
                val v = withContext(Dispatchers.IO) { Link.phoneVersion(c) }
                Upd.phone = if (v.isNotEmpty() && Face.newer(v, Face.appVersion(c))) v else ""
            }
            syncing = false
            rev++
        }
    }
    // Bluetooth only when the copy is old: a fresh one costs nothing
    LaunchedEffect(Visible.resumes) {
        now = nowLocal()
        if (System.currentTimeMillis() - Data.snapshot(c).second > 10 * 60_000L) sync()
    }
    // once a minute while the screen is on: the countdown and the current lesson move on
    LaunchedEffect(Unit) { while (true) { delay(60_000); while (!Visible.now) delay(1000); now = nowLocal() } }

    val env = Env(snap.first, snap.second, now, syncing, syncMsg, { g -> stack = stack + Route(g.page, g.day, g.id, stack.size) }, ::sync)
    val states = remember { HashMap<Route, LazyListState>() }

    BackHandler(stack.size > 1) { stack = stack.dropLast(1) }
    Box(Modifier.fillMaxSize().background(Look.Bg)) {
        AnimatedContent(targetState = stack.last(), modifier = Modifier.fillMaxSize(), label = "screen", transitionSpec = {
            val fwd = targetState.depth >= initialState.depth
            val sp = spring<IntOffset>(dampingRatio = 0.85f, stiffness = 420f, visibilityThreshold = IntOffset(1, 1))
            val fl = spring<Float>(dampingRatio = 1f, stiffness = 500f)
            (slideInHorizontally(sp) { w -> if (fwd) w / 3 else -w / 3 } + fadeIn(fl) + scaleIn(fl, 0.9f)) togetherWith
                (slideOutHorizontally(sp) { w -> if (fwd) -w / 4 else w / 4 } + fadeOut(fl) + scaleOut(fl, 0.9f))
        }) { route ->
            val ls = states.getOrPut(route) { LazyListState() }
            if (route.page == "settings") Settings(env, ls) else Page(route, env, ls)
        }
    }
}

// ───────────────────────── screens from the Rust core ─────────────────────────

@Composable
private fun Page(route: Route, env: Env, ls: LazyListState) {
    val c = LocalContext.current
    val s = remember(route, env.snapshot, env.now / 60) { Data.screen(env.snapshot, env.now, Go(route.page, route.day, route.id)) }
    val home = route.page == "home"
    val faceNeeds by produceState(Face.needsInstall(c), Visible.resumes, be.smplanner.phone.Updater.state) { value = Face.needsInstall(c) }
    RoundList(ls, top = if (home) 0 else 34) {
        if (home) {
            full("hero") { Hero(s, env) }
        } else {
            item("title") { Label(s.title, 14, Look.Muted, FontWeight.Medium, 2, Modifier.fillMaxWidth(0.62f)) }
        }
        s.items.forEachIndexed { i, it -> item("i$i") { ItemView(it, env) } }
        if (home) {
            if (Upd.phone.isNotEmpty()) item("phoneupdate") { val sc = rememberCoroutineScope(); Tile(fill = Look.container, onClick = { if (!Upd.busy) installFromPhone(c, sc) }) { Column { Label("Update ${Upd.phone}", 16, Look.onContainer, FontWeight.Bold, align = TextAlign.Start); Label(if (Upd.busy) "Getting it from the phone…" else "From your phone. Tap to install", 12, Look.onContainer.copy(alpha = 0.8f), align = TextAlign.Start) } } }
            if (faceNeeds) item("face") { Tile(fill = Look.container, onClick = { Face.install(c) }) { Column { Label("Watch face", 16, Look.onContainer, FontWeight.Bold, align = TextAlign.Start); Label(if (Face.version(c) == null) "Tap to install it" else "Tap to update it", 12, Look.onContainer.copy(alpha = 0.8f), align = TextAlign.Start) } } }
            item("settings") { ItemView(Item("card", "Settings", syncLine(env, s.synced), "", "normal", Go("settings")), env) }
        }
    }
}

private fun syncLine(env: Env, at: String) = when {
    env.syncing -> "Syncing…"
    env.syncMsg.isNotEmpty() -> env.syncMsg
    at.isEmpty() -> "Not synced yet"
    else -> "Synced $at"
}

@Composable
private fun ItemView(it: Item, env: Env) {
    val bad = it.tone == "bad"
    when (it.kind) {
        "section" -> Label(it.title.uppercase(), 11, Look.Muted, FontWeight.Bold, modifier = Modifier.fillMaxWidth(0.8f).padding(top = 8.dp), align = TextAlign.Start)
        "note" -> Label(it.title, 13, Look.Muted, modifier = Modifier.fillMaxWidth(0.78f).padding(vertical = 6.dp))
        else -> Tile(fill = if (bad) Look.BadFill else Look.Card, onClick = it.go?.let { g -> { env.go(g) } }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Label(it.title, if (it.kind == "card") 16 else 15, if (bad) Look.Bad else if (it.tone == "muted") Look.Muted else Look.Ink, FontWeight.Bold, 2, align = TextAlign.Start)
                    if (it.sub.isNotEmpty()) Label(it.sub, 12, if (bad) Look.Bad.copy(alpha = 0.8f) else Look.Muted, align = TextAlign.Start)
                    if (it.chip.isNotEmpty()) Chip(it.chip)
                }
                if (it.kind == "card" && it.go != null) Label("›", 22, if (bad) Look.Bad else Look.accent, FontWeight.Bold)
            }
        }
    }
}

@Composable
private fun Chip(text: String) {
    val bad = text == "absent" || text == "cancelled"
    Box(Modifier.padding(top = 4.dp).clip(RoundedCornerShape(10.dp)).background(if (bad) Look.BadFill else Look.container).padding(horizontal = 8.dp, vertical = 2.dp)) {
        Label(text, 11, if (bad) Look.Bad else Look.accent, FontWeight.Bold)
    }
}

/** The next lesson as a round card the size of the screen: a ring shows how far the lesson is, or how close. */
@Composable
private fun Hero(s: Screen, env: Env) {
    val h = s.hero
    val bad = h?.tone == "bad"
    val fill = if (bad) Look.BadFill else Look.container
    val ink = if (bad) Look.Bad else Look.onContainer
    val ring = if (bad) Look.Bad else Look.accent
    val p by animateFloatAsState(h?.progress ?: 0f, tween(900, easing = FastOutSlowInEasing), label = "ring")
    var down by remember { mutableStateOf(false) }
    val press by animateFloatAsState(if (down) 1f else 0f, spring(dampingRatio = 0.5f, stiffness = 520f), label = "press")
    Box(
        Modifier.fillMaxSize().padding(5.dp).graphicsLayer { scaleX = 1f - 0.04f * press; scaleY = 1f - 0.04f * press }
            .then(if (h?.go != null) Modifier.pointerInput(h.go) { detectTapGestures(onPress = { down = true; tryAwaitRelease(); down = false }, onTap = { env.go(h.go) }) } else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            drawCircle(fill)
            val w = 6.dp.toPx(); val inset = w / 2 + 2.dp.toPx()
            val tl = Offset(inset, inset); val sz = Size(size.width - inset * 2, size.height - inset * 2)
            drawArc(Color.White.copy(alpha = 0.10f), 0f, 360f, false, tl, sz, style = Stroke(w))
            if (h != null) drawArc(ring, -90f, 360f * p.coerceIn(0.02f, 1f), false, tl, sz, style = Stroke(w, cap = StrokeCap.Round))
        }
        Column(Modifier.fillMaxWidth(0.68f), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            if (h == null) {
                Label(s.empty.ifEmpty { "No more lessons" }, 15, ink, FontWeight.Bold)
            } else {
                Label(h.label, 11, ink.copy(alpha = 0.75f), FontWeight.Bold)
                Label(h.title, 19, ink, FontWeight.Bold, 3, Modifier.padding(top = 2.dp))
                Label(h.time, 32, ink, FontWeight.Bold, 1)
                Label(h.sub, 12, ink.copy(alpha = 0.85f), lines = 2)
                if (h.chip.isNotEmpty()) Box(Modifier.padding(top = 5.dp).clip(RoundedCornerShape(10.dp)).background(Look.BadFill).padding(horizontal = 8.dp, vertical = 2.dp)) { Label(h.chip, 11, Look.Bad, FontWeight.Bold) }
            }
        }
    }
}

// ───────────────────────── settings ─────────────────────────

private object Upd {
    /** A newer watch app the phone has ready ("" when none). */
    var phone by mutableStateOf("")
    var pnote by mutableStateOf("")
    var note by mutableStateOf("")
    var url by mutableStateOf("")
    var busy by mutableStateOf(false)
}

/** Fetch the watch app from the phone over Bluetooth and hand it to Android's installer (it asks once on the watch). */
private fun installFromPhone(c: Context, scope: kotlinx.coroutines.CoroutineScope) {
    scope.launch {
        Upd.busy = true
        val f = withContext(Dispatchers.IO) { Link.pullApk(c) }
        Upd.busy = false
        if (f == null) Upd.pnote = Link.error.ifEmpty { "The phone has no update ready" }
        else be.smplanner.phone.Updater.installFile(c, f, c.packageName)
    }
}

private const val REPO = "https://github.com/veelvoer/smplanner"

@Composable
private fun Settings(env: Env, ls: LazyListState) {
    val c = LocalContext.current
    val scope = rememberCoroutineScope()
    // the update installer reports through these: look again while it works
    val st by produceState(0, Visible.resumes) { while (true) { value = be.smplanner.phone.Updater.state * 1000 + be.smplanner.phone.Updater.progress; delay(if (value / 1000 in 1..2) 400 else 2000) } }
    val state = st / 1000
    val faceVer = remember(st, Visible.resumes) { Face.version(c) }
    RoundList(ls) {
        item("title") { Label("Settings", 14, Look.Muted, FontWeight.Medium) }
        item("sync") {
            Tile(onClick = { env.sync() }) { Column { Label("Sync now", 16, Look.Ink, FontWeight.Bold, align = TextAlign.Start); Label(syncLine(env, ""), 12, Look.Muted, lines = 2, align = TextAlign.Start) } }
        }
        item("accent") {
            Tile {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                    Label("Accent", 12, Look.Muted)
                    Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        Look.accents.forEachIndexed { i, col ->
                            Box(
                                Modifier.size(22.dp).clip(CircleShape).background(col)
                                    .then(if (i == Look.accentIndex) Modifier.border(3.dp, Color.White, CircleShape) else Modifier)
                                    .semantics { role = Role.Button; contentDescription = Look.names[i] }
                                    .pointerInput(i) { detectTapGestures { Look.pick(c, i) } },
                            )
                        }
                    }
                }
            }
        }
        item("ticks") { Tile(onClick = { Look.toggleTicks(c) }) { Column { Label("Bezel haptics", 16, Look.Ink, FontWeight.Bold, align = TextAlign.Start); Label(if (Look.ticks) "On" else "Off", 12, Look.Muted, align = TextAlign.Start) } } }
        item("face") {
            val needs = Face.needsInstall(c)
            Tile(fill = if (needs) Look.container else Look.Card, onClick = { Face.install(c) }) {
                Column {
                    Label("Watch face", 16, Look.Ink, FontWeight.Bold, align = TextAlign.Start)
                    Label(
                        when { state == 1 -> "Working…"; state == 2 -> "Confirm on the watch"; state == 3 -> shortErr(be.smplanner.phone.Updater.error); faceVer == null -> "Tap to install"; needs -> "Tap to update ($faceVer)"; else -> "Installed ($faceVer). Long-press the face to pick it" },
                        12, Look.Muted, lines = 3, align = TextAlign.Start,
                    )
                }
            }
        }
        item("phoneupd") {
            Tile(fill = if (Upd.phone.isNotEmpty()) Look.container else Look.Card, onClick = { if (!Upd.busy) { if (Upd.phone.isNotEmpty()) installFromPhone(c, scope) else scope.launch { Upd.busy = true; val v = withContext(Dispatchers.IO) { Link.phoneVersion(c) }; Upd.busy = false; Upd.phone = if (v.isNotEmpty() && Face.newer(v, Face.appVersion(c))) v else ""; Upd.pnote = if (v.isEmpty()) (Link.error.ifEmpty { "The phone has no watch update" }) else if (Upd.phone.isEmpty()) "Already the newest" else "" } } }) {
                Column {
                    Label("Update from phone", 16, Look.Ink, FontWeight.Bold, align = TextAlign.Start)
                    Label(when { Upd.busy -> "Asking the phone…"; Upd.phone.isNotEmpty() -> "Version ${Upd.phone} is ready. Tap to install"; Upd.pnote.isNotEmpty() -> Upd.pnote; else -> "Tap to ask the phone" }, 12, Look.Muted, lines = 3, align = TextAlign.Start)
                }
            }
        }
        item("update") {
            val ready = Upd.url.isNotEmpty()
            Tile(fill = if (ready) Look.container else Look.Card, onClick = {
                if (ready) be.smplanner.phone.Updater.install(c, Upd.url)
                else if (!Upd.busy) scope.launch {
                    Upd.busy = true; Upd.note = "Checking…"
                    val r = withContext(Dispatchers.IO) { runCatching { checkUpdate(c) }.getOrDefault("!") }
                    when { r == "!" -> Upd.note = "Could not reach GitHub"; r.isEmpty() -> Upd.note = "Up to date"; else -> { Upd.note = r.substringBefore('|'); Upd.url = r.substringAfter('|') } }
                    Upd.busy = false
                }
            }) {
                Column {
                    Label("App update", 16, Look.Ink, FontWeight.Bold, align = TextAlign.Start)
                    Label(
                        when { state == 1 -> "Downloading… ${st % 1000}%"; state == 2 -> "Confirm on the watch"; state == 3 -> shortErr(be.smplanner.phone.Updater.error); ready -> "${Upd.note} is ready. Tap to install"; Upd.note.isEmpty() -> "Version ${Face.appVersion(c)}. Tap to check"; else -> Upd.note },
                        12, Look.Muted, lines = 3, align = TextAlign.Start,
                    )
                }
            }
        }
        item("about") { Label("Smart Planner ${Face.appVersion(c)}", 11, Look.Muted) }
    }
}

/** The installer's own text is long: say what it means in a few words. */
private fun shortErr(e: String) =
    if (e.contains("INCOMPATIBLE") || e.contains("signatures") || e.contains("INCONSISTENT")) "Different signing key: uninstall the app once, then install the new one"
    else e.take(70)

/** "version|url" of a newer release, "" when up to date. */
private fun checkUpdate(c: Context): String {
    val con = URL("$REPO/releases.atom").openConnection() as HttpURLConnection
    con.connectTimeout = 8000; con.readTimeout = 12000; con.setRequestProperty("User-Agent", "SmartPlanner-watch")
    val feed = try { con.inputStream.bufferedReader().readText() } finally { con.disconnect() }
    return Native.newer(feed, REPO, "watch-v", "smplanner-watch", Face.appVersion(c))
}
