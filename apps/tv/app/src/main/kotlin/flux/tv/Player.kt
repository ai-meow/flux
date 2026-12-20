package flux.tv

import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import coil3.compose.AsyncImage
import kotlin.math.absoluteValue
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
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.focus.onFocusChanged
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

private enum class Panel { Subtitles, Audio, Episodes }

/** Plays `queue[index]`, then asks for the next one, or for the one picked in the list of episodes. */
@Composable
fun Player(queue: List<Playable>, index: Int, restart: Boolean, user: User, onPick: (index: Int, restart: Boolean) -> Unit, onClose: () -> Unit) {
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
        if (loaded == null) Still(item.picture) { 1f }
        when {
            loaded == null -> Waiting()
            loaded.isFailure -> Problem(loaded.exceptionOrNull()?.message ?: "No answer from the server", onClose)
            else -> Stage(queue, index, loaded.getOrThrow(), restart, user, onPick, onClose)
        }
    }
}

/** The film's own picture, dimmed, where the film will be: nobody waits in front of a black screen. */
@Composable
private fun Still(picture: String?, presence: () -> Float) {
    if (picture == null) return
    AsyncImage(
        picture,
        null,
        Modifier.fillMaxSize().graphicsLayer {
            alpha = presence() * 0.5f
            compositingStrategy = CompositingStrategy.ModulateAlpha
        },
        contentScale = ContentScale.Crop,
    )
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
private fun Stage(queue: List<Playable>, index: Int, media: Media, restart: Boolean, user: User, onPick: (index: Int, restart: Boolean) -> Unit, onClose: () -> Unit) {
    val item = queue[index]
    val upNext = queue.getOrNull(index + 1)
    val hasNext = upNext != null
    val onNext = { onPick(index + 1, true) }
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

    // --- Subtitles: the viewer's languages, when this file has them, unless the film is spoken in theirs ---
    val own = user.mainSubtitles != null && media.audio.getOrNull(media.audioDefault)?.spoken == user.mainSubtitles
    val trackFor = { lang: String? -> lang?.takeUnless { own }?.let { media.subtitles.firstOrNull { track -> langCode(track.lang) == lang }?.id } }
    val main = remember { SubtitleLine(app.session, item.videoId, "main", trackFor(user.mainSubtitles)) }
    val second = remember { SubtitleLine(app.session, item.videoId, "second", trackFor(user.secondSubtitles)) }
    val mainCues by cuesOf(item.videoId, main.track)
    val secondCues by cuesOf(item.videoId, second.track)

    // --- The remote ---
    var controls by remember { mutableStateOf(true) }
    var panel by remember { mutableStateOf<Panel?>(null) }
    var touched by remember { mutableIntStateOf(0) }
    var scrub by remember { mutableStateOf<Double?>(null) }
    val stage = remember { FocusRequester() }
    val playButton = remember { FocusRequester() }
    val bar = remember { FocusRequester() }
    var landOn by remember { mutableStateOf(playButton) }
    var onNextButton by remember { mutableStateOf(false) }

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
        // The picture gives way to the film's first frame.
        val held by animateFloatAsState(if (playback.started) 0f else 1f, Motion.ease(400), label = "held")
        if (held > 0f) {
            Box(Modifier.fillMaxSize().graphicsLayer { alpha = held }.background(Tokens.Black))
            Still(item.picture) { held }
        }
        if (playback.waiting) Waiting()

        // Pausing and playing flash their sign in the middle of the picture.
        val flash = remember { Animatable(1f) }
        val flashed = remember { booleanArrayOf(false) }
        LaunchedEffect(playback.playing) {
            if (flashed[0] && !Motion.calm) {
                flash.snapTo(0f)
                flash.animateTo(1f, tween(450, easing = Motion.Out))
            }
            flashed[0] = true
        }
        Box(
            Modifier.size(84.dp).graphicsLayer {
                alpha = (1f - flash.value) * 0.9f
                scaleX = 0.8f + 0.5f * flash.value
                scaleY = scaleX
            }.clip(CircleShape).background(Tokens.Black.copy(alpha = 0.55f)),
            contentAlignment = Alignment.Center,
        ) { Icon(if (playback.playing) Icons.Play else Icons.Pause, size = 36.dp) }

        Box(Modifier.fillMaxSize().padding(end = when (panel) {
            null -> 0.dp
            Panel.Episodes -> EpisodePanelWidth
            else -> 350.dp
        })) {
            Subtitles({ main.at(mainCues, playback.position) }, { second.at(secondCues, playback.position) }, user.subtitleSize, raised = controls && panel == null)
        }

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

        // The names come down from the top and the controls up from the bottom, with a small bounce; they leave plainly.
        val comes = { down: Boolean -> if (Motion.calm) EnterTransition.None else slideInVertically(spring(0.6f, 420f)) { if (down) -it / 2 else it / 2 } }
        val goes = { up: Boolean -> if (Motion.calm) ExitTransition.None else slideOutVertically(tween(240, easing = Motion.In)) { if (up) -it / 2 else it / 2 } }
        AnimatedVisibility(controls && panel == null, Modifier.fillMaxSize(), fadeIn(tween(120)), fadeOut(tween(240))) {
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Tokens.Black.copy(alpha = 0.6f), 0.2f to Color.Transparent, 0.62f to Color.Transparent, 1f to Tokens.Black.copy(alpha = 0.85f)))) {
                TimeOfDay(Modifier.align(Alignment.TopEnd).padding(top = 30.dp, end = Edge))
                Column(Modifier.align(Alignment.TopStart).animateEnterExit(comes(true), goes(true)).fillMaxWidth(0.85f).padding(horizontal = Edge, vertical = 30.dp)) {
                    Label(item.title, style = Type.Heading, lines = 1)
                    item.detail?.let { Label(it, color = Tokens.Soft, lines = 1) }
                }
                Column(Modifier.align(Alignment.BottomStart).animateEnterExit(comes(false), goes(false)).fillMaxWidth().padding(horizontal = Edge).padding(bottom = 30.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // Where the Next button leads, while the remote is on it.
                    AnimatedVisibility(onNextButton && upNext?.episode != null, enter = fadeIn(tween(120)), exit = fadeOut(tween(160))) {
                        upNext?.episode?.let { NextCard(it) }
                    }
                    Clock(shown, playback.duration)
                    TimeBar(shown, playback.duration, { scrub?.let { it - playback.position } }, Modifier.focusRequester(bar), playback::toggle, nudge)
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Action(if (playback.playing) "Pause" else "Play", playback::toggle, Modifier.focusRequester(playButton), if (playback.playing) Icons.Pause else Icons.Play)
                        if (hasNext) Action("Next episode", onNext, Modifier.onFocusChanged { onNextButton = it.isFocused }, Icons.SkipForward)
                        if (queue.count { it.episode != null } > 1) Action("Episodes", { panel = Panel.Episodes }, icon = Icons.ListVideo)
                        if (media.subtitles.isNotEmpty()) Action("Subtitles", { panel = Panel.Subtitles }, icon = Icons.Captions, selected = main.track != null || second.track != null)
                        if (media.audio.size > 1) Action("Audio", { panel = Panel.Audio }, icon = Icons.AudioLines)
                    }
                }
            }
        }

        // A list comes in from the right; it is kept while it leaves, so it does not empty on its way out.
        val open = remember { arrayOf(Panel.Subtitles) }
        panel?.let { open[0] = it }
        val aside = with(LocalDensity.current) { 56.dp.roundToPx() }
        AnimatedVisibility(
            panel != null,
            Modifier.fillMaxSize(),
            fadeIn(tween(120)) + if (Motion.calm) EnterTransition.None else slideInHorizontally(spring(0.7f, 400f)) { aside },
            fadeOut(tween(160)) + if (Motion.calm) ExitTransition.None else slideOutHorizontally(tween(160, easing = Motion.In)) { aside },
        ) {
            Box(Modifier.fillMaxSize()) {
                when (open[0]) {
                    Panel.Episodes -> EpisodePanel(queue, index) { picked ->
                        if (picked == index) panel = null else onPick(picked, queue[picked].episode?.seen?.done == true)
                    }
                    Panel.Subtitles -> SubtitlePanel(media.subtitles, main, second, Modifier.align(Alignment.CenterEnd))
                    Panel.Audio -> Choices("Audio", media.audio.mapIndexed { n, track ->
                        Choice(facts(langName(track.lang), track.title, track.codec.uppercase(), track.channels?.let { "$it ch" }), n == playback.audio) {
                            playback.selectAudio(n)
                        }
                    })
                }
            }
        }
    }
}

