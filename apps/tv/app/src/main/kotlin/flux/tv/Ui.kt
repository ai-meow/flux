package flux.tv

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// --- Type -----------------------------------------------------------------------

private fun family(resource: Int, vararg weights: Int) = FontFamily(
    weights.map { Font(resource, FontWeight(it), variationSettings = FontVariation.Settings(FontVariation.weight(it))) },
)

private val Display = family(R.font.space_grotesk, 500, 600, 700)
private val Body = family(R.font.inter, 400, 500, 600)

/** Sizes are for a television seen from the sofa: nothing under 14 sp. */
object Type {
    val Hero = TextStyle(fontFamily = Display, fontWeight = FontWeight(600), fontSize = 44.sp, lineHeight = 48.sp, letterSpacing = (-0.03).em)
    val Heading = TextStyle(fontFamily = Display, fontWeight = FontWeight(600), fontSize = 22.sp, lineHeight = 28.sp, letterSpacing = (-0.02).em)
    val Code = TextStyle(fontFamily = Display, fontWeight = FontWeight(600), fontSize = 76.sp, letterSpacing = 0.12.em)
    val Title = TextStyle(fontFamily = Body, fontWeight = FontWeight(600), fontSize = 16.sp, lineHeight = 22.sp)
    val Text = TextStyle(fontFamily = Body, fontWeight = FontWeight(400), fontSize = 16.sp, lineHeight = 25.sp)
    val Small = TextStyle(fontFamily = Body, fontWeight = FontWeight(500), fontSize = 14.sp, lineHeight = 19.sp)
}

@Composable
fun Label(
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = Type.Text,
    color: Color = Tokens.Text,
    lines: Int = Int.MAX_VALUE,
) {
    BasicText(text, modifier, style.copy(color = color), overflow = TextOverflow.Ellipsis, maxLines = lines)
}

// --- Icons ----------------------------------------------------------------------

/** Outlines from Lucide (ISC licence), the set the web app uses. */
object Icons {
    private fun icon(path: String, filled: Boolean = false) = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(
            pathData = addPathNodes(path),
            fill = if (filled) SolidColor(Color.White) else null,
            stroke = SolidColor(Color.White),
            strokeLineWidth = 2f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
        .build()

    val Play = icon("M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z")
    val Pause = icon("M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z M6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z")
    val SkipForward = icon("M21 4v16 M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z")
    val Captions = icon("M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2z M7 15h4m4 0h2M7 11h2m4 0h4")
    val AudioLines = icon("M2 10v3 M6 6v11 M10 3v18 M14 8v7 M18 5v13 M22 10v3")
    val Check = icon("M20 6 9 17l-5-5")
    val ListVideo = icon("M21 5H3 M10 12H3 M10 19H3 M15 12.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997a1 1 0 0 1-1.517-.86z")
    private const val HEART = "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5"
    val Heart = icon(HEART)
    val HeartFilled = icon(HEART, filled = true)
    val Search = icon("M21 21l-4.34-4.34 M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0z")
    val Settings = icon("M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915 M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z")
    val ArrowLeft = icon("M12 19l-7-7 7-7 M19 12H5")
    val Mic = icon("M12 19v3 M19 10v2a7 7 0 0 1-14 0v-2 M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z")
    val Delete = icon("M10 5a2 2 0 0 0-1.344.519l-6.328 5.74a1 1 0 0 0 0 1.481l6.328 5.741A2 2 0 0 0 10 19h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2z M12 9l6 6 M18 9l-6 6")
    val RotateCcw = icon("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5")
}

@Composable
fun Icon(icon: ImageVector, tint: Color = Tokens.Text, size: Dp = 22.dp) {
    Image(rememberVectorPainter(icon), null, Modifier.size(size), colorFilter = ColorFilter.tint(tint))
}

/** An icon whose colour is only looked up when it is drawn, so it can change without anything being laid out again. */
@Composable
fun Icon(icon: ImageVector, size: Dp, tint: () -> Color) {
    val painter = rememberVectorPainter(icon)
    Box(Modifier.size(size).drawBehind { with(painter) { draw(this@drawBehind.size, colorFilter = ColorFilter.tint(tint())) } })
}

// --- Focus ----------------------------------------------------------------------

/**
 * Which item had the focus on each screen, so that coming back to a screen
 * puts the remote where it was. Keys are "screen/item".
 */
class FocusMemory {
    private val last = mutableMapOf<String, String>()
    fun recall(screen: String) = last[screen]
    fun remember(screen: String, item: String) {
        last[screen] = item
    }
}

val LocalFocusMemory = staticCompositionLocalOf { FocusMemory() }
val LocalScreen = staticCompositionLocalOf { "" }

/** Asks for the focus; the target may have left the screen in the meantime. */
fun FocusRequester.tryFocus() {
    try {
        requestFocus()
    } catch (_: IllegalStateException) {
    }
}

/** Takes the focus when the screen opens if it had it last time, or if nothing had it and it is `first`. */
@Composable
fun Modifier.focusKey(item: String, first: Boolean = false): Modifier {
    val memory = LocalFocusMemory.current
    val screen = LocalScreen.current
    val requester = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        val last = memory.recall(screen)
        if (last == item || (last == null && first)) requester.tryFocus()
    }
    return focusRequester(requester).onFocusChanged { if (it.isFocused) memory.remember(screen, item) }
}

