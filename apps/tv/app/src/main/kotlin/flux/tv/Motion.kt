package flux.tv

import android.os.SystemClock
import android.view.KeyEvent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch

/**
 * How Flux moves: things land with a small bounce and answer the remote at once.
 * Nothing here ever makes a press wait. A held button, or presses that follow
 * each other closely, skip the movement altogether, and so does the calm setting.
 */
object Motion {
    val Out = CubicBezierEasing(0.2f, 0.8f, 0.2f, 1f)
    val In = CubicBezierEasing(0.4f, 0f, 1f, 1f)
    val Emphasis = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    val Settle = CubicBezierEasing(0.16f, 1f, 0.3f, 1f)

    /** Chosen by the viewer in the settings. */
    var quiet by mutableStateOf(false)

    /** The television's own animations are switched off. */
    var systemOff by mutableStateOf(false)

    /** No bounce, no travel, short fades only. */
    val calm get() = quiet || systemOff

    private var lastPress = 0L

    /** True while the remote is moving faster than a movement could be read. */
    var rushed = false
        private set

    /** Every press goes through here first, so the pace of the remote is known. */
    fun pressed(event: KeyEvent) {
        if (event.action != KeyEvent.ACTION_DOWN) return
        val now = SystemClock.uptimeMillis()
        rushed = event.repeatCount > 0 || now - lastPress < 120
        lastPress = now
    }

    val still get() = calm || rushed

    /** Arrives a little past its place and settles: the ring, a poster lifting. */
    fun <T> bounce(): AnimationSpec<T> = if (still) snap() else spring(0.62f, 480f)

    /** The ring's own way of travelling: quick, and only just past its place however far it came. */
    fun <T> glide(): AnimationSpec<T> = if (still) snap() else spring(0.78f, 520f)

    /** A sharper kick, for small things answering a press: a heart, a tick, a thumb. */
    fun <T> pop(): AnimationSpec<T> = if (calm) snap() else spring(0.4f, 700f)

    /** A plain timed change, for fades and for anything that must not overshoot. */
    fun <T> ease(millis: Int, easing: CubicBezierEasing = Out): AnimationSpec<T> = if (calm) snap() else tween(millis, easing = easing)
}

/**
 * The one focus ring of the app. It travels from what the remote leaves to what
 * it lands on, instead of each thing drawing a ring of its own. Pictures keep it
 * around them; a button fills with the accent colour instead, so the ring only
 * carries the eye there and melts into it.
 */
class Glide(private val scope: CoroutineScope) {
    private var holder: Any? = null
    private var leftAt = 0L

    /** Where the thing in focus sits; it follows it while a list scrolls. */
    var target by mutableStateOf<Rect?>(null)
        private set
    var radius by mutableFloatStateOf(0f)
        private set

    /** The thing in focus shows the focus by itself. */
    var filled by mutableStateOf(false)
        private set

    /** The last place the ring was seen, kept for a moment after the focus leaves. */
    var resting: Rect? = null
        private set

    /** How far the ring still is from its target, edge by edge. */
    val lag = Animatable(Rect.Zero, Rect.VectorConverter)

    /** Where the ring is drawn right now. */
    fun shown(): Rect? = target?.let { to ->
        val by = lag.value
        Rect(to.left + by.left, to.top + by.top, to.right + by.right, to.bottom + by.bottom)
    }

    fun aim(who: Any, rect: Rect, radius: Float, filled: Boolean) {
        // A ring that left a moment ago is still on its way; one that has been gone longer simply appears.
        val from = shown() ?: resting?.takeIf { SystemClock.uptimeMillis() - leftAt < 200 }
        holder = who
        target = rect
        this.radius = radius
        this.filled = filled
        // Started at once: a frame must never show the ring already arrived and then going back.
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            if (from == null || Motion.still) {
                lag.snapTo(Rect.Zero)
            } else {
                lag.snapTo(Rect(from.left - rect.left, from.top - rect.top, from.right - rect.right, from.bottom - rect.bottom))
                lag.animateTo(Rect.Zero, Motion.glide())
            }
        }
    }

    fun follow(who: Any, rect: Rect, radius: Float, filled: Boolean) {
        if (holder === who) target = rect else aim(who, rect, radius, filled)
    }

    fun drop(who: Any) {
        if (holder !== who) return
        resting = shown()
        leftAt = SystemClock.uptimeMillis()
        holder = null
        target = null
    }
}

