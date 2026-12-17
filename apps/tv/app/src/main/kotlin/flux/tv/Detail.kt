package flux.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import java.io.IOException

/** The wide picture behind a film or show, darkened where the words go. */
@Composable
private fun Backdrop(owner: String, id: Long, heavy: Boolean = false) {
    val app = LocalApp.current
    // The picture comes a little closer than it will stay, and settles back.
    val near = remember { Animatable(if (Motion.calm) 1f else 1.06f) }
    LaunchedEffect(Unit) { near.animateTo(1f, tween(900, easing = Motion.Settle)) }
    AsyncImage(
        app.session.artwork(owner, id, "backdrop"),
        null,
        Modifier.fillMaxSize().graphicsLayer {
            scaleX = near.value
            scaleY = near.value
        },
        contentScale = ContentScale.Crop,
    )
    val side = if (heavy) 0.88f else 0.25f
    Box(Modifier.fillMaxSize().background(Brush.horizontalGradient(listOf(Tokens.Bg.copy(alpha = 0.96f), Tokens.Bg.copy(alpha = 0.8f), Tokens.Bg.copy(alpha = side)))))
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color.Transparent, Tokens.Bg.copy(alpha = 0.9f)), startY = 500f)))
}

/** The title as the artwork draws it, or set in type when there is no such artwork. */
@Composable
fun Heading(owner: String, id: Long, title: String, hasLogo: Boolean) {
    val app = LocalApp.current
    if (hasLogo) {
        AsyncImage(
            app.session.artwork(owner, id, "logo"),
            title,
            Modifier.width(340.dp).height(96.dp),
            alignment = Alignment.BottomStart,
            contentScale = ContentScale.Fit,
        )
    } else {
        Label(title, style = Type.Hero, lines = 2)
    }
}

fun facts(vararg parts: String?) = parts.filterNot { it.isNullOrBlank() }.joinToString("  ·  ")

/** A named line of the credits: "Director", then who. */
@Composable
private fun Credit(name: String, value: String?, lines: Int = 2) {
    if (value.isNullOrBlank()) return
    Column {
        Label(name, style = Type.Small, color = Tokens.Muted)
        Label(value, style = Type.Text, lines = lines)
    }
}

/**
 * Changes what the server holds and shows the change at once: `shown` is put
 * on screen first, then `send` runs, then the page is read again. A refusal
 * puts back what was there.
 */
@Composable
private fun <T : Any> rememberChange(key: String, reload: suspend (Session) -> T): (shown: T, send: suspend (Session) -> Unit) -> Unit {
    val app = LocalApp.current
    val scope = rememberCoroutineScope()
    return { shown, send ->
        val before = app.cache[key]
        app.cache[key] = shown
        scope.launch {
            try {
                send(app.session)
                app.cache[key] = reload(app.session)
            } catch (_: IOException) {
                if (before != null) app.cache[key] = before
            }
        }
    }
}

@Composable
fun FilmPage(id: Long, open: (Screen) -> Unit, back: () -> Unit) {
    val app = LocalApp.current
    Loaded("film/$id", { it.movie(id) }) { film ->
        val change = rememberChange("film/$id") { it.movie(id) }
        Box(Modifier.fillMaxSize()) {
            Backdrop("movie", id)
            TimeOfDay(Modifier.align(Alignment.TopEnd).padding(top = 28.dp, end = Edge))
            Back(back)
            Column(
                Modifier.align(Alignment.BottomStart).padding(start = Edge, bottom = 44.dp).fillMaxWidth(0.61f).padding(end = 16.dp).arrives(),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Heading("movie", id, film.title, film.hasLogo)
                Label(facts(film.year?.toString(), runtime(film.runtime), film.certification, film.genres.take(3).joinToString(", ")), style = Type.Small, color = Tokens.Soft)
                if (film.scores.isNotEmpty()) Label(film.scores.joinToString("  ·  "), style = Type.Small, color = Tokens.Accent)
                film.overview?.let { Label(it, color = Tokens.Soft, lines = 4) }
                val playable = listOf(Playable(film.videoId, film.title, picture = app.session.artwork("movie", id, "backdrop")))
                val done = film.seen?.done == true
                val left = film.progress?.takeIf { it.fraction > 0.01f && !done }
                val now = rememberNow()
                Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Action(
                        facts(if (left != null) "Resume at ${clock(left.position)}" else "Play", endsAt(now, film.runtime, left)),
                        { open(Screen.Play(playable, restart = done)) },
                        Modifier.focusKey("play", first = true),
                        Icons.Play,
                    )
                    if (left != null) Action("Start over", { open(Screen.Play(playable, restart = true)) }, icon = Icons.RotateCcw)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Action(if (film.liked) "Liked" else "Like", { change(film.copy(liked = !film.liked)) { it.like("movie", id, !film.liked) } }, icon = if (film.liked) Icons.HeartFilled else Icons.Heart, selected = film.liked)
                    Action(
                        if (done) "Seen" else "Mark as seen",
                        { change(film.copy(progress = if (done) null else Progress(1.0, 1.0))) { it.markVideo(film.videoId, !done) } },
                        icon = Icons.Check,
                        selected = done,
                    )
                }
            }
            // Who made it and what the file is, on the quiet side of the picture.
            Column(
                Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = Edge, bottom = 44.dp)
                    .fillMaxWidth(0.32f)
                    .clip(RoundedCornerShape(Tokens.RadiusCard))
                    .background(Tokens.Bg.copy(alpha = 0.78f))
                    .padding(horizontal = 18.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Credit(if (film.directors.size > 1) "Directors" else "Director", film.directors.joinToString(", "))
                Credit("Cast", film.cast.take(5).joinToString(", "), lines = 4)
                Credit("Studio", film.studio, lines = 1)
                Credit("Original title", film.originalTitle?.takeIf { it != film.title }, lines = 1)
                Credit("File", facts(film.resolution?.let(::resolution), film.sound))
            }
        }
    }
}

/** "1920x804" → "1080p": cropped films keep their width, so either side decides, as in the web app. */
fun resolution(raw: String): String? {
    val width = raw.substringBefore('x').toIntOrNull() ?: return null
    val height = raw.substringAfter('x', "").toIntOrNull() ?: 0
    return when {
        width >= 3800 || height >= 2000 -> "4K"
        width >= 1900 || height >= 1000 -> "1080p"
        width >= 1200 || height >= 700 -> "720p"
        else -> "SD"
    }
}

@Composable
fun SeriesPage(id: Long, open: (Screen) -> Unit, back: () -> Unit) {
    Loaded("show/$id", { it.show(id) }) { show ->
        val change = rememberChange("show/$id") { it.show(id) }
        Box(Modifier.fillMaxSize()) {
            Backdrop("show", id, heavy = true)
            TimeOfDay(Modifier.align(Alignment.TopEnd).padding(top = 28.dp, end = Edge))
            EpisodeBrowser(show, open, change)
            Back(back)
        }
    }
}