/**
 * Anything the remote can land on and press. Focus lifts it with a small bounce
 * and brings the ring to it, a press pushes it in; `content` is told so it can answer too.
 */
@Composable
fun Pressable(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    radius: Dp = Tokens.RadiusCard,
    lift: Float = 1.06f,
    content: @Composable BoxScope.(focused: Boolean) -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) lift - 0.04f else if (focused) lift else 1f, if (pressed) Motion.ease(60) else Motion.bounce(), label = "lift")
    Box(
        modifier
            .ringed(radius, lift)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            // The picture's corners are rounded less than the ring's, by the ring's width, so the two curves stay parallel.
            .padding(RING)
            .clip(RoundedCornerShape(radius - RING))
            .clickable(interaction, indication = null, onClick = onClick),
        content = { content(focused) },
    )
}

/**
 * A button: quiet at rest, the accent colour under the remote. Being chosen
 * makes its icon jump and sends a ripple through it.
 */
@Composable
fun Action(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    selected: Boolean = false,
    trailing: (@Composable (ink: Color) -> Unit)? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val pressed by interaction.collectIsPressedAsState()
    val shape = RoundedCornerShape(Tokens.RadiusControl)
    val ink = if (focused) Tokens.Bg else Tokens.Text
    // The words change colour along with what is under them, so they can be read all the way through.
    val fill by animateColorAsState(if (focused) Tokens.Accent else Tokens.Raised, Motion.ease(if (focused) 90 else 160), label = "fill")
    val inked by animateColorAsState(ink, Motion.ease(if (focused) 90 else 160), label = "ink")
    val dip by animateFloatAsState(if (pressed) 0.94f else 1f, if (pressed) Motion.ease(60) else Motion.pop(), label = "press")
    val beat = remember { Animatable(1f) }
    val ripple = remember { Animatable(1f) }
    var was by remember { mutableStateOf(selected) }
    LaunchedEffect(selected) {
        if (selected && !was && icon != null && !Motion.calm) {
            launch {
                ripple.snapTo(0f)
                ripple.animateTo(1f, tween(450, easing = Motion.Out))
            }
            beat.snapTo(0.55f)
            beat.animateTo(1f, Motion.pop())
        }
        was = selected
    }
    Row(
        modifier
            .ringed(Tokens.RadiusControl, filled = true)
            .graphicsLayer {
                scaleX = dip
                scaleY = dip
            }
            .clip(shape)
            .drawBehind {
                drawRect(fill)
                if (ripple.value < 1f) drawCircle(ink, size.width * ripple.value, Offset(28.dp.toPx(), size.height / 2), 0.22f * (1f - ripple.value))
            }
            .border(1.dp, if (selected && !focused) Tokens.Accent else Color.Transparent, shape)
            .clickable(interaction, indication = null, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 11.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Box(
                Modifier.graphicsLayer {
                    scaleX = beat.value
                    scaleY = beat.value
                },
            ) { Icon(icon, 20.dp) { inked } }
        }
        BasicText(text, style = Type.Title, color = { inked }, overflow = TextOverflow.Ellipsis, maxLines = 1)
        trailing?.invoke(ink)
    }
}

/** The way out of a page, top left, for whoever looks for it on the screen before the remote. */
@Composable
fun BoxScope.Back(onClick: () -> Unit) = Action("Back", onClick, Modifier.align(Alignment.TopStart).padding(start = Edge, top = 20.dp).focusKey("back"), Icons.ArrowLeft)

// --- The time ---------------------------------------------------------------------

/** Now, turning over with the minute. */
@Composable
fun rememberNow(): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(60_000 - System.currentTimeMillis() % 60_000)
            now = System.currentTimeMillis()
        }
    }
    return now
}

/** "21:07", written the way the television's language writes it. */
fun hour(millis: Long): String = DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(millis))

/** When a film or episode would be over if it started now, from what is left of it: "ends 23:12". */
fun endsAt(now: Long, minutes: Int?, left: Progress? = null): String? {
    val seconds = left?.let { it.duration - it.position } ?: minutes?.takeIf { it > 0 }?.let { it * 60.0 } ?: return null
    return "ends ${hour(now + (seconds * 1000).toLong())}"
}

/** The time of day, for the corner of a menu. */
@Composable
fun TimeOfDay(modifier: Modifier = Modifier) {
    Label(hour(rememberNow()), modifier, style = Type.Title, color = Tokens.Soft, lines = 1)
}

// --- Seen and liked -------------------------------------------------------------