val LocalGlide = staticCompositionLocalOf<Glide> { error("no ring") }

/** The width of the focus ring. Pictures leave this much room around themselves for it. */
val RING = 3.dp

/** Draws the ring over everything else. */
@Composable
fun GlideRing(glide: Glide) {
    val stroke = with(LocalDensity.current) { RING.toPx() }
    val there by remember { derivedStateOf { glide.target != null && !glide.filled } }
    val alpha by animateFloatAsState(if (there) 1f else 0f, Motion.ease(if (there) 80 else 180), label = "ring")
    Box(
        Modifier.fillMaxSize().drawBehind {
            if (Motion.calm && !there) return@drawBehind
            val at = glide.shown() ?: glide.resting ?: return@drawBehind
            if (alpha <= 0f || at.width <= stroke || at.height <= stroke) return@drawBehind
            drawRoundRect(
                Tokens.Accent,
                Offset(at.left + stroke / 2, at.top + stroke / 2),
                Size(at.width - stroke, at.height - stroke),
                CornerRadius((glide.radius - stroke / 2).coerceAtLeast(0f)),
                Stroke(stroke),
                alpha,
            )
        },
    )
}

private class Seat {
    var place: LayoutCoordinates? = null
    var focused = false
}

/**
 * Makes the ring come to this when it takes the focus. `lift` is how much it
 * grows under the remote; `filled` says it colours itself in when focused.
 */
@Composable
fun Modifier.ringed(radius: Dp, lift: Float = 1f, filled: Boolean = false): Modifier {
    val glide = LocalGlide.current
    val seat = remember { Seat() }
    val corner = with(LocalDensity.current) { radius.toPx() }
    DisposableEffect(Unit) { onDispose { glide.drop(seat) } }
    fun rect(place: LayoutCoordinates): Rect {
        // Lists cut what they show to their own edges; the ring wants the whole of the thing.
        val laid = place.findRootCoordinates().localBoundingBoxOf(place, clipBounds = false)
        val grown = Size(laid.width * lift, laid.height * lift)
        return Rect(laid.center - Offset(grown.width / 2, grown.height / 2), grown)
    }
    return onGloballyPositioned {
        seat.place = it
        if (seat.focused) glide.follow(seat, rect(it), corner, filled)
    }.onFocusChanged {
        seat.focused = it.isFocused
        val place = seat.place?.takeIf { place -> place.isAttached }
        if (!it.isFocused) glide.drop(seat) else if (place != null) glide.aim(seat, rect(place), corner, filled)
    }
}

/** Comes up into its place when its screen opens. */
@Composable
fun Modifier.arrives(from: Dp = 18.dp): Modifier {
    val away = remember { Animatable(if (Motion.calm) 0f else 1f) }
    val distance = with(LocalDensity.current) { from.toPx() }
    LaunchedEffect(Unit) { away.animateTo(0f, spring(0.62f, 300f)) }
    return graphicsLayer { translationY = away.value * distance }
}

/**
 * One screen giving way to another. The screen that opens grows out of whatever
 * was pressed to open it, and goes back into it when the viewer leaves.
 */
class Turn(private val scope: CoroutineScope) {
    /** 0 when the change starts, 1 once the new screen is all there is. */
    val progress = Animatable(1f)
    var opening = true
        private set
    var origin: Rect? = null
        private set

    fun start(opening: Boolean, origin: Rect?) {
        this.opening = opening
        this.origin = origin
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            progress.snapTo(0f)
            progress.animateTo(1f, if (Motion.calm) tween(120) else tween(if (opening) 340 else 280, easing = Motion.Emphasis))
        }
    }
}
