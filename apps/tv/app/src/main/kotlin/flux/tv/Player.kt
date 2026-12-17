package flux.tv

import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import kotlinx.coroutines.delay
import java.io.IOException

private enum class Panel { Subtitles, Audio }

/** Plays `queue[index]`, then asks for the next one. */
@Composable
fun Player(queue: List<Playable>, index: Int, restart: Boolean, user: User, onNext: () -> Unit, onClose: () -> Unit) {
    val app = LocalApp.current
    val item = queue[index]
    // The server looks inside the file the first time, which can take a moment.
    val media by produceState<Result<Media>?>(null, item.videoId) {
        value = try {
            Result.success(app.session.media(item.videoId))
        } catch (e: IOException) {
            Result.failure(e)
        }
    }
    Box(Modifier.fillMaxSize().background(Tokens.Black)) {
        val loaded = media
        when {
            loaded == null -> Waiting()
            loaded.isFailure -> Problem(loaded.exceptionOrNull()?.message ?: "No answer from the server", onClose)
            else -> Stage(item, loaded.getOrThrow(), restart, user, hasNext = index < queue.lastIndex, onNext, onClose)
        }
    }
}

@Composable
private fun Problem(message: String, onClose: () -> Unit) {
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Label("This cannot be played", style = Type.Heading)
        Label(message, color = Tokens.Muted)
        Action("Back", onClose, Modifier.focusKey("back", first = true))
    }
}

