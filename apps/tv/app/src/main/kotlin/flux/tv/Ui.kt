package flux.tv

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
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
    private fun icon(path: String) = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(
            pathData = addPathNodes(path),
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
    val RotateCcw = icon("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5")
}

@Composable
fun Icon(icon: ImageVector, tint: Color = Tokens.Text, size: Dp = 22.dp) {
    Image(rememberVectorPainter(icon), null, Modifier.size(size), colorFilter = ColorFilter.tint(tint))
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
 * Anything the remote can land on and press. Focus lifts it slightly and draws
 * the accent ring around it; `content` is told so it can answer too.
 */
@Composable
fun Pressable(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(Tokens.RadiusCard),
    lift: Float = 1.06f,
    content: @Composable BoxScope.(focused: Boolean) -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val scale by animateFloatAsState(if (focused) lift else 1f, tween(160), label = "lift")
    Box(
        modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .border(3.dp, if (focused) Tokens.Accent else Color.Transparent, shape)
            .padding(3.dp)
            .clip(shape)
            .clickable(interaction, indication = null, onClick = onClick),
        content = { content(focused) },
    )
}

/** A button: quiet at rest, the accent colour under the remote. */
@Composable
fun Action(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    selected: Boolean = false,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(Tokens.RadiusControl)
    val ink = if (focused) Tokens.Bg else Tokens.Text
    Row(
        modifier
            .clip(shape)
            .background(if (focused) Tokens.Accent else Tokens.Raised)
            .border(1.dp, if (selected && !focused) Tokens.Accent else Color.Transparent, shape)
            .clickable(interaction, indication = null, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 11.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, ink, 20.dp)
        Label(text, style = Type.Title, color = ink, lines = 1)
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