/**
 * Where someone stands, as one small ring: it fills with what has been watched,
 * can hold the number of episodes left, and turns into a tick once all is seen.
 * `ink` is the colour under it when it sits on a button rather than on a picture.
 */
@Composable
fun Ring(seen: Seen, size: Dp = 30.dp, onPicture: Boolean = true, ink: Color = Tokens.Text) {
    val count = seen.left?.takeIf { onPicture && !seen.done && it in 1..99 }?.toString()
    // The arc sweeps to where the viewer now stands; being done pops the disc in and draws its tick.
    val fraction by animateFloatAsState(seen.fraction, Motion.ease(320), label = "seen")
    val full by animateFloatAsState(if (seen.done) 1f else 0f, Motion.pop(), label = "done")
    Box(Modifier.size(size), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(size)) {
            val stroke = this.size.width * 0.12f
            val inset = Offset(stroke * 0.9f, stroke * 0.9f)
            val arc = Size(this.size.width - inset.x * 2, this.size.height - inset.y * 2)
            if (!seen.done || full < 1f) {
                if (onPicture) drawCircle(Tokens.Bg.copy(alpha = 0.86f))
                drawArc(if (onPicture) Tokens.LineStrong else ink.copy(alpha = 0.28f), 0f, 360f, false, inset, arc, style = Stroke(stroke))
                // Nothing watched draws nothing: a rounded stroke of no length would still leave a dot.
                if (fraction > 0f) {
                    drawArc(if (onPicture || ink == Tokens.Text) Tokens.Accent else ink, -90f, 360f * fraction, false, inset, arc, style = Stroke(stroke, cap = StrokeCap.Round))
                }
            }
            if (full > 0.02f) {
                val w = this.size.width
                drawCircle(Tokens.Accent, w / 2 * full.coerceAtMost(1.15f))
                // The tick is drawn as the disc lands: its short stroke first, then the long one.
                val drawn = ((full - 0.4f) / 0.6f).coerceIn(0f, 1f)
                val (a, b, c) = Triple(Offset(w * 0.30f, w * 0.52f), Offset(w * 0.44f, w * 0.66f), Offset(w * 0.71f, w * 0.36f))
                val tick = Path().apply {
                    moveTo(a.x, a.y)
                    val first = (drawn * 2).coerceAtMost(1f)
                    lineTo(a.x + (b.x - a.x) * first, a.y + (b.y - a.y) * first)
                    if (drawn > 0.5f) lineTo(b.x + (c.x - b.x) * (drawn * 2 - 1), b.y + (c.y - b.y) * (drawn * 2 - 1))
                }
                if (drawn > 0f) drawPath(tick, Tokens.Bg, style = Stroke(stroke * 1.1f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
        if (count != null) Label(count, style = Type.Small.copy(fontWeight = FontWeight(600)), lines = 1)
    }
}

/** The corner marks of a poster or still: liked on the left, seen on the right. */
@Composable
fun BoxScope.Marks(seen: Seen?, liked: Boolean) {
    if (liked) {
        Box(Modifier.align(Alignment.TopStart).padding(6.dp).size(28.dp).clip(CircleShape).background(Tokens.Bg.copy(alpha = 0.86f)), contentAlignment = Alignment.Center) {
            Icon(Icons.HeartFilled, Tokens.Text, 15.dp)
        }
    }
    if (seen != null) Box(Modifier.align(Alignment.TopEnd).padding(6.dp)) { Ring(seen) }
}

// --- Scrolling ------------------------------------------------------------------

/**
 * How far a list scrolls to show what the remote lands on. It keeps the screen's
 * margin around the focused item, so a row's heading and the first card's own
 * padding come back into view with it instead of staying cut at the edge.
 */
@Composable
fun rememberRoomyScroll(): BringIntoViewSpec {
    val margin = with(LocalDensity.current) { Edge.toPx() }
    return remember(margin) {
        object : BringIntoViewSpec {
            override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
                // Something larger than the screen is shown from its start.
                val room = minOf(margin, ((containerSize - size) / 2).coerceAtLeast(0f))
                val before = offset - room
                val after = offset + size + room - containerSize
                return when {
                    before < 0 -> before
                    after > 0 -> minOf(after, before)
                    else -> 0f
                }
            }
        }
    }
}

/** How far through a film or episode someone is, along the bottom of its picture. */
@Composable
fun BoxScope.ProgressLine(progress: Progress?) {
    if (progress == null || progress.fraction <= 0f) return
    Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Tokens.Black.copy(alpha = 0.6f))) {
        Box(Modifier.fillMaxWidth(progress.fraction).fillMaxHeight().background(Tokens.Accent))
    }
}

/** 5400 → "1 h 30", 125 → "2:05" style clock used by the player. */
fun clock(seconds: Double): String {
    val s = seconds.coerceAtLeast(0.0).toLong()
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

fun runtime(minutes: Int?) = minutes?.takeIf { it > 0 }?.let { if (it >= 60) "${it / 60} h ${"%02d".format(it % 60)}" else "$it min" }