@Composable
private fun Stage(item: Playable, media: Media, restart: Boolean, user: User, hasNext: Boolean, onNext: () -> Unit, onClose: () -> Unit) {
    val app = LocalApp.current
    val context = LocalContext.current
    val playback = remember { Playback(context, app.session, item.videoId, media, if (restart) 0.0 else media.resumeAt) }
    DisposableEffect(Unit) { onDispose { playback.release() } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { playback.pause() }
    val view = LocalView.current
    DisposableEffect(Unit) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }

    LaunchedEffect(Unit) {
        var ticks = 0
        while (true) {
            delay(250)
            playback.tick()
            if (++ticks % 40 == 0 && playback.playing) playback.save()
        }
    }
    LaunchedEffect(playback.ended) {
        if (playback.ended) {
            playback.save()
            if (hasNext) onNext() else onClose()
        }
    }
    playback.failure?.let {
        Problem(it, onClose)
        return
    }

    // --- Subtitles: the viewer's languages, when this file has them ---
    val trackFor = { lang: String? -> lang?.let { media.subtitles.firstOrNull { track -> langCode(track.lang) == lang }?.id } }
    var mainTrack by remember { mutableStateOf(trackFor(user.mainSubtitles)) }
    var secondTrack by remember { mutableStateOf(trackFor(user.secondSubtitles)) }
    val mainCues by cuesOf(item.videoId, mainTrack)
    val secondCues by cuesOf(item.videoId, secondTrack)

    // --- The remote ---
    var controls by remember { mutableStateOf(true) }
    var panel by remember { mutableStateOf<Panel?>(null) }
    var touched by remember { mutableIntStateOf(0) }
    var scrub by remember { mutableStateOf<Double?>(null) }
    val stage = remember { FocusRequester() }
    val playButton = remember { FocusRequester() }
    val bar = remember { FocusRequester() }
    var landOn by remember { mutableStateOf(playButton) }

    val shown = { scrub ?: playback.position }
    val skip by remember { derivedStateOf { shown().let { at -> media.skips.firstOrNull { at >= it.start && at < it.end - 1 }?.takeIf { it.kind != "credits" || hasNext } } } }

    val nudge = { seconds: Double -> scrub = ((scrub ?: playback.position) + seconds).coerceIn(0.0, playback.duration) }
    // Presses add up; the seek happens once the remote rests.
    LaunchedEffect(scrub) {
        val to = scrub ?: return@LaunchedEffect
        delay(450)
        playback.seek(to)
        scrub = null
    }
    LaunchedEffect(controls, panel) {
        if (panel != null) return@LaunchedEffect
        (if (controls) landOn else stage).tryFocus()
    }
    LaunchedEffect(controls, touched, playback.playing, panel) {
        if (controls && playback.playing && panel == null) {
            delay(4500)
            controls = false
        }
    }
    // Back puts the controls away while the film plays; whenever it is paused,
    // still loading or stuck, Back leaves the player at the first press.
    BackHandler(panel != null || (controls && playback.playing && !playback.waiting)) {
        if (panel != null) panel = null else controls = false
    }

    val reveal = { target: FocusRequester ->
        landOn = target
        controls = true
    }
    val onKey = fun(event: KeyEvent): Boolean {
        if (event.type != KeyEventType.KeyDown) return false
        touched++
        when (event.key) {
            Key.MediaPlayPause, Key.MediaPlay, Key.MediaPause -> playback.toggle().also { reveal(playButton) }
            Key.MediaFastForward -> nudge(30.0).also { reveal(bar) }
            Key.MediaRewind -> nudge(-30.0).also { reveal(bar) }
            Key.MediaNext -> if (hasNext) onNext()
            else -> {
                if (controls || panel != null) return false
                when (event.key) {
                    Key.DirectionCenter, Key.Enter, Key.NumPadEnter -> when {
                        skip == null -> playback.toggle().also { reveal(playButton) }
                        skip?.kind == "credits" -> onNext()
                        else -> skip?.let { playback.seek(it.end) }
                    }
                    Key.DirectionLeft -> nudge(-10.0).also { reveal(bar) }
                    Key.DirectionRight -> nudge(10.0).also { reveal(bar) }
                    Key.DirectionUp, Key.DirectionDown -> reveal(playButton)
                    else -> return false
                }
            }
        }
        return true
    }

    BoxWithConstraints(
        Modifier.fillMaxSize().focusRequester(stage).onPreviewKeyEvent(onKey).focusable(),
        contentAlignment = Alignment.Center,
    ) {
        val wide = playback.aspect >= maxWidth / maxHeight
        AndroidView(
            factory = { SurfaceView(it).also(playback.player::setVideoSurfaceView) },
            modifier = if (wide) Modifier.fillMaxWidth().aspectRatio(playback.aspect) else Modifier.fillMaxHeight().aspectRatio(playback.aspect, matchHeightConstraintsFirst = true),
        )
        if (playback.waiting) Waiting()

        Subtitles({ textAt(mainCues, playback.position) }, { textAt(secondCues, playback.position) }, user.subtitleSize, raised = controls)

        AnimatedVisibility(skip != null && !controls && panel == null, Modifier.align(Alignment.BottomEnd).padding(end = Edge, bottom = 56.dp), fadeIn(), fadeOut()) {
            Row(
                Modifier.clip(RoundedCornerShape(Tokens.RadiusControl)).background(Tokens.Text).padding(horizontal = 18.dp, vertical = 11.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.SkipForward, Tokens.Bg, 20.dp)
                Label(
                    when (skip?.kind) {
                        "recap" -> "Skip recap"
                        "credits" -> "Next episode"
                        else -> "Skip intro"
                    },
                    style = Type.Title,
                    color = Tokens.Bg,
                )
                Label("OK", style = Type.Small, color = Tokens.Bg.copy(alpha = 0.6f))
            }
        }

        AnimatedVisibility(controls, Modifier.fillMaxSize(), fadeIn(), fadeOut()) {
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Tokens.Black.copy(alpha = 0.6f), 0.2f to Color.Transparent, 0.62f to Color.Transparent, 1f to Tokens.Black.copy(alpha = 0.85f)))) {
                Column(Modifier.align(Alignment.TopStart).padding(horizontal = Edge, vertical = 30.dp)) {
                    Label(item.title, style = Type.Heading, lines = 1)
                    item.detail?.let { Label(it, color = Tokens.Soft, lines = 1) }
                }
                Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(horizontal = Edge).padding(bottom = 30.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    TimeBar(shown, playback.duration, Modifier.focusRequester(bar), playback::toggle, nudge)
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Action(if (playback.playing) "Pause" else "Play", playback::toggle, Modifier.focusRequester(playButton), if (playback.playing) Icons.Pause else Icons.Play)
                        if (media.subtitles.isNotEmpty()) Action("Subtitles", { panel = Panel.Subtitles }, icon = Icons.Captions, selected = mainTrack != null || secondTrack != null)
                        if (media.audio.size > 1) Action("Audio", { panel = Panel.Audio }, icon = Icons.AudioLines)
                        if (hasNext) Action("Next episode", onNext, icon = Icons.SkipForward)
                        Spacer(Modifier.weight(1f))
                        Clock(shown, playback.duration)
                    }
                }
            }
        }

        when (panel) {
            Panel.Subtitles -> Choices(
                listOf(
                    "Main line" to mainTrack,
                    "Second line" to secondTrack,
                ).mapIndexed { line, (heading, current) ->
                    heading to (listOf(Choice("Off", current == null) { if (line == 0) mainTrack = null else secondTrack = null }) +
                        media.subtitles.map { track ->
                            Choice(listOfNotNull(langName(track.lang), track.title).joinToString(" · "), current == track.id) {
                                if (line == 0) mainTrack = track.id else secondTrack = track.id
                            }
                        })
                },
            )
            Panel.Audio -> Choices(
                listOf(
                    "Audio" to media.audio.mapIndexed { n, track ->
                        Choice(listOfNotNull(langName(track.lang), track.title, track.codec.uppercase(), track.channels?.let { "$it ch" }).joinToString(" · "), n == playback.audio) {
                            playback.selectAudio(n)
                        }
                    },
                ),
            )
            null -> Unit
        }
    }
}