/** The episode the Next button leads to. */
@Composable
private fun NextCard(episode: Episode) {
    Row(Modifier.width(400.dp).clip(RoundedCornerShape(Tokens.RadiusCard)).background(Tokens.Panel), verticalAlignment = Alignment.CenterVertically) {
        AsyncImage(LocalApp.current.session.artwork("episode", episode.id, "still"), null, Modifier.width(160.dp).aspectRatio(16f / 9f).background(Tokens.Raised), contentScale = ContentScale.Crop)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Label("Next episode", style = Type.Small, color = Tokens.Muted)
            Label(episode.label, style = Type.Title, lines = 2)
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
private fun TimeBar(position: () -> Double, duration: Double, jump: () -> Double?, modifier: Modifier, onPress: () -> Unit, nudge: (Double) -> Unit) {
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
        // The bar thickens and its thumb pops out when the remote lands on it.
        val thick by animateDpAsState(if (focused) 8.dp else 4.dp, Motion.pop(), label = "bar")
        val thumb by animateFloatAsState(if (focused) 1f else 0f, Motion.pop(), label = "thumb")
        Box(Modifier.fillMaxWidth().height(thick.coerceAtLeast(2.dp)).clip(CircleShape).background(Tokens.Text.copy(alpha = 0.28f))) {
            Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(if (focused) Tokens.Accent else Tokens.Text))
        }
        Row(Modifier.fillMaxWidth()) {
            if (fraction > 0f) Spacer(Modifier.weight(fraction))
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                Box(
                    Modifier.fillMaxSize().graphicsLayer {
                        scaleX = thumb.coerceAtLeast(0f)
                        scaleY = scaleX
                    }.clip(CircleShape).background(Tokens.Accent),
                )
                // How far the presses have added up to, above the thumb until the film gets there.
                val by = jump()?.takeIf { it.absoluteValue >= 1 }
                if (by != null) {
                    val pop = remember { Animatable(if (Motion.calm) 1f else 0.6f) }
                    LaunchedEffect(Unit) { pop.animateTo(1f, spring(0.4f, 700f)) }
                    Label(
                        "${if (by > 0) "+" else "−"}${clock(by.absoluteValue)}",
                        Modifier.wrapContentSize(unbounded = true).offset(y = (-30).dp).graphicsLayer {
                            scaleX = pop.value
                            scaleY = pop.value
                        }.clip(RoundedCornerShape(8.dp)).background(Tokens.Text).padding(horizontal = 8.dp, vertical = 3.dp),
                        style = Type.Small,
                        color = Tokens.Bg,
                        lines = 1,
                    )
                }
            }
            if (fraction < 1f) Spacer(Modifier.weight(1f - fraction))
        }
    }
}

