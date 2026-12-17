package flux.tv

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import org.json.JSONObject
import java.io.IOException

/** Something is on its way. It only says so after a moment: most answers come sooner. */
@Composable
fun Waiting(modifier: Modifier = Modifier) {
    val late by produceState(false) {
        delay(400)
        value = true
    }
    if (!late) return
    val turn by rememberInfiniteTransition(label = "wait").animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing)), label = "turn")
    Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(44.dp)) {
            val stroke = 4.dp.toPx()
            drawArc(
                Tokens.Accent,
                startAngle = turn,
                sweepAngle = 100f,
                useCenter = false,
                topLeft = Offset(stroke / 2, stroke / 2),
                size = Size(size.width - stroke, size.height - stroke),
                style = Stroke(stroke, cap = StrokeCap.Round),
            )
        }
    }
}

/** "nas:4680" → "http://nas:4680", or null when it cannot be an address. */
private fun address(typed: String): String? {
    val trimmed = typed.trim().trimEnd('/')
    val full = if ("://" in trimmed) trimmed else "http://$trimmed"
    return full.toHttpUrlOrNull()?.takeIf { it.host.isNotEmpty() }?.let { full }
}

/** First run: which server this television belongs to. */
@Composable
fun ServerScreen(session: Session, onDone: (Session) -> Unit) {
    val typed = rememberTextFieldState(session.server ?: "http://")
    var problem by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    val connect: () -> Unit = {
        val candidate = address(typed.text.toString())
        if (candidate == null) {
            problem = "That is not an address. It looks like http://192.168.1.20:4680"
        } else if (!busy) {
            busy = true
            scope.launch {
                val probe = session.guest(candidate)
                try {
                    probe.json("/auth/state")
                    onDone(if (candidate == session.server) session else probe.accounts().firstOrNull() ?: probe)
                } catch (e: IOException) {
                    problem = "No Flux server answered there. ${e.message.orEmpty()}"
                } catch (e: org.json.JSONException) {
                    problem = "Something answered there, but it is not Flux."
                }
                busy = false
            }
        }
    }

    // Everything sits in the top half: the on-screen keyboard opens over the bottom one.
    Column(Modifier.fillMaxSize().padding(horizontal = 96.dp).padding(top = 52.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Label("Where is your Flux server?", style = Type.Hero)
        Label("Its address is the one you open in a browser at home.", color = Tokens.Muted)
        val interaction = remember { MutableInteractionSource() }
        val focused by interaction.collectIsFocusedAsState()
        val shape = RoundedCornerShape(Tokens.RadiusControl)
        BasicTextField(
            state = typed,
            modifier = Modifier
                .width(520.dp)
                .background(Tokens.Panel, shape)
                .border(2.dp, if (focused) Tokens.Accent else Tokens.LineStrong, shape)
                .padding(horizontal = 18.dp, vertical = 14.dp)
                .focusKey("address", first = true),
            textStyle = Type.Heading.copy(color = Tokens.Text),
            lineLimits = TextFieldLineLimits.SingleLine,
            cursorBrush = SolidColor(Tokens.Accent),
            interactionSource = interaction,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go, autoCorrectEnabled = false),
            onKeyboardAction = { connect() },
        )
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Action(if (busy) "Looking…" else "Continue", connect)
            problem?.let { Label(it, color = Tokens.Danger) }
        }
    }
}

/**
 * Signing in without typing a password on a remote: the television shows a
 * code, and someone already signed in types it in Settings on another device.
 */
@Composable
fun CodeScreen(session: Session, onSignedIn: () -> Unit, onChangeServer: () -> Unit, adding: Boolean = false) {
    var code by remember { mutableStateOf<String?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        while (true) {
            try {
                val asked = session.json("/auth/connect", "POST")
                code = asked.getString("code")
                problem = null
                val secret = JSONObject().put("secret", asked.getString("secret"))
                // Asks until the code is approved; an expired code ends the loop with a 404.
                while (!session.json("/auth/connect/claim", "POST", secret).getBoolean("approved")) delay(2000)
                onSignedIn()
                return@LaunchedEffect
            } catch (e: ApiError) {
                if (e.status != 404) problem = e.message
            } catch (e: IOException) {
                problem = "The server is not answering. ${e.message.orEmpty()}"
            }
            if (problem != null) delay(5000)
        }
    }

    Row(Modifier.fillMaxSize().padding(horizontal = 96.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Label("Sign in with a code", style = Type.Hero)
            Label(
                "On a phone or computer already signed in to Flux, open Settings, then Connect a TV, and type this code.",
                Modifier.fillMaxWidth(0.85f),
                color = Tokens.Soft,
            )
            Label(session.server.orEmpty(), color = Tokens.Muted, style = Type.Small)
            problem?.let { Label(it, color = Tokens.Danger) }
            Action(if (adding) "Back to settings" else "Use another server", onChangeServer, Modifier.focusKey("server", first = true))
        }
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
            val shown = code
            if (shown == null) Waiting(Modifier.size(80.dp)) else Label("${shown.take(3)} ${shown.drop(3)}", style = Type.Code, color = Tokens.Accent)
        }
    }
}