@Composable
private fun cuesOf(videoId: Long, track: String?) = LocalApp.current.let { app ->
    produceState(emptyList<Cue>(), videoId, track) {
        value = emptyList()
        if (track != null) {
            value = try {
                app.session.cues(videoId, track)
            } catch (_: IOException) {
                emptyList()
            }
        }
    }
}

/** Where the film is. With the focus on it, left and right move through the film. */
@Composable
private fun TimeBar(position: () -> Double, duration: Double, modifier: Modifier, onPress: () -> Unit, nudge: (Double) -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val fraction = if (duration > 0) (position() / duration).toFloat().coerceIn(0f, 1f) else 0f
    Box(
        modifier
            .fillMaxWidth()
            .height(22.dp)
            .onKeyEvent { event ->
                // Holding the button down covers ground faster.
                val step = if (event.nativeKeyEvent.repeatCount > 8) 30.0 else 10.0
                when {
                    event.type != KeyEventType.KeyDown -> false
                    event.key == Key.DirectionLeft -> true.also { nudge(-step) }
                    event.key == Key.DirectionRight -> true.also { nudge(step) }
                    else -> false
                }
            }
            .clickable(interaction, indication = null, onClick = onPress),
        contentAlignment = Alignment.CenterStart,
    ) {
        val thick = if (focused) 8.dp else 4.dp
        Box(Modifier.fillMaxWidth().height(thick).clip(CircleShape).background(Tokens.Text.copy(alpha = 0.28f))) {
            Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(if (focused) Tokens.Accent else Tokens.Text))
        }
        if (focused) {
            Row(Modifier.fillMaxWidth()) {
                if (fraction > 0f) Spacer(Modifier.weight(fraction))
                Box(Modifier.size(18.dp).clip(CircleShape).background(Tokens.Accent))
                if (fraction < 1f) Spacer(Modifier.weight(1f - fraction))
            }
        }
    }
}

@Composable
private fun Clock(position: () -> Double, duration: Double) {
    Label("${clock(position())}  /  ${clock(duration)}", style = Type.Small, color = Tokens.Soft)
}

@Composable
private fun Subtitles(mainAt: () -> String, secondAt: () -> String, size: String, raised: Boolean) {
    // Read here, and only passed on when the words change: the clock ticks far more often than the lines.
    val main by remember(mainAt) { derivedStateOf(mainAt) }
    val second by remember(secondAt) { derivedStateOf(secondAt) }
    if (main.isEmpty() && second.isEmpty()) return
    val scale = when (size) {
        "S" -> 0.8f
        "L" -> 1.25f
        else -> 1f
    }
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth(0.84f).padding(bottom = if (raised) 132.dp else 40.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (main.isNotEmpty()) Outlined(main, TextStyle(fontSize = 26.sp * scale, lineHeight = 33.sp * scale, fontWeight = FontWeight(600)), Tokens.Text)
            if (second.isNotEmpty()) Outlined(second, TextStyle(fontSize = 19.sp * scale, lineHeight = 24.sp * scale, fontWeight = FontWeight(500)), Tokens.SubtitleSecond)
        }
    }
}

/** Text that stays readable over any picture: a dark outline under the letters. */
@Composable
private fun Outlined(text: String, style: TextStyle, color: Color) {
    val set = Type.Text.merge(style).copy(textAlign = TextAlign.Center)
    Box {
        Label(text, style = set.copy(drawStyle = Stroke(width = 5f)), color = Tokens.Black)
        Label(text, style = set, color = color)
    }
}

private class Choice(val text: String, val selected: Boolean, val choose: () -> Unit)

/** A list that slides over the right of the picture; Back closes it. */
@Composable
private fun Choices(groups: List<Pair<String, List<Choice>>>) {
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.align(Alignment.CenterEnd).width(340.dp).fillMaxHeight().background(Tokens.Panel.copy(alpha = 0.96f)),
            contentPadding = PaddingValues(horizontal = 20.dp, vertical = 30.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            groups.forEachIndexed { g, (heading, choices) ->
                item("heading/$g") { Label(heading, Modifier.padding(top = if (g == 0) 0.dp else 16.dp, bottom = 4.dp), style = Type.Heading) }
                items(choices.size, key = { "$g/$it" }) { n ->
                    val choice = choices[n]
                    val requester = remember { FocusRequester() }
                    // The remote starts on what is in use in the first list.
                    if (g == 0 && choice.selected) LaunchedEffect(Unit) { requester.tryFocus() }
                    Action(choice.text, choice.choose, Modifier.fillMaxWidth().focusRequester(requester), if (choice.selected) Icons.Check else null, choice.selected)
                }
            }
        }
    }
}