@Composable
private fun Clock(position: () -> Double, duration: Double) {
    val at = position()
    val left = (duration - at).coerceAtLeast(0.0)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Label("${clock(at)}  /  ${clock(duration)}", style = Type.Title)
        if (duration > 0) Label(facts("${runtime(kotlin.math.ceil(left / 60).toInt().coerceAtLeast(1))} left",
            endsAt(System.currentTimeMillis(), null, Progress(at, duration))), style = Type.Small, color = Tokens.Soft)
    }
}

@Composable
internal fun Subtitles(mainAt: () -> String, secondAt: () -> String, size: String, raised: Boolean) {
    // Read here, and only passed on when the words change: the clock ticks far more often than the lines.
    val main by remember(mainAt) { derivedStateOf(mainAt) }
    val second by remember(secondAt) { derivedStateOf(secondAt) }
    // The lines move up out of the controls' way rather than jumping.
    val lift by animateDpAsState(if (raised) 120.dp else 0.dp, Motion.ease(200), label = "subtitles")
    if (main.isEmpty() && second.isEmpty()) return
    val scale = when (size) {
        "S" -> 0.8f
        "L" -> 1.25f
        else -> 1f
    }
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth(0.84f).padding(bottom = 40.dp).offset { IntOffset(0, -lift.roundToPx()) },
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

internal class Choice(val text: String, val selected: Boolean, val choose: () -> Unit)

/** A list that slides over the right of the picture; Back closes it. */
@Composable
internal fun Choices(heading: String, choices: List<Choice>) {
    val initial = remember { choices.indexOfFirst { it.selected }.coerceAtLeast(0) }
    val target = remember { FocusRequester() }
    LaunchedEffect(Unit) { target.tryFocus() }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.align(Alignment.CenterEnd).width(350.dp).fillMaxHeight().background(Tokens.Panel).padding(horizontal = 20.dp)) {
            Label(heading, Modifier.padding(top = 24.dp), style = Type.Heading)
            LazyColumn(
                state = rememberLazyListState(initial),
                contentPadding = PaddingValues(vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(choices.size) { n ->
                    val choice = choices[n]
                    val modifier = if (n == initial) Modifier.focusRequester(target) else Modifier
                    Action(choice.text, choice.choose, modifier.fillMaxWidth(), if (choice.selected) Icons.Check else null, choice.selected)
                }
            }
        }
    }
}
